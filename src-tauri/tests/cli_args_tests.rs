//! `anix --cli`: every command form parses to the right command, and bad input is a usage error
//! (exit code 2) that carries a usage line.

use anix_lib::cli::args::{parse, Command, Db, Dev, DownloadsCmd, Mark, Parsed, PlayerChoice, Target, Watch, WatchOpts};
use anix_lib::cli::episodes::{self, Episodes};
use anix_lib::cli::out::{EXIT_FAILED, EXIT_NEEDS_VERIFY, EXIT_NOT_FOUND, EXIT_NO_EXTENSION, EXIT_NO_PLAYER, EXIT_OK, EXIT_USAGE};
use std::path::PathBuf;
use std::process::Command as Process;

fn ok(args: &[&str]) -> Parsed {
    let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    parse(&owned).unwrap_or_else(|e| panic!("{:?} should parse: {}", args, e.message))
}

fn bad(args: &[&str]) -> anix_lib::cli::args::UsageError {
    let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    parse(&owned).expect_err(&format!("{:?} should be refused", args))
}

#[test]
fn exit_codes_are_the_documented_ones() {
    assert_eq!(
        [EXIT_OK, EXIT_FAILED, EXIT_USAGE, EXIT_NOT_FOUND, EXIT_NEEDS_VERIFY, EXIT_NO_EXTENSION, EXIT_NO_PLAYER],
        [0, 1, 2, 3, 4, 5, 6]
    );
}

#[test]
fn global_flags_parse_before_and_after_the_command() {
    let parsed = ok(&["--json", "-v", "--profile", "/tmp/p", "dev", "paths"]);
    assert!(parsed.json && parsed.verbose);
    assert_eq!(parsed.profile, Some(PathBuf::from("/tmp/p")));
    assert_eq!(parsed.command, Command::Dev(Dev::Paths));

    let parsed = ok(&["dev", "paths", "--json", "--verbose", "--profile=/tmp/q"]);
    assert!(parsed.json && parsed.verbose);
    assert_eq!(parsed.profile, Some(PathBuf::from("/tmp/q")));
}

#[test]
fn version_and_help_parse_at_every_level() {
    assert_eq!(ok(&["--version"]).command, Command::Version);
    assert_eq!(ok(&["-V"]).command, Command::Version);
    for path in [
        &["--help"][..],
        &["-h"],
        &["dev", "--help"],
        &["dev", "profile", "--help"],
        &["dev", "profile", "new", "--help"],
        &["dev", "db", "--help"],
        &["dev", "db", "dump", "--help"],
        &["dev", "log", "--help"],
        &["dev", "doctor", "-h"],
        &["dev", "selftest", "--help"],
    ] {
        match ok(path).command {
            Command::Help(text) => assert!(text.contains("usage:"), "{:?} help has a usage line", path),
            other => panic!("{:?} gave {:?}", path, other),
        }
    }
    // `--help` alone is the overview; no arguments at all is the interactive menu.
    assert!(matches!(ok(&["--help"]).command, Command::Help(_)));
    assert_eq!(
        ok(&[]).command,
        Command::Watch(Watch::Interactive { query: None, opts: WatchOpts::default() })
    );
    for path in [&["play", "--help"][..], &["continue", "-h"], &["history", "--help"], &["watching", "--help"], &["frieren", "--help"]] {
        match ok(path).command {
            Command::Help(text) => assert!(text.contains("usage:"), "{:?} help has a usage line", path),
            other => panic!("{:?} gave {:?}", path, other),
        }
    }
}

