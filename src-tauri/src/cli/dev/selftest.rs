//! `dev selftest`: offline checks in a scratch profile. One line per check; exit 0 when all pass.

use crate::cli::out::{Out, EXIT_FAILED, EXIT_OK};
use crate::profile;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

type Check = Result<String, String>;

/// What `prepare` set up: the temporary profile and the real timer's state before anything ran.
pub struct Scratch {
    dir: PathBuf,
    timer_before: Option<String>,
}

/// Makes the selftest's own temporary profile and points this process at it, whatever profile
/// was active (the user's files are never touched). Call before the async runtime starts: it
/// changes the environment.
pub fn prepare() -> Result<Scratch, String> {
    let timer_before = super::doctor::timer_state();
    // Always a fresh folder: `create_dir` fails when the name is taken, so nothing that was
    // there before can be mistaken for the profile.
    let dir = std::env::temp_dir().join(format!("anix-selftest-{}-{:016x}", std::process::id(), rand::random::<u64>()));
    std::fs::create_dir(&dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    let dir = profile::create(&dir)?;
    profile::apply(&dir).map_err(|e| e.to_string())?;
    Ok(Scratch { dir, timer_before })
}

pub async fn run(out: Out, scratch: Scratch, net: bool) -> i32 {
    let Scratch { dir, timer_before } = scratch;
    let mut checks: Vec<(&str, Check)> = Vec::new();
    checks.push(("database", database().await));
    checks.push(("migration", migration(&dir).await));
    checks.push(("settings", settings()));
    checks.extend(proxy(&dir).await);
    checks.push(("extension", extension().await));
    checks.push(("catalogue-saved", catalogue_saved().await));
    checks.push(("player-command", player_command()));
    checks.push(("libmpv", libmpv()));
    if net {
        checks.push(("catalogue-net", catalogue_net().await));
    }
    checks.push(("leftovers", leftovers(&dir, timer_before.as_deref())));
    checks.push(("cleanup", profile::remove(&dir).map(|()| "the temporary profile is removed".to_string())));

    let ok = checks.iter().all(|(_, c)| c.is_ok());
    let items: Vec<Value> = checks
        .iter()
        .map(|(name, check)| match check {
            Ok(detail) => json!({ "name": name, "ok": true, "detail": detail }),
            Err(detail) => json!({ "name": name, "ok": false, "detail": detail }),
        })
        .collect();
    if out.json {
        out.emit(&json!({ "ok": ok, "checks": items }));
    } else {
        for item in &items {
            let mark = if item["ok"] == true { "ok  " } else { "FAIL" };
            println!("{} {:<14} {}", mark, item["name"].as_str().unwrap_or(""), item["detail"].as_str().unwrap_or(""));
        }
    }
    if ok { EXIT_OK } else { EXIT_FAILED }
}

async fn database() -> Check {
    let state = crate::headless::state().await.map_err(|e| e.to_string())?;
    let tables: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('watchlist', 'watch_history', 'notices')",
    )
    .fetch_one(&state.pool)
    .await
    .map_err(|e| e.to_string())?;
    // Migrating again must change nothing.
    crate::db::run_migrations(&state.pool).await.map_err(|e| e.to_string())?;
    if tables != 3 {
        return Err(format!("expected 3 core tables, found {}", tables));
    }
    let message = format!("created and migrated twice; {} extensions installed", state.plugins.list_plugins().len());
    // Closed before the profile is removed.
    state.pool.close().await;
    Ok(message)
}

fn settings() -> Check {
    let dir = crate::db::get_config_dir().map_err(|e| e.to_string())?;
    let path = dir.join("settings.json");
    let written = json!({ "app_language": "en", "anilist_token": "selftest-secret", "mal_access_token": "selftest-secret" });
    std::fs::write(&path, written.to_string()).map_err(|e| e.to_string())?;
    let mut read = crate::commands::settings::saved_settings();
    if read != written {
        return Err("the settings read back differ from what was written".to_string());
    }
    crate::accounts::store::redact_secrets(&mut read);
    if read.to_string().contains("selftest-secret") || read["app_language"] != "en" {
        return Err("redaction left a login or dropped a setting".to_string());
    }
    Ok("round-trip ok; logins redacted".to_string())
}

