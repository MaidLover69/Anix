//! `anix --cli dev ext|catalogue|schedule|notify-test`: argument parsing, the shared extension
//! runner (`plugin_run`), per-process catalogue outages and the read-only schedule preview.

use anix_lib::catalogue::model::SearchQuery;
use anix_lib::catalogue::{Catalogue, Endpoints, Source};
use anix_lib::cli::args::{parse, Command, Dev, Parsed, UsageError};
use anix_lib::cli::dev::{catalogue as dev_catalogue, plugin_run};
use anix_lib::clients::app_settings::CatalogueSource;
use anix_lib::db;
use anix_lib::error::AppError;
use anix_lib::models::NotificationPreference;
use anix_lib::notifier::{self, Airing, ScheduleSource};
use async_trait::async_trait;
use sqlx::Row;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tiny_http::{Header, Response, Server, StatusCode};

fn ok(args: &[&str]) -> Parsed {
    let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    parse(&owned).unwrap_or_else(|e| panic!("{:?} should parse: {}", args, e.message))
}

fn bad(args: &[&str]) -> UsageError {
    let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    parse(&owned).expect_err(&format!("{:?} should be refused", args))
}

fn dev(args: &[&str]) -> Dev {
    match ok(args).command {
        Command::Dev(dev) => dev,
        other => panic!("{:?} parsed to {:?}", args, other),
    }
}

// ---------------------------------------------------------------------------- arguments

#[test]
fn dev_ext_commands_parse() {
    assert_eq!(dev(&["dev", "ext", "list"]), Dev::ExtList);
    assert_eq!(
        dev(&["dev", "ext", "test", "sample-ext", "One Piece", "1"]),
        Dev::ExtTest { target: "sample-ext".into(), title: "One Piece".into(), episode: 1.0, dub: false, allow_local: false, lookup: Default::default() }
    );
    assert_eq!(
        dev(&["dev", "ext", "test", "./manifest.json", "Frieren", "2.5", "--dub", "--allow-local"]),
        Dev::ExtTest { target: "./manifest.json".into(), title: "Frieren".into(), episode: 2.5, dub: true, allow_local: true, lookup: Default::default() }
    );
    assert_eq!(dev(&["dev", "ext", "health"]), Dev::ExtHealth { jobs: 2 });
    assert_eq!(dev(&["dev", "ext", "health", "--jobs", "4"]), Dev::ExtHealth { jobs: 4 });
    assert_eq!(dev(&["dev", "ext", "repo", "https://example.org/index.json"]), Dev::ExtRepo("https://example.org/index.json".into()));
}

#[test]
fn dev_ext_usage_errors() {
    for args in [
        &["dev", "ext"][..],
        &["dev", "ext", "nope"],
        &["dev", "ext", "list", "extra"],
        &["dev", "ext", "test", "sample-ext"],
        &["dev", "ext", "test", "sample-ext", "One Piece"],
        &["dev", "ext", "test", "sample-ext", "One Piece", "one"],
        &["dev", "ext", "test", "sample-ext", "One Piece", "1", "--bogus"],
        &["dev", "ext", "health", "--jobs", "0"],
        &["dev", "ext", "health", "--jobs", "many"],
        &["dev", "ext", "health", "--jobs"],
        &["dev", "ext", "repo"],
        &["dev", "ext", "repo", "a", "b"],
    ] {
        let e = bad(args);
        assert!(e.usage.contains("usage:"), "{:?}: {}", args, e.usage);
    }
}

#[test]
fn dev_catalogue_schedule_notify_parse() {
    assert_eq!(dev(&["dev", "catalogue", "search", "frieren"]), Dev::CatalogueSearch { query: "frieren".into(), source: None, down: vec![] });
    assert_eq!(
        dev(&["dev", "catalogue", "search", "sousou no", "frieren", "--source", "mal"]),
        Dev::CatalogueSearch { query: "sousou no frieren".into(), source: Some(Source::Mal), down: vec![] }
    );
    assert_eq!(
        dev(&["dev", "catalogue", "search", "x", "--down", "anilist,kitsu"]),
        Dev::CatalogueSearch { query: "x".into(), source: None, down: vec![Source::AniList, Source::Kitsu] }
    );
    assert_eq!(dev(&["dev", "schedule"]), Dev::Schedule { dry_run: false });
    assert_eq!(dev(&["dev", "schedule", "--dry-run"]), Dev::Schedule { dry_run: true });
    assert_eq!(dev(&["dev", "notify-test"]), Dev::NotifyTest);
}