#[test]
fn dev_commands_parse() {
    assert_eq!(ok(&["dev", "profile", "new", "/tmp/x"]).command, Command::Dev(Dev::ProfileNew(PathBuf::from("/tmp/x"))));
    assert_eq!(ok(&["dev", "profile", "rm", "/tmp/x"]).command, Command::Dev(Dev::ProfileRm(PathBuf::from("/tmp/x"))));
    assert_eq!(ok(&["dev", "doctor"]).command, Command::Dev(Dev::Doctor { net: false }));
    assert_eq!(ok(&["dev", "doctor", "--net"]).command, Command::Dev(Dev::Doctor { net: true }));
    assert_eq!(ok(&["dev", "paths"]).command, Command::Dev(Dev::Paths));
    assert_eq!(ok(&["dev", "settings"]).command, Command::Dev(Dev::Settings));
    assert_eq!(ok(&["dev", "selftest"]).command, Command::Dev(Dev::Selftest { net: false }));
    assert_eq!(ok(&["dev", "db", "info"]).command, Command::Dev(Dev::Db(Db::Info)));
    assert_eq!(ok(&["dev", "db", "check"]).command, Command::Dev(Dev::Db(Db::Check)));
    assert_eq!(
        ok(&["dev", "db", "dump", "watch_history"]).command,
        Command::Dev(Dev::Db(Db::Dump { table: "watch_history".into(), limit: 50 }))
    );
    assert_eq!(
        ok(&["dev", "db", "dump", "watch_history", "--limit", "5"]).command,
        Command::Dev(Dev::Db(Db::Dump { table: "watch_history".into(), limit: 5 }))
    );
    assert_eq!(
        ok(&["dev", "log"]).command,
        Command::Dev(Dev::Log { follow: false, level: None, lines: 50 })
    );
    assert_eq!(
        ok(&["dev", "log", "-f", "--level", "warn", "--lines", "10"]).command,
        Command::Dev(Dev::Log { follow: true, level: Some("warn".into()), lines: 10 })
    );
}

fn watch(parsed: Parsed) -> Watch {
    match parsed.command {
        Command::Watch(w) => w,
        other => panic!("not a watching command: {:?}", other),
    }
}

fn opts(parsed: Parsed) -> WatchOpts {
    match watch(parsed) {
        Watch::Play { opts, .. } | Watch::Continue { opts } | Watch::Interactive { opts, .. } => opts,
        other => panic!("no options on {:?}", other),
    }
}

#[test]
fn play_by_title_takes_an_episode_list() {
    assert_eq!(
        watch(ok(&["play", "frieren", "-e", "12"])),
        Watch::Play { target: Target::Query("frieren".into()), episodes: Some(Episodes::List(vec![12])), opts: WatchOpts::default() }
    );
    assert_eq!(
        watch(ok(&["play", "frieren", "--episodes", "1-3,7"])),
        Watch::Play { target: Target::Query("frieren".into()), episodes: Some(Episodes::List(vec![1, 2, 3, 7])), opts: WatchOpts::default() }
    );
    // No list: the command asks for one.
    assert_eq!(
        watch(ok(&["play", "frieren"])),
        Watch::Play { target: Target::Query("frieren".into()), episodes: None, opts: WatchOpts::default() }
    );
}

#[test]
fn play_takes_every_option() {
    let all = opts(ok(&[
        "play", "frieren", "-e", "all", "--dub", "--player", "vlc", "--ext", "sample-ext", "--first", "--yes", "--no-fzf",
    ]));
    assert_eq!(
        all,
        WatchOpts { dub: true, player: Some(PlayerChoice::Vlc), ext: Some("sample-ext".into()), first: true, mark: Mark::Yes, no_fzf: true }
    );
    assert_eq!(opts(ok(&["play", "x", "--player", "print", "--no"])).mark, Mark::No);
    assert_eq!(opts(ok(&["play", "x", "--player", "mpv"])).player, Some(PlayerChoice::Mpv));
    assert_eq!(opts(ok(&["play", "x", "--player=print"])).player, Some(PlayerChoice::Print));
}

#[test]
fn play_by_id_allows_a_negative_stand_in_id() {
    assert_eq!(
        watch(ok(&["play", "--id", "154587", "-e", "12"])),
        Watch::Play { target: Target::Id(154587), episodes: Some(Episodes::List(vec![12])), opts: WatchOpts::default() }
    );
    assert!(matches!(watch(ok(&["play", "--id", "-100000042", "-e", "1"])), Watch::Play { target: Target::Id(-100000042), .. }));
}

#[test]
fn the_other_watching_commands_parse() {
    assert_eq!(watch(ok(&["history"])), Watch::History { limit: 20 });
    assert_eq!(watch(ok(&["history", "--limit", "5"])), Watch::History { limit: 5 });
    assert_eq!(watch(ok(&["watching"])), Watch::Watching);
    assert_eq!(watch(ok(&["continue"])), Watch::Continue { opts: WatchOpts::default() });
    assert_eq!(opts(ok(&["continue", "--player", "print", "--yes"])).mark, Mark::Yes);
    assert!(ok(&["history", "--json"]).json);
}

