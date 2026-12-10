//! `anix --cli dev` and profiles: nothing is read or written outside a profile, the app's
//! single-instance and login-session hooks stay off with one, and the `dev` commands only read.

use anix_lib::profile;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("anix-cli-dev-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Runs the binary with a clean environment: `home` is the only place it could escape to.
fn anix(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_anix"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .output()
        .expect("anix runs")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn new_profile(home: &Path, name: &str) -> PathBuf {
    let dir = home.join(name);
    let out = anix(home, &["--cli", "dev", "profile", "new", dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    dir
}

fn is_empty_dir(dir: &Path) -> bool {
    std::fs::read_dir(dir).unwrap().next().is_none()
}

#[test]
fn profile_new_makes_a_marked_folder_and_rm_removes_it() {
    let home = temp("new");
    let dir = new_profile(&home, "p");
    assert!(dir.join(profile::MARKER).is_file());
    let out = anix(&home, &["--cli", "dev", "profile", "rm", dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    assert!(!dir.exists());
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn profile_rm_refuses_a_folder_without_the_marker() {
    let home = temp("rm");
    let dir = home.join("precious");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("file.txt"), "keep").unwrap();
    let out = anix(&home, &["--cli", "dev", "profile", "rm", dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(dir.join("file.txt").is_file(), "an unmarked folder is never deleted");
    // A missing folder and the root are refused too.
    assert!(profile::remove(&home.join("missing")).is_err());
    assert!(profile::remove(Path::new("/")).is_err());
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_profile_keeps_everything_inside_it() {
    let home = temp("iso");
    let dir = new_profile(&home, "p");
    let before: Vec<_> = std::fs::read_dir(&home).unwrap().map(|e| e.unwrap().path()).collect();
    for args in [
        &["dev", "doctor", "--json"][..],
        &["dev", "paths", "--json"],
        &["dev", "settings"],
        &["dev", "log"],
    ] {
        let mut all = vec!["--cli", "--profile", dir.to_str().unwrap()];
        all.extend_from_slice(args);
        let out = anix(&home, &all);
        assert_eq!(out.status.code(), Some(0), "{:?}: {}", args, String::from_utf8_lossy(&out.stderr));
    }
    let after: Vec<_> = std::fs::read_dir(&home).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(before, after, "nothing appeared next to the profile (no ~/.local, ~/.config, ~/.cache)");

    let paths: Value = serde_json::from_str(&stdout(&anix(
        &home,
        &["--cli", "--profile", dir.to_str().unwrap(), "dev", "paths", "--json"],
    )))
    .unwrap();
    for key in ["data", "config", "cache", "log", "plugins"] {
        let path = paths[key].as_str().unwrap_or_else(|| panic!("paths has {}", key));
        assert!(Path::new(path).starts_with(&dir), "{} = {} is inside the profile", key, path);
    }
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn the_profile_can_come_from_the_environment() {
    let home = temp("env");
    let dir = new_profile(&home, "p");
    let out = Command::new(env!("CARGO_BIN_EXE_anix"))
        .args(["--cli", "dev", "paths", "--json"])
        .env_clear()
        .env("HOME", &home)
        .env("ANIX_PROFILE", &dir)
        .output()
        .unwrap();
    let paths: Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert!(Path::new(paths["data"].as_str().unwrap()).starts_with(&dir));
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_profile_turns_the_session_hooks_off() {
    let dir = Path::new("/tmp/some-profile");
    assert!(profile::single_instance(None));
    assert!(!profile::single_instance(Some(dir)));
    assert!(profile::refusal(None).is_none());
    assert!(profile::refusal(Some(dir)).is_some());
}

#[test]
fn the_timer_autostart_and_url_handler_refuse_with_a_profile() {
    // The only test in this file that changes this process's environment. It first points
    // everything the hooks could reach (HOME, XDG, the user bus) into a temp folder, and uses a
    // program that does not exist, so a broken refusal still cannot touch the real session.
    let home = temp("hooks");
    profile::apply(&home).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", home.join("no-runtime"));
    let config = home.join("config");
    let exec = Path::new("/nonexistent/anix");
    assert!(anix_lib::system::background::install(&config, Some(exec)).is_err());
    assert!(anix_lib::system::background::install(&config, None).is_err(), "removing would touch the real timer");
    assert!(anix_lib::system::autostart::set_enabled(&config, Some(exec)).is_err());
    assert!(anix_lib::system::url_handler::register(&home, Path::new("/tmp/x.AppImage")).is_err());
    assert!(!config.exists() && !home.join("applications").exists(), "nothing was written");
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn the_app_side_gate_decides_from_the_profile() {
    use anix_lib::system::{profile_gate, SystemSettings};
    let asked = SystemSettings { start_with_desktop: true, background_alerts: false, minimize_to_tray: true };
    let quiet = SystemSettings::default();
    assert!(profile_gate(None, &asked).is_none());
    let (_, notice) = profile_gate(Some(Path::new("/tmp/p")), &asked).expect("gated");
    assert!(notice.is_some(), "a requested hook gets a visible notice");
    let (_, notice) = profile_gate(Some(Path::new("/tmp/p")), &quiet).expect("gated");
    assert!(notice.is_none());
    assert!(profile::refuse_session_change_for(Some(Path::new("/tmp/p"))).is_err());
    assert!(profile::refuse_session_change_for(None).is_ok());
}

#[test]
fn profile_new_refuses_a_folder_that_already_holds_files() {
    let home = temp("occupied");
    let dir = home.join("mine");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("keep.txt"), "x").unwrap();
    let out = anix(&home, &["--cli", "dev", "profile", "new", dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!dir.join(profile::MARKER).exists());
    // An empty existing folder is fine.
    let empty = home.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    assert_eq!(anix(&home, &["--cli", "dev", "profile", "new", empty.to_str().unwrap()]).status.code(), Some(0));
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_profile_flag_without_a_folder_is_refused_even_with_the_variable_set() {
    let home = temp("noflag");
    let other = new_profile(&home, "p");
    for args in [&["--cli", "dev", "paths", "--profile"][..], &["--background", "--profile"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_anix"))
            .args(args)
            .env_clear()
            .env("HOME", &home)
            .env("ANIX_PROFILE", &other)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{:?}", args);
        assert!(String::from_utf8_lossy(&out.stderr).contains("--profile needs a folder"));
    }
    assert!(profile::from_args(&["anix".into(), "--profile".into()]).is_err());
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn json_flag_applies_to_version_and_log() {
    let home = temp("json");
    let dir = new_profile(&home, "p");
    let version: Value = serde_json::from_str(&stdout(&anix(&home, &["--cli", "--version", "--json"]))).unwrap();
    assert_eq!(version["version"], env!("CARGO_PKG_VERSION"));
    let log = dir.join("data").join("anix");
    std::fs::create_dir_all(&log).unwrap();
    std::fs::write(log.join("anix.log"), "t  INFO one\nt  WARN two\n").unwrap();
    let out = anix(&home, &["--cli", "--profile", dir.to_str().unwrap(), "dev", "log", "--json", "--level", "warn"]);
    let parsed: Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(parsed["lines"], serde_json::json!(["t  WARN two"]));
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn doctor_creates_nothing() {
    let home = temp("doctor-ro");
    let dir = new_profile(&home, "p");
    let out = anix(&home, &["--cli", "--profile", dir.to_str().unwrap(), "dev", "doctor"]);
    assert_eq!(out.status.code(), Some(0));
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, vec![std::ffi::OsString::from(profile::MARKER)], "doctor made no folders");
    // Without a profile, nothing appears in HOME either.
    assert_eq!(anix(&home, &["--cli", "dev", "doctor", "--json"]).status.code(), Some(0));
    let mut entries: Vec<_> = std::fs::read_dir(&home).unwrap().map(|e| e.unwrap().file_name()).collect();
    entries.sort();
    assert_eq!(entries, vec![std::ffi::OsString::from("p")]);
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn settings_output_has_no_token() {
    let home = temp("settings");
    let dir = new_profile(&home, "p");
    let config = dir.join("config").join("anix");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("settings.json"),
        r#"{"app_language":"en","anilist_token":"SECRET-ANILIST","mal_access_token":"SECRET-MAL","comick_refresh_token":"SECRET-COMICK"}"#,
    )
    .unwrap();
    for json in [false, true] {
        let mut args = vec!["--cli", "--profile", dir.to_str().unwrap(), "dev", "settings"];
        if json {
            args.push("--json");
        }
        let out = anix(&home, &args);
        assert_eq!(out.status.code(), Some(0));
        let text = stdout(&out);
        assert!(text.contains("app_language"));
        assert!(!text.contains("SECRET"), "{}", text);
    }
    // doctor never prints one either.
    let out = anix(&home, &["--cli", "--profile", dir.to_str().unwrap(), "dev", "doctor", "--json"]);
    assert!(!stdout(&out).contains("SECRET"));
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn doctor_json_has_stable_keys() {
    let home = temp("doctor");
    let dir = new_profile(&home, "p");
    let out = anix(&home, &["--cli", "--profile", dir.to_str().unwrap(), "dev", "doctor", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    let doctor: Value = serde_json::from_str(&stdout(&out)).expect("valid JSON");
    for key in [
        "version", "build_kind", "profile", "paths", "safe_mode", "crash_marker", "libmpv", "tools",
        "extensions", "release_check_timer", "other_anix_pids",
    ] {
        assert!(doctor.get(key).is_some(), "doctor has {}", key);
    }
    assert_eq!(doctor["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(doctor["build_kind"], "dev");
    for tool in ["mpv", "vlc", "ffmpeg", "fzf"] {
        assert!(doctor["tools"].get(tool).is_some(), "tools has {}", tool);
    }
    assert!(doctor["extensions"]["count"].is_number() && doctor["extensions"]["enabled"].is_number());
    assert!(doctor["other_anix_pids"].is_array());
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn db_commands_read_and_the_connection_is_read_only() {
    let home = temp("db");
    let dir = new_profile(&home, "p");
    // No database yet: a clear failure, and none is created by a read command.
    let out = anix(&home, &["--cli", "--profile", dir.to_str().unwrap(), "dev", "db", "info"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(!dir.join("data").join("anix").join("anix.db").exists());

    // `selftest` creates a database in its own profile; make one here the way the app does.
    let db = dir.join("data").join("anix").join("anix.db");
    std::fs::create_dir_all(db.parent().unwrap()).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let pool = anix_lib::db::init_db_at(&db).await.unwrap();
        sqlx::query("INSERT INTO watchlist (anilist_id, title, added_at) VALUES (1, 'Test', 0)")
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
    });
    let args = |rest: &[&'static str]| {
        let mut all = vec!["--cli", "--profile", dir.to_str().unwrap()];
        all.extend_from_slice(rest);
        anix(&home, &all)
    };
    let info: Value = serde_json::from_str(&stdout(&args(&["dev", "db", "info", "--json"]))).unwrap();
    assert!(info["tables"]["watchlist"].as_i64() == Some(1), "{}", info);
    let check: Value = serde_json::from_str(&stdout(&args(&["dev", "db", "check", "--json"]))).unwrap();
    assert_eq!(check["integrity_check"], "ok");
    let dump: Value = serde_json::from_str(&stdout(&args(&["dev", "db", "dump", "watchlist", "--json"]))).unwrap();
    assert_eq!(dump["rows"][0]["title"], "Test");
    // A name that is not a table is refused, not interpolated into SQL.
    assert_eq!(args(&["dev", "db", "dump", "watchlist; DROP TABLE watchlist"]).status.code(), Some(1));

    rt.block_on(async {
        let pool = anix_lib::cli::dev::db::open_read_only(&db).await.unwrap();
        let write = sqlx::query("DELETE FROM watchlist").execute(&pool).await;
        assert!(write.is_err(), "a write through the read-only connection fails");
        pool.close().await;
    });
    std::fs::remove_dir_all(&home).unwrap();
}

/// Runs the binary with its temp folder inside `home/tmp`, so the selftest's own profile is visible.
fn selftest(home: &Path, extra: &[&str]) -> Output {
    let tmp = home.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let mut args = vec!["--cli"];
    args.extend_from_slice(extra);
    args.extend(["dev", "selftest", "--json"]);
    Command::new(env!("CARGO_BIN_EXE_anix"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("TMPDIR", &tmp)
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .output()
        .expect("anix runs")
}

#[test]
fn selftest_passes_offline_and_removes_its_profile() {
    let home = temp("selftest");
    let began = std::time::Instant::now();
    let out = selftest(&home, &[]);
    assert!(began.elapsed() < std::time::Duration::from_secs(30), "offline selftest takes under 30 s");
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{}\n{}", text, String::from_utf8_lossy(&out.stderr));
    let report: Value = serde_json::from_str(&text).expect("valid JSON");
    let checks = report["checks"].as_array().expect("checks");
    assert!(checks.len() >= 6);
    assert!(checks.iter().all(|c| c["ok"] == true), "{}", text);
    assert!(checks.iter().any(|c| c["name"] == "cleanup"));
    for name in ["migration", "extension", "catalogue-saved", "player-command", "libmpv"] {
        assert!(checks.iter().any(|c| c["name"] == name), "missing check {}", name);
    }
    assert!(!checks.iter().any(|c| c["name"] == "catalogue-net"), "the network check runs only with --net");
    assert!(is_empty_dir(&home.join("tmp")), "the temporary profile is gone");
    assert_eq!(std::fs::read_dir(&home).unwrap().count(), 1, "nothing but tmp in HOME");
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn selftest_never_touches_the_active_profile() {
    let home = temp("selftest-active");
    let dir = new_profile(&home, "p");
    let config = dir.join("config").join("anix");
    std::fs::create_dir_all(&config).unwrap();
    let settings = r#"{"app_language":"fr","anilist_token":"MINE"}"#;
    std::fs::write(config.join("settings.json"), settings).unwrap();
    let out = selftest(&home, &["--profile", dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    assert_eq!(std::fs::read_to_string(config.join("settings.json")).unwrap(), settings);
    assert!(!dir.join("data").exists() && !dir.join("selftest.mp4").exists());
    std::fs::remove_dir_all(&home).unwrap();
}
