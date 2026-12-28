//! Wave 8 polish of the command line: terminal-safe output, the hand-off target, read-only database
//! clean-up, `help` as a word and the TypeScript helper's name.

use anix_lib::cli::args::{parse, Command};
use anix_lib::cli::dev::db::{close_read_only, side_files};
use anix_lib::cli::ext::{health_line, hand_off_target, plugin_line};
use anix_lib::cli::out::{clean, fill, render_text};
use anix_lib::plugins::health::PluginHealth;
use anix_lib::plugins::registry::PluginInfo;
use serde_json::json;

const OSC: &str = "evil\x1b]52;c;aGk=\x07name\u{9b}31m\x7f";

fn has_no_control(text: &str) -> bool {
    text.chars().all(|c| !c.is_control() || c == '\n' || c == '\t')
}

#[test]
fn clean_replaces_escape_and_other_control_characters_but_keeps_ordinary_text() {
    let cleaned = clean(OSC);
    assert!(has_no_control(&cleaned), "{:?}", cleaned);
    assert!(cleaned.starts_with("evil") && cleaned.contains("name"));
    assert_eq!(clean("Sousou no Frieren · 第2期"), "Sousou no Frieren · 第2期");
}

#[test]
fn text_output_of_untrusted_names_and_errors_carries_no_control_sequences() {
    let rendered = render_text(&json!({ "name": OSC, "list": [OSC] }));
    assert!(has_no_control(&rendered.replace('\n', "")), "{:?}", rendered);

    let plugin = PluginInfo {
        id: "x".into(),
        name: OSC.into(),
        version: OSC.into(),
        author: String::new(),
        description: String::new(),
        icon: None,
        lang: "en".into(),
        repo_url: String::new(),
        enabled: true,
        status: "ready".into(),
        error: None,
        supports_dub: false,
        sub_languages: vec![],
        dub_languages: vec![],
        servers: vec![],
        configurable: false,
        stale: false,
        paused: None,
        regions: None,
        tested_in: vec![],
        subtitles: None,
    };
    let line = plugin_line("en", &plugin);
    assert!(!line.contains('\x1b') && !line.contains('\x07'), "{:?}", line);
    assert_eq!(line.matches('\t').count(), 2, "the columns stay tab separated");

    let health = PluginHealth { id: OSC.into(), status: "error".into(), latency_ms: 5, results: 0, error: Some(OSC.into()), checked_at_ms: 0 };
    assert!(has_no_control(&health_line("en", &health)));
    assert!(has_no_control(&fill("en", "cli_dl_failed", &[("title", OSC), ("episode", "1"), ("reason", OSC)])));
}

#[test]
fn json_output_keeps_the_exact_text() {
    let value = json!({ "name": OSC });
    let printed = serde_json::to_string_pretty(&value).unwrap();
    let back: serde_json::Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(back["name"], OSC);
}

#[test]
fn the_verify_hand_off_starts_the_appimage_not_the_mount_inside_it() {
    let appimage = std::env::temp_dir().join(format!("anix-w8-{}.AppImage", std::process::id()));
    std::fs::write(&appimage, b"x").unwrap();
    std::env::set_var("APPIMAGE", &appimage);
    assert_eq!(hand_off_target().unwrap(), appimage);
    std::env::remove_var("APPIMAGE");
    assert_eq!(hand_off_target().unwrap(), std::env::current_exe().unwrap());
    let _ = std::fs::remove_file(appimage);
}

fn parsed(args: &[&str]) -> Command {
    let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    parse(&owned).unwrap().command
}

#[test]
fn help_as_a_word_shows_the_help_instead_of_searching_for_a_title() {
    match parsed(&["help"]) {
        Command::Help(text) => assert!(text.contains("usage:") || text.contains("play")),
        other => panic!("{:?}", other),
    }
    match parsed(&["help", "d"]) {
        Command::Help(text) => assert!(text.contains("anix --cli d")),
        other => panic!("{:?}", other),
    }
    assert_eq!(parsed(&["help"]), parsed(&["--help"]));
}

#[tokio::test]
async fn a_read_only_open_leaves_no_wal_or_shm_it_made_but_keeps_ones_that_were_there() {
    let dir = std::env::temp_dir().join(format!("anix-w8-wal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("anix.db");
    std::fs::write(&db, b"").unwrap();
    let side = |s: &str| dir.join(format!("anix.db{}", s));

    // Made by the open: both go.
    let before = side_files(&db);
    assert_eq!(before, (false, false));
    std::fs::write(side("-wal"), b"").unwrap();
    std::fs::write(side("-shm"), b"shm").unwrap();
    close_read_only(sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap(), &db, before).await;
    assert!(!side("-wal").exists() && !side("-shm").exists());

    // Made by the open but holding data: kept.
    std::fs::write(side("-wal"), b"data").unwrap();
    close_read_only(sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap(), &db, (false, false)).await;
    assert!(side("-wal").exists());

    // There before (the app may be running): never touched, even when empty.
    std::fs::write(side("-wal"), b"").unwrap();
    std::fs::write(side("-shm"), b"").unwrap();
    let before = side_files(&db);
    assert_eq!(before, (true, true));
    close_read_only(sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap(), &db, before).await;
    assert!(side("-wal").exists() && side("-shm").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}