#[test]
fn a_bare_title_opens_the_menu_on_that_search() {
    assert_eq!(
        watch(ok(&["frieren"])),
        Watch::Interactive { query: Some("frieren".into()), opts: WatchOpts::default() }
    );
    assert_eq!(
        watch(ok(&["sousou", "no", "frieren", "--dub"])),
        Watch::Interactive { query: Some("sousou no frieren".into()), opts: WatchOpts { dub: true, ..WatchOpts::default() } }
    );
    assert!(opts(ok(&["--no-fzf"])).no_fzf);
}

#[test]
fn episode_lists_parse() {
    let list = |spec: &str| episodes::parse(spec).unwrap_or_else(|e| panic!("{} should parse: {}", spec, e));
    assert_eq!(list("1"), Episodes::List(vec![1]));
    assert_eq!(list("1,2,3"), Episodes::List(vec![1, 2, 3]));
    assert_eq!(list("1-5"), Episodes::List(vec![1, 2, 3, 4, 5]));
    assert_eq!(list("1-3,7"), Episodes::List(vec![1, 2, 3, 7]));
    assert_eq!(list(" 2 , 4-5 "), Episodes::List(vec![2, 4, 5]));
    assert_eq!(list("3,1-4"), Episodes::List(vec![3, 1, 2, 4]), "order of first appearance, each once");
    assert_eq!(list("all"), Episodes::All);
    assert_eq!(list("ALL"), Episodes::All);
    assert_eq!(Episodes::All.resolve(Some(3)), vec![1, 2, 3]);
    assert!(Episodes::All.resolve(None).is_empty());
    assert_eq!(Episodes::List(vec![4, 9]).resolve(Some(2)), vec![4, 9]);
}

#[test]
fn bad_episode_lists_are_refused() {
    for spec in ["", " ", "0", "a", "1-", "-3", "5-1", "1,,2", "1-2-3", "1.5", "10001", "1-99999999", "all,1", "+3", "1,+3", "+3-5"] {
        assert!(episodes::parse(spec).is_err(), "{:?} should be refused", spec);
    }
}

#[test]
fn bad_input_is_a_usage_error_with_a_usage_line() {
    for args in [
        &["dev"][..],
        &["dev", "nope"],
        &["dev", "profile"],
        &["dev", "profile", "new"],
        &["dev", "profile", "new", "a", "b"],
        &["dev", "db"],
        &["dev", "db", "dump"],
        &["dev", "db", "dump", "t", "--limit", "x"],
        &["dev", "db", "dump", "t", "--limit"],
        &["dev", "log", "--lines", "-3"],
        &["dev", "log", "--level", "loud"],
        &["dev", "paths", "extra"],
        &["dev", "doctor", "--bogus"],
        &["--profile"],
        &["--wat"],
        &["play"],
        &["play", "x", "--id", "5", "-e", "1"],
        &["play", "x", "-e", "5-1"],
        &["play", "x", "-e", "nope"],
        &["play", "x", "-e"],
        &["play", "x", "--id", "abc"],
        &["play", "x", "--player", "winamp"],
        &["play", "x", "--yes", "--no"],
        &["play", "x", "--bogus"],
        &["continue", "extra"],
        &["history", "--limit", "x"],
        &["history", "extra"],
        &["watching", "--limit", "3"],
    ] {
        let err = bad(args);
        assert!(!err.message.is_empty(), "{:?}", args);
        assert!(err.usage.contains("usage:"), "{:?} carries a usage line", args);
    }
}

/// A new empty folder under the temp dir, unique to this call (process id and a counter), so
/// tests running side by side never share or delete each other's folder.
fn unique_dir(what: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("anix-cli-args-{}-{}-{}", what, std::process::id(), n));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// Runs the binary with a clean environment and a throwaway home, so it can never open the
/// user's real data even if an argument form starts doing more than parsing.
fn anix(args: &[&str]) -> std::process::Output {
    let home = unique_dir("home");
    let output = Process::new(env!("CARGO_BIN_EXE_anix"))
        .args(args)
        .env_clear()
        .env("HOME", &home)
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .output()
        .expect("anix runs");
    let _ = std::fs::remove_dir_all(&home);
    output
}

