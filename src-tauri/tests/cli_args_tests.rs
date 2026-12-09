//! `anix --cli`: every command form parses to the right command, and bad input is a usage error
//! (exit code 2) that carries a usage line.

use anix_lib::cli::args::{parse, Command, Db, Dev, Parsed};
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
    // No arguments at all shows the top-level help.
    assert!(matches!(ok(&[]).command, Command::Help(_)));
}

#[test]
fn dev_commands_parse() {
    assert_eq!(ok(&["dev", "profile", "new", "/tmp/x"]).command, Command::Dev(Dev::ProfileNew(PathBuf::from("/tmp/x"))));
    assert_eq!(ok(&["dev", "profile", "rm", "/tmp/x"]).command, Command::Dev(Dev::ProfileRm(PathBuf::from("/tmp/x"))));
    assert_eq!(ok(&["dev", "doctor"]).command, Command::Dev(Dev::Doctor { net: false }));
    assert_eq!(ok(&["dev", "doctor", "--net"]).command, Command::Dev(Dev::Doctor { net: true }));
    assert_eq!(ok(&["dev", "paths"]).command, Command::Dev(Dev::Paths));
    assert_eq!(ok(&["dev", "settings"]).command, Command::Dev(Dev::Settings));
    assert_eq!(ok(&["dev", "selftest"]).command, Command::Dev(Dev::Selftest));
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

#[test]
fn watch_commands_are_recognised_but_not_available_yet() {
    for args in [
        &["play", "frieren", "-e", "12"][..],
        &["continue"],
        &["history", "--limit", "20"],
        &["watching"],
        &["frieren"],
    ] {
        assert!(matches!(ok(args).command, Command::NotYet(_)), "{:?}", args);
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
    ] {
        let err = bad(args);
        assert!(!err.message.is_empty(), "{:?}", args);
        assert!(err.usage.contains("usage:"), "{:?} carries a usage line", args);
    }
}

fn anix(args: &[&str]) -> std::process::Output {
    Process::new(env!("CARGO_BIN_EXE_anix")).args(args).output().expect("anix runs")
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
fn watch_commands_exit_2_until_they_exist() {
    let out = anix(&["--cli", "continue"]);
    assert_eq!(out.status.code(), Some(2));
}