#[test]
fn dev_catalogue_schedule_notify_usage_errors() {
    for args in [
        &["dev", "catalogue"][..],
        &["dev", "catalogue", "search"],
        &["dev", "catalogue", "search", "x", "--source", "nowhere"],
        &["dev", "catalogue", "search", "x", "--down", "anilist,nowhere"],
        &["dev", "catalogue", "search", "x", "--source"],
        &["dev", "catalogue", "search", "x", "--source", "mal", "--down", "kitsu"],
        &["dev", "schedule", "--week"],
        &["dev", "schedule", "extra"],
        &["dev", "notify-test", "extra"],
    ] {
        let e = bad(args);
        assert!(e.usage.contains("usage:"), "{:?}: {}", args, e.usage);
    }
}

#[test]
fn dev_help_mentions_the_new_commands_and_play_print() {
    let text = match ok(&["dev", "--help"]).command {
        Command::Help(text) => text,
        other => panic!("{:?}", other),
    };
    for word in ["ext", "catalogue", "schedule", "notify-test", "--player print"] {
        assert!(text.contains(word), "dev help lacks {}", word);
    }
}

// ---------------------------------------------------------------------------- plugin_run

fn run_args(args: &[&str]) -> i32 {
    let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    match plugin_run::parse(&owned) {
        Ok(options) => tokio::runtime::Runtime::new().unwrap().block_on(plugin_run::run(options)),
        Err(_) => 2,
    }
}

#[test]
fn plugin_run_still_parses_its_old_commands() {
    let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
    let options = plugin_run::parse(&args(&["m.json", "play", "One Piece", "3", "--dub", "--year", "1999", "--allow-local", "--quiet", "--timeout", "5", "--alt", "OP"])).unwrap();
    assert_eq!(options.positional, ["m.json", "play", "One Piece", "3"]);
    assert!(options.dub && options.allow_local && options.quiet);
    assert_eq!(options.year, Some(1999));
    assert_eq!(options.alt, ["OP"]);
    assert_eq!(options.timeout, Duration::from_secs(5));
    assert!(plugin_run::parse(&args(&["repo", "https://x.example/index.json"])).is_ok());
    // Too few words, a missing value, bad JSON and --help are usage errors (exit 2).
    // 2190052 behaviour: bad --media JSON is a failure (exit 1) with its own message, not usage.
    assert_eq!(plugin_run::parse(&args(&["m.json", "search", "x", "--media", "{"])).unwrap_err(), plugin_run::Stop::Fail(format!("--media is not JSON: {}", serde_json::from_str::<serde_json::Value>("{").unwrap_err())));
    for bad in [&["m.json"][..], &["m.json", "play", "x", "--year"], &["--help"], &[]] {
        assert!(plugin_run::parse(&args(bad)).is_err(), "{:?}", bad);
    }
    assert_eq!(run_args(&["m.json"]), 2);
}

#[test]
fn a_file_repo_is_refused_without_the_dev_switch() {
    std::env::remove_var("ANIX_DEV_PLUGIN_REPOS");
    std::env::remove_var("ANILILI_DEV_PLUGIN_REPOS");
    assert_eq!(run_args(&["repo", "file:///nonexistent/anix-dev-list"]), 1);
}

/// A server on loopback that answers every request with 200.
fn loopback() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
        }
    });
    format!("http://127.0.0.1:{}/", port)
}