#[test]
fn the_binary_exits_2_with_a_usage_line_on_bad_input() {
    let out = anix(&["--cli", "dev", "nope"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage:"));
}

#[test]
fn the_binary_answers_help_and_version_with_exit_0() {
    let out = anix(&["--cli", "--version"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains(env!("CARGO_PKG_VERSION")));
    let out = anix(&["--cli", "dev", "db", "--help"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("usage:"));
}

#[test]
fn history_and_continue_on_an_empty_scratch_profile() {
    let dir = unique_dir("profile");
    let profile = dir.to_str().unwrap();
    let out = anix(&["--cli", "--profile", profile, "history", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "[]");
    let out = anix(&["--cli", "--profile", profile, "continue"]);
    assert_eq!(out.status.code(), Some(5), "continue checks for an extension before anything else");
    let out = anix(&["--cli", "--profile", profile, "play", "x", "-e", "1"]);
    assert_eq!(out.status.code(), Some(5), "no extension is enabled in a fresh profile");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_binary_exits_2_on_a_bad_episode_list_without_touching_the_network() {
    let out = anix(&["--cli", "play", "frieren", "-e", "5-1"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("runs backwards") && stderr.contains("usage:"), "{}", stderr);
}

// ---------------------------------------------------------------------------------------
// ne, d, downloads, mark
// ---------------------------------------------------------------------------------------

fn watch_of(args: &[&str]) -> Watch {
    match ok(args).command {
        Command::Watch(w) => w,
        other => panic!("{:?} is not a watch command: {:?}", args, other),
    }
}

#[test]
fn ne_and_its_alias_new_take_the_watch_options_and_no_words() {
    for word in ["ne", "new"] {
        match watch_of(&[word, "--dub", "--player", "print", "--ext", "alpha"]) {
            Watch::New { opts } => assert!(opts.dub && opts.player == Some(PlayerChoice::Print) && opts.ext.as_deref() == Some("alpha")),
            other => panic!("{:?}", other),
        }
    }
    assert!(ok(&["ne", "--json"]).json);
    assert!(bad(&["ne", "extra"]).message.contains("expected 0"));
    assert!(bad(&["ne", "--bogus"]).message.contains("unknown option"));
}

#[test]
fn d_and_download_parse_title_or_id_with_an_episode_list() {
    for word in ["d", "download"] {
        match watch_of(&[word, "frieren", "-e", "1-3,7", "--dub", "--ext", "alpha", "--first"]) {
            Watch::Download { target, episodes, opts } => {
                assert_eq!(target, Target::Query("frieren".into()));
                assert_eq!(episodes, Episodes::List(vec![1, 2, 3, 7]));
                assert!(opts.dub && opts.first && opts.ext.as_deref() == Some("alpha"));
            }
            other => panic!("{:?}", other),
        }
    }
    match watch_of(&["d", "--id", "154587", "-e", "all"]) {
        Watch::Download { target, episodes, .. } => assert_eq!((target, episodes), (Target::Id(154587), Episodes::All)),
        other => panic!("{:?}", other),
    }
    match watch_of(&["d", "-e", "2", "Sousou", "no", "Frieren"]) {
        Watch::Download { target, .. } => assert_eq!(target, Target::Query("Sousou no Frieren".into())),
        other => panic!("{:?}", other),
    }
}

#[test]
fn d_refuses_a_missing_list_a_bad_list_and_a_missing_or_doubled_title() {
    assert!(bad(&["d", "frieren"]).message.contains("episode list"));
    assert!(bad(&["d", "frieren", "-e", "5-1"]).message.contains("backwards"));
    assert!(bad(&["d", "frieren", "-e", "0"]).message.contains("not an episode number"));
    assert!(bad(&["d", "-e", "1"]).message.contains("title or --id"));
    assert!(bad(&["d", "x", "--id", "5", "-e", "1"]).message.contains("not both"));
    assert!(bad(&["d", "--id", "abc", "-e", "1"]).message.contains("whole number"));
    assert!(bad(&["d", "x", "-e", "1", "--bogus"]).message.contains("unknown option"));
    assert!(bad(&["d", "x", "-e"]).message.contains("needs a value"));
}

#[test]
fn downloads_lists_retries_and_cancels_by_number() {
    assert_eq!(watch_of(&["downloads"]), Watch::Downloads(DownloadsCmd::List));
    assert_eq!(watch_of(&["downloads", "retry", "3"]), Watch::Downloads(DownloadsCmd::Retry(3)));
    assert_eq!(watch_of(&["downloads", "cancel", "12"]), Watch::Downloads(DownloadsCmd::Cancel(12)));
    assert!(ok(&["downloads", "--json"]).json);
    assert!(bad(&["downloads", "retry"]).message.contains("retry <n>"));
    assert!(bad(&["downloads", "retry", "0"]).message.contains("not a download number"));
    assert!(bad(&["downloads", "cancel", "x"]).message.contains("not a download number"));
    assert!(bad(&["downloads", "wipe", "1"]).message.contains("retry <n>"));
    assert!(bad(&["downloads", "retry", "1", "2"]).message.contains("at most 2"));
}

#[test]
fn mark_takes_a_title_or_id_a_list_and_a_state_word() {
    match watch_of(&["mark", "frieren", "-e", "1-4", "watched"]) {
        Watch::MarkEpisodes { target, episodes, watched, .. } => {
            assert_eq!((target, episodes, watched), (Target::Query("frieren".into()), Episodes::List(vec![1, 2, 3, 4]), true));
        }
        other => panic!("{:?}", other),
    }
    match watch_of(&["mark", "--id", "7", "unwatched", "-e", "3"]) {
        Watch::MarkEpisodes { target, episodes, watched, .. } => {
            assert_eq!((target, episodes, watched), (Target::Id(7), Episodes::List(vec![3]), false));
        }
        other => panic!("{:?}", other),
    }
    assert!(bad(&["mark", "frieren", "-e", "1"]).message.contains("watched or unwatched"));
    assert!(bad(&["mark", "frieren", "watched"]).message.contains("episode list"));
    assert!(bad(&["mark", "-e", "1", "watched"]).message.contains("title or --id"));
    assert!(bad(&["mark", "frieren", "-e", "9-2", "watched"]).message.contains("backwards"));
}

#[test]
fn the_new_commands_have_help_and_are_in_the_overview() {
    for args in [["ne", "--help"], ["new", "--help"], ["d", "--help"], ["download", "--help"], ["downloads", "--help"], ["mark", "--help"]] {
        match ok(&args).command {
            Command::Help(text) => assert!(text.starts_with("usage: anix --cli"), "{}", text),
            other => panic!("{:?}", other),
        }
    }
    match ok(&["--help"]).command {
        Command::Help(text) => {
            for word in ["ne ", "d <title>", "downloads", "mark <title>"] {
                assert!(text.contains(word), "{} missing from the overview", word);
            }
        }
        other => panic!("{:?}", other),
    }
}

#[test]
fn the_binary_exits_2_on_bad_lists_for_the_new_commands() {
    for args in [
        vec!["--cli", "d", "frieren", "-e", "5-1"],
        vec!["--cli", "mark", "frieren", "-e", "x", "watched"],
        vec!["--cli", "downloads", "retry", "0"],
    ] {
        let out = anix(&args);
        assert_eq!(out.status.code(), Some(2), "{:?}", args);
        assert!(String::from_utf8_lossy(&out.stderr).contains("usage:"));
    }
}

// ---- ext, schedule, bell, completions -------------------------------------------------------------

use anix_lib::cli::args::{top_commands, Bell, Ext, Range, Shell};

#[test]
fn ext_subcommands_parse_to_their_commands() {
    assert_eq!(ok(&["ext", "list"]).command, Command::Ext(Ext::List));
    assert!(ok(&["ext", "list", "--json"]).json);
    assert_eq!(ok(&["ext", "on", "other-ext"]).command, Command::Ext(Ext::On("other-ext".into())));
    assert_eq!(ok(&["ext", "off", "other-ext"]).command, Command::Ext(Ext::Off("other-ext".into())));
    assert_eq!(ok(&["ext", "refresh"]).command, Command::Ext(Ext::Refresh));
    assert_eq!(ok(&["ext", "add", "https://example.org/index.json"]).command, Command::Ext(Ext::Add("https://example.org/index.json".into())));
    assert_eq!(ok(&["ext", "remove", "x"]).command, Command::Ext(Ext::Remove("x".into())));
    assert_eq!(ok(&["ext", "test"]).command, Command::Ext(Ext::Test(None)));
    assert_eq!(ok(&["ext", "test", "x", "--json"]).command, Command::Ext(Ext::Test(Some("x".into()))));
    assert_eq!(ok(&["ext", "verify", "x"]).command, Command::Ext(Ext::Verify("x".into())));
}

#[test]
fn ext_input_that_does_not_fit_is_a_usage_error_with_the_ext_usage_line() {
    for args in [
        &["ext"][..],
        &["ext", "frob"],
        &["ext", "list", "extra"],
        &["ext", "on"],
        &["ext", "on", "a", "b"],
        &["ext", "add"],
        &["ext", "test", "a", "b"],
        &["ext", "verify"],
        &["ext", "test", "--nope"],
    ] {
        let e = bad(args);
        assert!(e.usage.contains("anix --cli ext"), "{:?} -> {}", args, e.usage);
    }
}

#[test]
fn schedule_defaults_to_the_week_and_takes_one_range() {
    assert_eq!(ok(&["schedule"]).command, Command::Schedule(Range::Week));
    assert_eq!(ok(&["schedule", "--week"]).command, Command::Schedule(Range::Week));
    assert_eq!(ok(&["schedule", "--today", "--json"]).command, Command::Schedule(Range::Today));
    bad(&["schedule", "--today", "--week"]);
    bad(&["schedule", "tomorrow"]);
}

#[test]
fn bell_takes_a_title_or_an_id_and_on_or_off() {
    assert_eq!(
        ok(&["bell", "Frieren", "on"]).command,
        Command::Bell(Bell { target: Target::Query("Frieren".into()), on: true, first: false })
    );
    assert_eq!(
        ok(&["bell", "Sousou", "no", "Frieren", "off", "--first"]).command,
        Command::Bell(Bell { target: Target::Query("Sousou no Frieren".into()), on: false, first: true })
    );
    assert_eq!(ok(&["bell", "--id", "154587", "on"]).command, Command::Bell(Bell { target: Target::Id(154587), on: true, first: false }));
    bad(&["bell"]);
    bad(&["bell", "Frieren"]);
    bad(&["bell", "Frieren", "maybe"]);
    bad(&["bell", "--id", "x", "on"]);
    bad(&["bell", "Frieren", "--id", "5", "on"]);
}

#[test]
fn completions_names_one_of_three_shells() {
    assert_eq!(ok(&["completions", "fish"]).command, Command::Completions(Shell::Fish));
    assert_eq!(ok(&["completions", "bash"]).command, Command::Completions(Shell::Bash));
    assert_eq!(ok(&["completions", "zsh"]).command, Command::Completions(Shell::Zsh));
    bad(&["completions"]);
    bad(&["completions", "powershell"]);
    bad(&["completions", "fish", "bash"]);
}

#[test]
fn every_new_command_has_help_at_every_level() {
    for path in [
        &["ext", "--help"][..],
        &["ext", "list", "--help"],
        &["ext", "on", "-h"],
        &["ext", "off", "--help"],
        &["ext", "refresh", "--help"],
        &["ext", "add", "--help"],
        &["ext", "remove", "--help"],
        &["ext", "test", "--help"],
        &["ext", "verify", "--help"],
        &["schedule", "--help"],
        &["bell", "--help"],
        &["completions", "--help"],
    ] {
        match ok(path).command {
            Command::Help(text) => assert!(text.starts_with("usage: anix --cli"), "{:?}", path),
            other => panic!("{:?} gave {:?}", path, other),
        }
    }
    let overview = match ok(&["--help"]).command {
        Command::Help(text) => text,
        other => panic!("{:?}", other),
    };
    for word in ["ext", "schedule", "bell", "completions"] {
        assert!(top_commands().iter().any(|c| c == word), "{} is listed in the overview", word);
        assert!(overview.contains(word));
    }
}