async fn proxy(dir: &Path) -> Vec<(&'static str, Check)> {
    let result = proxy_checks(dir).await;
    match result {
        Ok(checks) => checks,
        Err(e) => vec![("proxy", Err(e))],
    }
}

fn status_of(response: Result<reqwest::Response, reqwest::Error>) -> Result<u16, String> {
    response.map(|r| r.status().as_u16()).map_err(|e| e.without_url().to_string())
}

async fn proxy_checks(dir: &Path) -> Result<Vec<(&'static str, Check)>, String> {
    let video: PathBuf = dir.join("selftest.mp4");
    std::fs::write(&video, b"anix selftest").map_err(|e| e.to_string())?;
    let key = crate::local_media::register_playable(crate::local_media::PlayableKind::Video, &video).map_err(|e| e.to_string())?;
    let base = crate::stream_proxy::start()?;
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().map_err(|e| e.to_string())?;

    let served = status_of(client.get(format!("{}/local/{}", base, key)).send().await);
    let (host, token) = base.rsplit_once('/').ok_or("the proxy address has no token")?;
    let wrong = status_of(client.get(format!("{}/{}/local/{}", host, "0".repeat(token.len()), key)).send().await);

    // A loopback server the proxy must not be talked into fetching from.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let reached = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let seen = reached.clone();
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            seen.store(true, std::sync::atomic::Ordering::SeqCst);
            let _ = stream.read(&mut [0u8; 512]);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
        }
    });
    let private = status_of(client.get(format!("{}/proxy?url=http://127.0.0.1:{}/x", base, port)).send().await);
    tokio::time::sleep(Duration::from_millis(100)).await;

    let expect = |got: Result<u16, String>, want: u16, what: &str| -> Check {
        match got {
            Ok(code) if code == want => Ok(what.to_string()),
            Ok(code) => Err(format!("{}: expected {}, got {}", what, want, code)),
            Err(e) => Err(format!("{}: {}", what, e)),
        }
    };
    Ok(vec![
        ("proxy-200", expect(served, 200, "a registered local file is served")),
        ("proxy-token", expect(wrong, 403, "a wrong token is refused (403)")),
        (
            "proxy-private",
            match private {
                Ok(200) => Err("a private upstream was fetched through the proxy".to_string()),
                _ if reached.load(std::sync::atomic::Ordering::SeqCst) => Err("the proxy connected to a private upstream".to_string()),
                Ok(code) => Ok(format!("a private upstream is refused ({})", code)),
                Err(e) => Err(e),
            },
        ),
    ])
}

/// The `watch_history` table as it was before per-episode rows (one row per anime).
const OLD_WATCH_HISTORY: &str = "CREATE TABLE watch_history (anilist_id INTEGER PRIMARY KEY, episode_number REAL NOT NULL DEFAULT 1.0, \
    episode_title TEXT, provider TEXT NOT NULL DEFAULT 'auto', category TEXT NOT NULL DEFAULT 'sub', position_ms INTEGER NOT NULL DEFAULT 0, \
    duration_ms INTEGER NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL DEFAULT 0, from_remote INTEGER NOT NULL DEFAULT 0, \
    title TEXT NOT NULL DEFAULT '', cover TEXT)";

/// A database in the old layout is brought up to date and keeps its row.
async fn migration(dir: &Path) -> Check {
    let path = dir.join("old-layout.db");
    let e = |e: sqlx::Error| e.to_string();
    let options = sqlx::sqlite::SqliteConnectOptions::new().filename(&path).create_if_missing(true);
    let old = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect_with(options).await.map_err(e)?;
    sqlx::query(OLD_WATCH_HISTORY).execute(&old).await.map_err(e)?;
    sqlx::query("INSERT INTO watch_history (anilist_id, episode_number, position_ms, duration_ms, title) VALUES (154587, 3.0, 1000000, 1440000, 'Old row')")
        .execute(&old)
        .await
        .map_err(e)?;
    old.close().await;

    let pool = crate::db::init_db_at(&path).await.map_err(|e| e.to_string())?;
    let key: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info('watch_history') WHERE pk > 0").fetch_one(&pool).await.map_err(e)?;
    let rows = crate::db::get_watch_history(&pool).await.map_err(|e| e.to_string())?;
    pool.close().await;
    match rows.as_slice() {
        [row] if key == 2 && row.anilist_id == 154587 && row.episode_number == 3.0 && row.title == "Old row" => {
            Ok("an old watch_history was migrated and kept its row".to_string())
        }
        _ => Err(format!("the old layout was not migrated cleanly (key columns {}, {} rows)", key, rows.len())),
    }
}

