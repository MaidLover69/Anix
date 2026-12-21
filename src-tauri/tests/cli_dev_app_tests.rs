//! `dev seed`, `dev app` and `dev bundle`: seeding writes only into a scratch profile, the app
//! driver stops only the processes it recorded, and a bundle carries no logins.

use anix_lib::cli::args::{parse, AppCmd, Command, Dev, PlayerOp, SeedKind};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Output, Stdio};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("anix-cli-devapp-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn anix(home: &Path, args: &[&str]) -> Output {
    Process::new(env!("CARGO_BIN_EXE_anix"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .output()
        .expect("anix runs")
}

fn in_profile(home: &Path, dir: &Path, rest: &[&str]) -> Output {
    let mut all = vec!["--cli", "--profile", dir.to_str().unwrap()];
    all.extend_from_slice(rest);
    anix(home, &all)
}

fn new_profile(home: &Path, name: &str) -> PathBuf {
    let dir = home.join(name);
    let out = anix(home, &["--cli", "dev", "profile", "new", dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    dir
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn parsed(args: &[&str]) -> Command {
    let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    parse(&owned).unwrap_or_else(|e| panic!("{:?} should parse: {}", args, e.message)).command
}

fn refused(args: &[&str]) {
    let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    assert!(parse(&owned).is_err(), "{:?} should be a usage error", args);
}

fn dump(home: &Path, dir: &Path, table: &str) -> Vec<Value> {
    let out = in_profile(home, dir, &["dev", "db", "dump", table, "--limit", "500", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let value: Value = serde_json::from_str(&stdout(&out)).unwrap();
    value["rows"].as_array().cloned().unwrap_or_default()
}

fn app_dir(dir: &Path) -> PathBuf {
    dir.join("data").join("anix")
}

fn start_of(pid: u32) -> String {
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", pid)).unwrap();
    stat[stat.rfind(')').unwrap() + 1..].split_whitespace().nth(19).unwrap().to_string()
}

fn alive(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{}/stat", pid))
        .ok()
        .and_then(|s| s.rsplit_once(')').map(|(_, rest)| rest.trim_start().starts_with(|c| c != 'Z')))
        .unwrap_or(false)
}

#[test]
fn dev_seed_app_bundle_and_selftest_arguments_parse() {
    assert_eq!(parsed(&["dev", "seed", "history"]), Command::Dev(Dev::Seed(SeedKind::History)));
    for (word, kind) in [
        ("watchlist", SeedKind::Watchlist),
        ("notices", SeedKind::Notices),
        ("bookmarks", SeedKind::Bookmarks),
        ("downloads", SeedKind::Downloads),
        ("library", SeedKind::Library),
        ("crash-1", SeedKind::Crash1),
        ("crash-2", SeedKind::Crash2),
        ("rollback", SeedKind::Rollback),
        ("all", SeedKind::All),
    ] {
        assert_eq!(parsed(&["dev", "seed", word]), Command::Dev(Dev::Seed(kind)));
    }
    assert_eq!(parsed(&["dev", "app", "start"]), Command::Dev(Dev::App(AppCmd::Start { port: 4455, web_player: false, build: None })));
    assert_eq!(
        parsed(&["dev", "app", "start", "--port", "4466", "--web-player", "--build", "/x/anix"]),
        Command::Dev(Dev::App(AppCmd::Start { port: 4466, web_player: true, build: Some(PathBuf::from("/x/anix")) }))
    );
    assert_eq!(parsed(&["dev", "app", "go", "/settings"]), Command::Dev(Dev::App(AppCmd::Go { route: "/settings".into(), wait: 2 })));
    assert_eq!(parsed(&["dev", "app", "go", "/", "--wait", "5"]), Command::Dev(Dev::App(AppCmd::Go { route: "/".into(), wait: 5 })));
    assert_eq!(parsed(&["dev", "app", "eval", "1+1"]), Command::Dev(Dev::App(AppCmd::Eval("1+1".into()))));
    assert_eq!(
        parsed(&["dev", "app", "invoke", "get_settings", "{}"]),
        Command::Dev(Dev::App(AppCmd::Invoke { command: "get_settings".into(), args: "{}".into() }))
    );
    assert_eq!(parsed(&["dev", "app", "invoke", "get_settings"]), Command::Dev(Dev::App(AppCmd::Invoke { command: "get_settings".into(), args: "{}".into() })));
    assert_eq!(parsed(&["dev", "app", "shot", "/tmp/a.png"]), Command::Dev(Dev::App(AppCmd::Shot(PathBuf::from("/tmp/a.png")))));
    assert_eq!(parsed(&["dev", "app", "stop"]), Command::Dev(Dev::App(AppCmd::Stop)));
    for (words, op) in [(&["player"][..], PlayerOp::State), (&["player", "state"], PlayerOp::State), (&["player", "play"], PlayerOp::Play), (&["player", "pause"], PlayerOp::Pause), (&["player", "seek", "0"], PlayerOp::Seek(0)), (&["player", "seek", "90.5"], PlayerOp::Seek(90_500))] {
        let args: Vec<&str> = ["dev", "app"].into_iter().chain(words.iter().copied()).collect();
        assert_eq!(parsed(&args), Command::Dev(Dev::App(AppCmd::Player(op))));
    }
    assert_eq!(parsed(&["dev", "bundle", "/tmp/b.json.gz"]), Command::Dev(Dev::Bundle(PathBuf::from("/tmp/b.json.gz"))));
    assert_eq!(parsed(&["dev", "selftest"]), Command::Dev(Dev::Selftest { net: false }));
    assert_eq!(parsed(&["dev", "selftest", "--net"]), Command::Dev(Dev::Selftest { net: true }));
}

#[test]
fn dev_seed_app_and_bundle_misuse_is_a_usage_error() {
    for args in [
        &["dev", "seed"][..],
        &["dev", "seed", "nope"],
        &["dev", "seed", "history", "extra"],
        &["dev", "app"],
        &["dev", "app", "nope"],
        &["dev", "app", "start", "--port", "x"],
        &["dev", "app", "start", "--port", "0"],
        &["dev", "app", "start", "--port", "70000"],
        &["dev", "app", "go"],
        &["dev", "app", "go", "/", "--wait", "x"],
        &["dev", "app", "eval"],
        &["dev", "app", "invoke"],
        &["dev", "app", "shot"],
        &["dev", "app", "player", "seek"],
        &["dev", "app", "player", "seek", "-3"],
        &["dev", "app", "player", "seek", "nan"],
        &["dev", "app", "player", "seek", "inf"],
        &["dev", "app", "player", "seek", "1e9"],
        &["dev", "app", "player", "rewind"],
        &["dev", "app", "stop", "extra"],
        &["dev", "bundle"],
        &["dev", "bundle", "a", "b"],
    ] {
        refused(args);
    }
}

#[test]
fn seed_refuses_without_a_scratch_profile_and_writes_nothing() {
    let home = temp("refuse");
    // No profile at all.
    let out = anix(&home, &["--cli", "dev", "seed", "all"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("scratch"), "{}", String::from_utf8_lossy(&out.stderr));
    // A profile folder without the marker.
    let plain = home.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let out = in_profile(&home, &plain, &["dev", "seed", "all"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(std::fs::read_dir(&plain).unwrap().count(), 0, "nothing was written");
    assert_eq!(std::fs::read_dir(&home).unwrap().count(), 1, "nothing outside the folder either");
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn each_seed_kind_leaves_what_the_app_reads() {
    let home = temp("kinds");
    let dir = new_profile(&home, "p");
    let seed = |kind: &str| {
        let out = in_profile(&home, &dir, &["dev", "seed", kind]);
        assert_eq!(out.status.code(), Some(0), "{}: {}", kind, String::from_utf8_lossy(&out.stderr));
    };
    for kind in ["history", "watchlist", "notices", "bookmarks", "downloads", "library", "rollback", "crash-1"] {
        seed(kind);
    }
    assert!(dump(&home, &dir, "watch_history").len() >= 3);
    assert!(dump(&home, &dir, "watchlist").len() >= 3);
    assert!(dump(&home, &dir, "notices").len() >= 3);
    assert!(dump(&home, &dir, "episode_bookmarks").len() >= 2);

    let downloads = dump(&home, &dir, "downloads");
    assert!(downloads.len() >= 2);
    for row in &downloads {
        assert_ne!(row["status"], "QUEUED", "a queued row would start a network download");
        if row["status"] == "COMPLETED" {
            let file = PathBuf::from(row["file_path"].as_str().expect("a path"));
            assert!(file.starts_with(&dir), "{} is inside the profile", file.display());
            assert!(file.metadata().unwrap().len() > 0);
        }
    }
    let library: Vec<_> = walk(&dir.join("library"));
    assert!(library.len() >= 3, "{:?}", library);

    assert_eq!(std::fs::read_to_string(app_dir(&dir).join("running.marker")).unwrap().trim(), "1 1");
    seed("crash-2");
    assert_eq!(std::fs::read_to_string(app_dir(&dir).join("running.marker")).unwrap().trim(), "1 2");

    let record: Value = serde_json::from_slice(&std::fs::read(app_dir(&dir).join("update-rollback.json")).unwrap()).unwrap();
    assert!(record["from"].is_string() && record["to"].is_string() && record["backup"].is_string());
    let bak: Vec<_> = walk(&dir).into_iter().filter(|p| p.extension().is_some_and(|e| e == "bak")).collect();
    assert_eq!(bak.len(), 1, "{:?}", bak);
    std::fs::remove_dir_all(&home).unwrap();
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(walk(&path));
        } else {
            found.push(path);
        }
    }
    found
}

#[test]
fn seeding_twice_adds_nothing_and_does_not_fail() {
    let home = temp("twice");
    let dir = new_profile(&home, "p");
    let run = || {
        let out = in_profile(&home, &dir, &["dev", "seed", "all"]);
        assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    };
    run();
    let counts = |home: &Path| {
        ["watch_history", "watchlist", "notices", "episode_bookmarks", "downloads"].map(|t| dump(home, &dir, t).len())
    };
    let first = counts(&home);
    run();
    assert_eq!(counts(&home), first);
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn app_start_refuses_without_a_scratch_profile() {
    let home = temp("start-refuse");
    let out = anix(&home, &["--cli", "dev", "app", "start"]);
    assert_eq!(out.status.code(), Some(1));
    let plain = home.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    let out = in_profile(&home, &plain, &["dev", "app", "start"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(std::fs::read_dir(&plain).unwrap().count(), 0);
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn app_start_refuses_while_dev_app_json_names_a_live_process() {
    let home = temp("start-live");
    let dir = new_profile(&home, "p");
    let mut sleeper = Process::new("sleep").arg("60").spawn().unwrap();
    let record = format!(r#"{{"driver_pid":{},"driver_start":"{}","app_pid":null,"port":4455,"session":"x"}}"#, sleeper.id(), start_of(sleeper.id()));
    std::fs::write(dir.join("dev-app.json"), &record).unwrap();
    let out = in_profile(&home, &dir, &["dev", "app", "start", "--port", "4499"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("already"), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("dev-app.json")).unwrap(), record, "the record is kept");
    assert!(alive(sleeper.id()), "start never signals anything");
    sleeper.kill().unwrap();
    sleeper.wait().unwrap();
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn app_stop_signals_only_the_processes_in_dev_app_json() {
    let home = temp("stop");
    let dir = new_profile(&home, "p");
    let mut recorded = Process::new("sleep").arg("60").stdout(Stdio::null()).spawn().unwrap();
    let mut bystander = Process::new("sleep").arg("61").stdout(Stdio::null()).spawn().unwrap();
    std::fs::write(
        dir.join("dev-app.json"),
        format!(r#"{{"driver_pid":{},"driver_start":"{}","app_pid":null,"port":1,"session":"none"}}"#, recorded.id(), start_of(recorded.id())),
    )
    .unwrap();
    let out = in_profile(&home, &dir, &["dev", "app", "stop"]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    // Reaped here so a zombie does not look alive.
    let status = recorded.wait().unwrap();
    assert!(!status.success(), "the recorded process was stopped");
    assert!(alive(bystander.id()), "a process that is not in the record is never touched");
    assert!(!dir.join("dev-app.json").exists());
    bystander.kill().unwrap();
    bystander.wait().unwrap();
    // Stopping again with no record is not an error, and signals nothing.
    let out = in_profile(&home, &dir, &["dev", "app", "stop"]);
    assert_eq!(out.status.code(), Some(0));
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn stop_never_signals_a_pid_without_a_matching_start_time() {
    let home = temp("stop-guard");
    let dir = new_profile(&home, "p");
    let mut bystander = Process::new("sleep").arg("62").stdout(Stdio::null()).spawn().unwrap();
    let pid = bystander.id() as u64;
    for record in [
        // No start time at all.
        format!(r#"{{"driver_pid":{},"app_pid":null,"port":1,"session":"x"}}"#, pid),
        // A pid that only fits in 32 bits after truncation.
        format!(r#"{{"driver_pid":{},"app_pid":null,"port":1,"session":"x"}}"#, pid + 4_294_967_296),
        // A start time that is not the process's.
        format!(r#"{{"driver_pid":{},"driver_start":"1","app_pid":null,"port":1,"session":"x"}}"#, pid),
    ] {
        std::fs::write(dir.join("dev-app.json"), record).unwrap();
        let out = in_profile(&home, &dir, &["dev", "app", "stop"]);
        assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
        assert!(alive(bystander.id()), "an unmatched record must not stop the process");
    }
    bystander.kill().unwrap();
    bystander.wait().unwrap();
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn stop_also_stops_a_restarted_instance_of_the_recorded_binary_on_this_profile() {
    let home = temp("stop-restarted");
    let dir = new_profile(&home, "p");
    let other = new_profile(&home, "other");
    // A copy of the shell stands in for the app; it keeps running `sleep` as a child.
    let fake = home.join("fakeapp");
    std::fs::copy("/bin/sh", &fake).unwrap();
    let spawn = |profile: &Path| {
        Process::new(&fake)
            .args(["-c", "sleep 60; true", "x", "--profile"])
            .arg(profile)
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    };
    let mut mine = spawn(&dir);
    let mut elsewhere = spawn(&other);
    std::thread::sleep(std::time::Duration::from_millis(300));
    std::fs::write(
        dir.join("dev-app.json"),
        format!(r#"{{"driver_pid":null,"app_pid":null,"binary":"{}","port":1,"session":"x"}}"#, fake.display()),
    )
    .unwrap();
    let out = in_profile(&home, &dir, &["dev", "app", "stop"]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(!mine.wait().unwrap().success(), "the instance on this profile was stopped");
    assert!(alive(elsewhere.id()), "an instance on another profile is left alone");
    elsewhere.kill().unwrap();
    elsewhere.wait().unwrap();
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn stop_leaves_a_cli_run_of_the_same_binary_on_the_profile_alone() {
    let home = temp("stop-cli");
    let dir = new_profile(&home, "p");
    let mut cli = Process::new(env!("CARGO_BIN_EXE_anix"))
        .args(["--cli", "--profile"])
        .arg(&dir)
        .args(["dev", "log", "-f"])
        .env_clear()
        .env("HOME", &home)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    std::fs::write(
        dir.join("dev-app.json"),
        format!(r#"{{"driver_pid":null,"app_pid":null,"binary":"{}","port":1,"session":"x"}}"#, env!("CARGO_BIN_EXE_anix")),
    )
    .unwrap();
    let out = in_profile(&home, &dir, &["dev", "app", "stop"]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(cli.try_wait().unwrap().is_none(), "a `--cli` run is not the restarted app");
    cli.kill().unwrap();
    cli.wait().unwrap();
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn app_commands_without_a_running_app_fail_clearly() {
    let home = temp("noapp");
    let dir = new_profile(&home, "p");
    for rest in [&["dev", "app", "eval", "1"][..], &["dev", "app", "go", "/"], &["dev", "app", "shot", "/tmp/never.png"]] {
        let out = in_profile(&home, &dir, rest);
        assert_eq!(out.status.code(), Some(1), "{:?}", rest);
        assert!(String::from_utf8_lossy(&out.stderr).contains("dev app start"));
    }
    std::fs::remove_dir_all(&home).unwrap();
}

fn gunzip(path: &Path) -> String {
    use std::io::Read;
    let mut text = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap()).read_to_string(&mut text).unwrap();
    text
}

#[test]
fn bundle_has_the_report_and_no_logins_and_never_overwrites() {
    let home = temp("bundle");
    let dir = new_profile(&home, "p");
    let paths: Value = serde_json::from_str(&stdout(&in_profile(&home, &dir, &["dev", "paths", "--json"]))).unwrap();
    let config = PathBuf::from(paths["config"].as_str().unwrap());
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("settings.json"),
        r#"{"app_language":"en","anilist_token":"FAKE-LOGIN-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","mal_access_token":"FAKE-MAL-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","anilist_viewer_name":"FAKE-NAME-one","mal_user_name":"FAKE-NAME-two","comick_user_avatar":"FAKE-AVATAR"}"#,
    )
    .unwrap();
    let data = PathBuf::from(paths["data"].as_str().unwrap());
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("anix.log"), "2026-01-01 WARN token=FAKE-LOG-cccccccccccccccccccccccccccccccc failed\n").unwrap();

    let file = home.join("bundle.json.gz");
    let out = in_profile(&home, &dir, &["dev", "bundle", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let text = gunzip(&file);
    let bundle: Value = serde_json::from_str(&text).expect("JSON");
    assert!(bundle["version"].is_string() && bundle["doctor"]["version"].is_string());
    assert!(bundle["paths"].is_object());
    assert!(bundle["log"].as_array().unwrap().len() <= 500);
    assert!(!text.contains("FAKE-"), "no login or token reaches the bundle");
    // The profile's home appears nowhere, as a path or inside a file:// link.
    let home_dir = dir.join("home").to_string_lossy().into_owned();
    assert!(!text.contains(&home_dir), "no home path in the bundle");

    let before = std::fs::read(&file).unwrap();
    let again = in_profile(&home, &dir, &["dev", "bundle", file.to_str().unwrap()]);
    assert_eq!(again.status.code(), Some(1));
    assert_eq!(std::fs::read(&file).unwrap(), before, "the existing file is untouched");
    std::fs::remove_dir_all(&home).unwrap();
}

/// Needs a display and WebKitWebDriver: run by hand with `--ignored`.
#[test]
#[ignore = "needs a display"]
fn app_start_go_eval_shot_stop_against_the_real_window() {
    let home = temp("real");
    let dir = new_profile(&home, "p");
    let run = |rest: &[&str]| in_profile(&home, &dir, rest);
    assert_eq!(run(&["dev", "seed", "all"]).status.code(), Some(0));
    let start = run(&["dev", "app", "start", "--build", env!("CARGO_BIN_EXE_anix")]);
    assert_eq!(start.status.code(), Some(0), "{}", String::from_utf8_lossy(&start.stderr));
    let eval = run(&["dev", "app", "eval", "return document.title"]);
    assert_eq!(eval.status.code(), Some(0));
    let shot = home.join("shot.png");
    assert_eq!(run(&["dev", "app", "shot", shot.to_str().unwrap()]).status.code(), Some(0));
    assert!(shot.metadata().unwrap().len() > 100);
    assert_eq!(run(&["dev", "app", "stop"]).status.code(), Some(0));
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn app_stop_lets_the_app_quit_on_sigterm_before_the_webdriver_session_is_ended() {
    let home = temp("stop-graceful");
    let dir = new_profile(&home, "p");
    let exited = home.join("app-exited");
    // The app: a shell that, like Anix, finishes its exit steps on SIGTERM (the marker file stands for them).
    let mut app = Process::new("sh")
        .arg("-c")
        .arg(format!("trap 'touch \"{}\"; exit 0' TERM; while :; do sleep 0.1; done", exited.display()))
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut driver = Process::new("sleep").arg("60").stdout(Stdio::null()).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    // A fake WebDriver: records whether the app had already quit when the session delete arrived.
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let port = server.server_addr().to_ip().unwrap().port();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(None::<bool>));
    let (seen2, exited2) = (seen.clone(), exited.clone());
    let handle = std::thread::spawn(move || {
        if let Ok(Some(request)) = server.recv_timeout(std::time::Duration::from_secs(15)) {
            *seen2.lock().unwrap() = Some(exited2.exists());
            let _ = request.respond(tiny_http::Response::from_string("{}"));
        }
    });
    std::fs::write(
        dir.join("dev-app.json"),
        format!(
            r#"{{"driver_pid":{},"driver_start":"{}","app_pid":{},"app_start":"{}","port":{},"session":"s1"}}"#,
            driver.id(),
            start_of(driver.id()),
            app.id(),
            start_of(app.id()),
            port
        ),
    )
    .unwrap();
    let out = in_profile(&home, &dir, &["dev", "app", "stop"]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    handle.join().unwrap();
    assert_eq!(app.wait().unwrap().code(), Some(0), "the app ended through its own SIGTERM handler, not a kill");
    assert_eq!(*seen.lock().unwrap(), Some(true), "the app had quit before the session was deleted");
    let _ = driver.wait();
    std::fs::remove_dir_all(&home).unwrap();
}