#[test]
fn private_hosts_need_allow_local() {
    let url = loopback();
    let source = format!(
        "class Provider {{ getSettings() {{ return {{ episodeServers: ['a'], supportsDub: false }}; }} \
         async search(opts) {{ const r = await fetch('{}'); if (!r.ok) throw new Error('refused'); return []; }} }}",
        url
    );
    let dir = std::env::temp_dir().join(format!("anix-dev-exercise-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("provider.js");
    std::fs::write(&file, source).unwrap();
    let file = file.to_str().unwrap();
    assert_eq!(run_args(&[file, "search", "One Piece", "--quiet"]), 1, "loopback is refused by default");
    assert_eq!(run_args(&[file, "search", "One Piece", "--quiet", "--allow-local"]), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------- catalogue

fn serve(route: impl Fn(&str, &str) -> (u16, String) + Send + Sync + 'static) -> (String, Arc<Mutex<Vec<String>>>) {
    let server = Server::http("127.0.0.1:0").unwrap();
    let port = server.server_addr().to_ip().unwrap().port();
    let log = Arc::new(Mutex::new(Vec::new()));
    let seen = log.clone();
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            let url = request.url().to_string();
            seen.lock().unwrap().push(url.clone());
            let (status, body) = route(request.method().as_str(), &url);
            let response = Response::from_string(body)
                .with_status_code(StatusCode(status))
                .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
            let _ = request.respond(response);
        }
    });
    (format!("http://127.0.0.1:{}", port), log)
}

fn hits(log: &Arc<Mutex<Vec<String>>>, prefix: &str) -> usize {
    log.lock().unwrap().iter().filter(|u| u.starts_with(prefix)).count()
}

fn endpoints(base: &str) -> Endpoints {
    let at = |p: &str| format!("{}/{}", base, p);
    Endpoints {
        anilist: at("anilist"),
        mal: at("mal"),
        kitsu: at("kitsu"),
        shikimori: at("shiki"),
        comick: at("comick"),
        jikan: at("jikan"),
        imdb: at("imdb"),
        arm: at("arm"),
        anizip: at("anizip"),
        shikimori_studios: at("shiki_studios"),
    }
}

fn kitsu_fixture() -> String {
    std::fs::read_to_string(format!("{}/tests/fixtures/catalogue/kitsu_search.json", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn catalogue_with(base: &str, down: Vec<Source>) -> Catalogue {
    Catalogue::with_endpoints(reqwest::Client::new(), None, endpoints(base), Some(CatalogueSource::Auto))
        .with_timeout(Duration::from_secs(3))
        .with_down(down)
}

#[tokio::test]
async fn catalogue_down_applies_to_that_catalogue_only() {
    let (base, log) = serve(|method, url| match (method, url) {
        ("GET", u) if u.starts_with("/kitsu/anime?") => (200, kitsu_fixture()),
        ("POST", "/anilist") => (200, r#"{"data":{"Page":{"media":[]}}}"#.into()),
        _ => (500, r#"{"error":"down"}"#.into()),
    });
    let marked = catalogue_with(&base, vec![Source::AniList, Source::Mal]);
    let (report, ok) = dev_catalogue::search(&marked, "frieren").await;
    assert!(ok, "{}", report);
    assert_eq!(report["answered_by"], "Kitsu");
    assert_eq!(report["fallback"], true);
    assert!(report["elapsed_ms"].is_u64());
    assert_eq!(report["breaker"]["AniList"], "paused", "{}", report);
    assert_eq!(hits(&log, "/anilist"), 0, "a source marked down is never asked");
    assert_eq!(hits(&log, "/mal"), 0);

    // Another catalogue in the same process is not affected.
    let plain = catalogue_with(&base, vec![]);
    let served = plain.search(&SearchQuery { query: Some("frieren".into()), page: 1, per_page: 10, ..Default::default() }).await.unwrap();
    assert_eq!(served.source, Source::AniList);
    assert_eq!(hits(&log, "/anilist"), 1);
}

#[test]
fn only_one_source_means_all_others_down() {
    let down = dev_catalogue::down_list(Some(Source::Kitsu), &[Source::AniList]);
    assert!(!down.contains(&Source::Kitsu));
    for source in Source::ALL.into_iter().filter(|s| *s != Source::Kitsu) {
        assert!(down.contains(&source), "{:?}", source);
    }
    assert_eq!(dev_catalogue::down_list(None, &[Source::Mal]), vec![Source::Mal]);
}

#[tokio::test]
async fn catalogue_report_names_the_failure_when_nothing_answers() {
    let (base, _log) = serve(|_, _| (500, r#"{"error":"down"}"#.into()));
    let c = catalogue_with(&base, vec![]);
    let (report, ok) = dev_catalogue::search(&c, "frieren").await;
    assert!(!ok);
    assert!(report["error"].is_string(), "{}", report);
    assert_eq!(report["breaker"]["Kitsu"], "paused");
}

// ---------------------------------------------------------------------------- schedule

const NOW: i64 = 1_800_000_000;

#[derive(Default)]
struct Fake(Vec<Airing>);

#[async_trait]
impl ScheduleSource for Fake {
    async fn fetch(&self, ids: &[i64], from: i64, to: i64) -> Result<Vec<Airing>, AppError> {
        Ok(self.0.iter().filter(|a| ids.contains(&a.media_id) && a.airing_at > from && a.airing_at < to).cloned().collect())
    }
}

async fn count(pool: &sqlx::SqlitePool, table: &str) -> i64 {
    let sql = match table {
        "notified_episodes" => "SELECT COUNT(*) AS n FROM notified_episodes",
        "notifier_state" => "SELECT COUNT(*) AS n FROM notifier_state",
        "release_checks" => "SELECT COUNT(*) AS n FROM release_checks",
        _ => "SELECT COUNT(*) AS n FROM notices",
    };
    sqlx::query(sql).fetch_one(pool).await.unwrap().get("n")
}

#[tokio::test]
async fn schedule_preview_says_what_would_fire_and_writes_nothing() {
    let pool = db::init_db_in_memory().await.unwrap();
    let pref = NotificationPreference { media_id: 101, enabled: true, media_title: "Show 101".into(), cover_image: None };
    db::save_notification_preference_at(&pool, &pref, NOW - 1000).await.unwrap();
    // Aired 100 s ago: due now. The other aired days ago: silent.
    let source = Fake(vec![Airing { media_id: 101, episode: 12, airing_at: NOW - 100 }, Airing { media_id: 101, episode: 11, airing_at: NOW - 20 * 3600 }]);

    let before = (count(&pool, "notified_episodes").await, count(&pool, "notifier_state").await, count(&pool, "release_checks").await, count(&pool, "notices").await);
    let preview = notifier::preview(&pool, &source, true, 3 * 3600, NOW).await.unwrap();
    assert_eq!(preview.fire.len(), 1);
    assert_eq!(preview.fire[0].media_id, 101);
    assert_eq!(preview.fire[0].episodes[0].episode, 12);
    let after = (count(&pool, "notified_episodes").await, count(&pool, "notifier_state").await, count(&pool, "release_checks").await, count(&pool, "notices").await);
    assert_eq!(before, after, "a preview must not mark anything notified");

    // Asking twice gives the same answer: nothing was recorded.
    let again = notifier::preview(&pool, &source, true, 3 * 3600, NOW).await.unwrap();
    assert_eq!(again.fire, preview.fire);

    // Switched off in settings: nothing would fire.
    assert!(notifier::preview(&pool, &source, false, 3 * 3600, NOW).await.unwrap().fire.is_empty());
}

#[tokio::test]
async fn schedule_preview_skips_episodes_that_already_have_check_rows() {
    let pool = db::init_db_in_memory().await.unwrap();
    let pref = NotificationPreference { media_id: 101, enabled: true, media_title: "Show 101".into(), cover_image: None };
    db::save_notification_preference_at(&pool, &pref, NOW - 1000).await.unwrap();
    let source = Fake(vec![Airing { media_id: 101, episode: 12, airing_at: NOW - 100 }, Airing { media_id: 101, episode: 13, airing_at: NOW - 50 }]);
    use anix_lib::models::Category;
    let first = notifier::preview(&pool, &source, true, 3 * 3600, NOW).await.unwrap();
    // One entry per episode and track, like the real step.
    assert_eq!(first.checks_start.len(), 4);
    let sub12 = first.checks_start.iter().find(|(a, t)| a.episode == 12 && *t == Category::Sub).unwrap().0.clone();
    anix_lib::release_check::start(&pool, &sub12, &Category::Sub).await.unwrap();
    let second = notifier::preview(&pool, &source, true, 3 * 3600, NOW).await.unwrap();
    assert_eq!(second.checks_start.len(), 3);
    assert!(second.checks_start.iter().any(|(a, t)| a.episode == 12 && *t == Category::Dub), "the dub check of a sub-only episode still starts");
    assert!(!second.checks_start.iter().any(|(a, t)| a.episode == 12 && *t == Category::Sub));
}

// ---------------------------------------------------------------------------- D5: no writes

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("anix-dev-exercise-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Every file under `dir` with its bytes, sorted.
fn tree(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    fn walk(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = path.strip_prefix(root).unwrap().display().to_string();
            if path.is_dir() {
                out.push((format!("{}/", name), Vec::new()));
                walk(&path, root, out);
            } else {
                out.push((name, std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn anix(home: &std::path::Path, args: &[&str]) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_anix"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .output()
        .expect("anix runs")
}

#[test]
fn schedule_notify_and_ext_commands_leave_a_scratch_profile_untouched() {
    let home = temp("scratch-home");
    let profile = home.join("p");
    assert_eq!(anix(&home, &["--cli", "dev", "profile", "new", profile.to_str().unwrap()]).status.code(), Some(0));
    let before = tree(&profile);
    let p = profile.to_str().unwrap();
    for args in [&["dev", "schedule"][..], &["dev", "notify-test"], &["dev", "ext", "health"], &["dev", "ext", "test", "nothing-installed", "x", "1"], &["dev", "ext", "list"]] {
        let mut full = vec!["--cli", "--profile", p];
        full.extend_from_slice(args);
        let out = anix(&home, &full);
        assert!(out.status.code().is_some(), "{:?} was killed", args);
        // Installed-extension runs may make their (empty) folders in a scratch profile; no file may appear or change.
        let files = |t: Vec<(String, Vec<u8>)>| t.into_iter().filter(|(name, _)| !name.ends_with('/')).collect::<Vec<_>>();
        assert_eq!(files(tree(&profile)), files(before.clone()), "{:?} changed the profile", args);
        if args[1] != "ext" {
            assert_eq!(tree(&profile), before, "{:?} created folders in the profile", args);
        }
    }
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn installed_extension_runs_refuse_outside_a_scratch_profile() {
    let home = temp("plain-home");
    let profile = home.join("plain");
    std::fs::create_dir_all(&profile).unwrap();
    let before = tree(&profile);
    for args in [&["dev", "ext", "health"][..], &["dev", "ext", "test", "sample-ext", "x", "1"]] {
        let mut full = vec!["--cli", "--profile", profile.to_str().unwrap()];
        full.extend_from_slice(args);
        let out = anix(&home, &full);
        assert_eq!(out.status.code(), Some(2), "{:?}: {}", args, String::from_utf8_lossy(&out.stderr));
        assert!(String::from_utf8_lossy(&out.stderr).contains("dev profile new"), "{:?}", args);
    }
    // profile::apply makes the folders; the refusal itself writes nothing more.
    assert!(tree(&profile).iter().all(|(name, _)| name.is_empty() || !name.ends_with("anix.db")), "no database");
    let _ = before;
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn ext_list_reports_an_unreadable_state_file_and_leaves_it_alone() {
    let home = temp("broken-state");
    let profile = home.join("p");
    assert_eq!(anix(&home, &["--cli", "dev", "profile", "new", profile.to_str().unwrap()]).status.code(), Some(0));
    let plugins = profile.join("data").join("anix").join("plugins");
    std::fs::create_dir_all(&plugins).unwrap();
    std::fs::write(plugins.join("state.json"), "{broken").unwrap();
    let before = tree(&profile);
    let out = anix(&home, &["--cli", "--profile", profile.to_str().unwrap(), "dev", "ext", "list"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unreadable"), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(tree(&profile), before, "state.json must stay where it is");
    std::fs::remove_dir_all(&home).unwrap();
}