struct NoSession;

#[async_trait::async_trait]
impl crate::web_session::SiteSession for NoSession {
    fn available(&self) -> bool {
        false
    }
    fn state(&self, _site: &'static crate::web_session::SiteSpec) -> crate::web_session::SessionState {
        crate::web_session::SessionState::Cold
    }
    async fn fetch(
        &self,
        _site: &'static crate::web_session::SiteSpec,
        _request: &crate::web_session::WebRequest,
        _timeout: Duration,
    ) -> Result<crate::web_session::WebResponse, crate::error::AppError> {
        Err(crate::error::AppError::Other("no in-app browser in a selftest".to_string()))
    }
}

/// Answers the fixture extension's three requests on a loopback port until `stop` is set.
fn fixture_site(stop: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Result<(String, std::thread::JoinHandle<()>), String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let base = format!("http://{}", listener.local_addr().map_err(|e| e.to_string())?);
    let video = format!("{}/video.m3u8", base);
    let handle = std::thread::spawn(move || {
        for stream in listener.incoming() {
            if stop.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let Ok(mut stream) = stream else { continue };
            let mut buffer = [0u8; 2048];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let head = String::from_utf8_lossy(&buffer[..read]);
            let path = head.split_whitespace().nth(1).unwrap_or("");
            let body = match path.split('?').next().unwrap_or("") {
                "/search" => json!([{ "id": "show-1", "title": "Selftest Show", "url": "/show-1" }]),
                "/episodes" => json!([{ "id": "ep-1", "number": 1, "url": "/ep-1", "title": "First" }]),
                "/server" => json!({ "server": "main", "headers": {}, "videoSources": [{ "url": video, "type": "m3u8", "quality": "auto", "subtitles": [] }] }),
                _ => json!(null),
            }
            .to_string();
            let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).as_bytes());
        }
    });
    Ok((base, handle))
}

/// The extension runtime runs a small bundled extension: search, episodes, server.
async fn extension() -> Check {
    use crate::plugins::engine::{EngineLimits, EngineSpec, PluginRuntime};
    use crate::web_session::SessionUse;
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (base, handle) = fixture_site(stop.clone())?;
    let spec = EngineSpec {
        id: "selftest".to_string(),
        source: include_str!("selftest_extension.js").replace("__BASE__", &base),
        typescript: false,
        preferences: std::collections::HashMap::new(),
        limits: EngineLimits::default(),
        session: std::sync::Arc::new(NoSession),
        allow_private_network: true,
        log: Some(std::sync::Arc::new(|_, _| {})),
    };
    let runtime = PluginRuntime::new(spec);
    let result = async {
        let wait = Duration::from_secs(10);
        let found = runtime.call("search", &[json!({ "query": "Selftest", "dub": false })], wait, SessionUse::Existing).await.map_err(|e| e.reason())?;
        let id = found[0]["id"].as_str().ok_or("search returned no id")?.to_string();
        let episodes = runtime.call("findEpisodes", &[json!(id)], wait, SessionUse::Existing).await.map_err(|e| e.reason())?;
        let episode = episodes.get(0).filter(|e| e["number"] == 1).ok_or("findEpisodes returned no episode 1")?.clone();
        let server = runtime.call("findEpisodeServer", &[episode, json!("main")], wait, SessionUse::Existing).await.map_err(|e| e.reason())?;
        server["videoSources"][0]["url"].as_str().map(str::to_string).ok_or_else(|| "findEpisodeServer returned no stream".to_string())
    }
    .await;
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = std::net::TcpStream::connect(base.trim_start_matches("http://"));
    let _ = handle.join();
    result.map(|url| format!("search, episodes and server ran; stream {}", url.rsplit('/').next().unwrap_or("")))
}

/// A page saved while the catalogue answered is what an offline start shows, with its source.
async fn catalogue_saved() -> Check {
    use crate::offline::{self, Kind};
    let pool = crate::db::init_db().await.map_err(|e| e.to_string())?;
    let result = async {
        let data = json!({ "results": ["Selftest Show"] });
        offline::store_from(&pool, Kind::Search, "selftest", &data, Some("mal")).await.map_err(|e| e.to_string())?;
        let saved = offline::load_saved(&pool, Kind::Search, "selftest", crate::db::current_unix_timestamp())
            .await
            .map_err(|e| e.to_string())?
            .ok_or("the saved answer is missing")?;
        if saved.value != data || saved.source.as_deref() != Some("mal") {
            return Err("the saved answer differs from what was stored".to_string());
        }
        Ok("a saved answer is read back with its source".to_string())
    }
    .await;
    pool.close().await;
    result
}

/// The command line `--player print` shows for mpv (and VLC).
fn player_command() -> Check {
    let args = crate::commands::player::stream_player_args("mpv", "https://example.com/v.m3u8", Some("Title - 1"), Some("https://example.com/"))?;
    let line = crate::cli::watch::shell_line("mpv", &args);
    let expected = "mpv '--title=Title - 1' --referrer=https://example.com/ -- https://example.com/v.m3u8";
    if line != expected {
        return Err(format!("unexpected mpv command: {}", line));
    }
    let vlc = crate::commands::player::stream_player_args("vlc", "https://example.com/v.m3u8", None, None)?;
    if vlc != ["https://example.com/v.m3u8"] {
        return Err(format!("unexpected vlc arguments: {:?}", vlc));
    }
    Ok(line)
}

/// The bundled libmpv loads, when there is one.
fn libmpv() -> Check {
    let bundled = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("../lib/anix/libmpv.so.2"))).filter(|p| p.exists());
    let Some(path) = bundled else { return Ok("ok, not bundled".to_string()) };
    let name = std::ffi::CString::new(path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    // SAFETY: a plain dlopen/dlclose pair on a path we just checked; no symbol is called.
    let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_LAZY) };
    if handle.is_null() {
        return Err(format!("{} does not load", path.display()));
    }
    unsafe { libc::dlclose(handle) };
    Ok(format!("{} loads", path.display()))
}

/// `--net`: at least one catalogue source answers.
async fn catalogue_net() -> Check {
    let report = super::doctor::report(true).await;
    let sources = report["catalogue"].as_array().cloned().unwrap_or_default();
    let reachable: Vec<&str> = sources.iter().filter(|s| s["reachable"] == true).filter_map(|s| s["source"].as_str()).collect();
    if reachable.is_empty() {
        return Err("no catalogue source answered".to_string());
    }
    Ok(format!("{} of {} sources answer: {}", reachable.len(), sources.len(), reachable.join(", ")))
}

/// Child processes of this one still running; files a profile must never get (autostart, the
/// timer units, the `anix://` handler); and the real timer's state, which must not have changed.
fn leftovers(dir: &Path, timer_before: Option<&str>) -> Check {
    let me = std::process::id();
    let children: Vec<String> = std::fs::read_dir("/proc")
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter_map(|e| {
                    let stat = std::fs::read_to_string(e.path().join("stat")).ok()?;
                    let after = &stat[stat.rfind(')')? + 2..];
                    let ppid: u32 = after.split_whitespace().nth(1)?.parse().ok()?;
                    (ppid == me).then(|| e.file_name().to_string_lossy().into_owned())
                })
                .collect()
        })
        .unwrap_or_default();
    if !children.is_empty() {
        return Err(format!("child processes still running: {}", children.join(", ")));
    }
    let hooks = [
        dir.join("config").join("systemd"),
        dir.join("config").join("autostart"),
        crate::system::url_handler::handler_path(&dir.join("data")),
    ];
    if let Some(found) = hooks.iter().find(|p| p.exists()) {
        return Err(format!("{} exists: a login-session hook was not refused", found.display()));
    }
    let timer = match (timer_before, super::doctor::timer_state()) {
        (Some(before), Some(after)) if before == after => format!("release-check timer unchanged ({})", after),
        (Some(before), Some(after)) => return Err(format!("the release-check timer changed: {} -> {}", before, after)),
        _ => "systemctl not available; timer not compared".to_string(),
    };
    Ok(format!("no child processes; no hook files; {}", timer))
}
