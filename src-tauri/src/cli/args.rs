//! The command line, parsed by hand (no argument-parser dependency). `--help` works on every
//! level; global flags (`--json`, `-v`, `--profile`) may stand anywhere.

use std::path::PathBuf;

const TOP: &str = "usage: anix --cli [--json] [-v] [--profile <dir>] <command> [args]
commands:
  dev <tool>      testing and debugging tools (anix --cli dev --help)
  play, continue, history, watching, or a title to search
                  watching from the terminal: not available yet in this build
options:
  --json          machine-readable output
  -v, --verbose   log to stderr
  --profile <dir> keep every folder inside <dir> (also ANIX_PROFILE)
  -V, --version   print the version
  -h, --help      help for any command
exit codes: 0 ok, 1 failed, 2 usage, 3 nothing found, 4 site needs Verify, 5 no extension enabled, 6 player not installed";

/// (path, usage line, description) of every command level that has help.
const HELP: &[(&str, &str, &str)] = &[
    ("dev", "usage: anix --cli dev <profile|doctor|paths|log|settings|db|selftest> [args]", "\
  profile new|rm <dir>   make or delete a scratch profile
  doctor [--net]         versions, build kind, paths, tools, extensions, other anix processes
  paths                  data, config, cache, log and plugin folders
  log [-f] [--level L] [--lines N]
                         the log file
  settings               settings.json without logins
  db info|check|dump     read-only database inspection
  selftest               offline self-check in a fresh temporary profile
These commands only read, or write inside a scratch profile. Output is English only."),
    ("dev profile", "usage: anix --cli dev profile <new|rm> <dir>", "  new <dir>   make <dir> a scratch profile (writes a .anix-scratch marker)\n  rm <dir>    delete <dir>; refused unless it carries the marker"),
    ("dev profile new", "usage: anix --cli dev profile new <dir>", "Makes <dir> and a .anix-scratch marker inside it."),
    ("dev profile rm", "usage: anix --cli dev profile rm <dir>", "Deletes <dir> only when it carries the .anix-scratch marker."),
    ("dev doctor", "usage: anix --cli dev doctor [--net] [--json]", "Prints versions, build kind, folders, tools and extensions. Never prints logins.\n  --net   also check that the catalogue sources answer"),
    ("dev paths", "usage: anix --cli dev paths [--json]", "Prints the data, config, cache, log and plugin folders."),
    ("dev log", "usage: anix --cli dev log [-f] [--level error|warn|info|debug|trace] [--lines N]", "Shows the last N lines (default 50) of the log file.\n  -f   keep following the file"),
    ("dev settings", "usage: anix --cli dev settings [--json]", "Prints settings.json with the account logins removed."),
    ("dev db", "usage: anix --cli dev db <info|check|dump> [args]", "  info                     path, size, tables and row counts\n  check                    integrity check\n  dump <table> [--limit N] rows as JSON (default 50)\nThe database is opened read-only."),
    ("dev db info", "usage: anix --cli dev db info [--json]", "Path, size, tables and row counts, read-only."),
    ("dev db check", "usage: anix --cli dev db check [--json]", "Runs SQLite's integrity check, read-only."),
    ("dev db dump", "usage: anix --cli dev db dump <table> [--limit N] [--json]", "Rows of one table as JSON, read-only (default limit 50)."),
    ("dev selftest", "usage: anix --cli dev selftest [--json]", "Offline checks in a fresh temporary profile: database, settings, stream proxy, leftovers.\nOne line per check; exit 0 when all pass, else 1."),
];

const NOT_YET: &[&str] = &["play", "continue", "history", "watching"];
const LEVELS: &[&str] = &["error", "warn", "info", "debug", "trace"];

#[derive(Debug, Clone, PartialEq)]
pub enum Db {
    Info,
    Check,
    Dump { table: String, limit: usize },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Dev {
    ProfileNew(PathBuf),
    ProfileRm(PathBuf),
    Doctor { net: bool },
    Paths,
    Log { follow: bool, level: Option<String>, lines: usize },
    Settings,
    Db(Db),
    Selftest,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Help text to print (exit 0).
    Help(String),
    Version,
    Dev(Dev),
    /// A watching command (or a title): recognised, built in a later release.
    NotYet(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub json: bool,
    pub verbose: bool,
    pub profile: Option<PathBuf>,
    pub command: Command,
}

/// A usage error: what is wrong, and the usage line of the command it concerns.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageError {
    pub message: String,
    pub usage: String,
}

fn usage_line(path: &str) -> String {
    HELP.iter().find(|(p, _, _)| *p == path).map(|(_, u, _)| u.to_string()).unwrap_or_else(|| TOP.lines().next().unwrap_or_default().to_string())
}

fn help_text(path: &str) -> String {
    match HELP.iter().find(|(p, _, _)| *p == path) {
        Some((_, usage, body)) => format!("{}\n{}", usage, body),
        None => TOP.to_string(),
    }
}

fn err(path: &str, message: impl Into<String>) -> UsageError {
    UsageError { message: message.into(), usage: usage_line(path) }
}

/// The arguments of one command, after the global flags are taken out.
struct Rest {
    items: Vec<String>,
}

impl Rest {
    fn flag(&mut self, names: &[&str]) -> bool {
        let before = self.items.len();
        self.items.retain(|a| !names.contains(&a.as_str()));
        self.items.len() != before
    }

    fn value(&mut self, path: &str, name: &str) -> Result<Option<String>, UsageError> {
        let Some(index) = self.items.iter().position(|a| a == name) else { return Ok(None) };
        if index + 1 >= self.items.len() {
            return Err(err(path, format!("{} needs a value", name)));
        }
        let value = self.items.remove(index + 1);
        self.items.remove(index);
        Ok(Some(value))
    }

    fn number(&mut self, path: &str, name: &str, default: usize) -> Result<usize, UsageError> {
        match self.value(path, name)? {
            None => Ok(default),
            Some(v) => v.parse().map_err(|_| err(path, format!("{} needs a whole number, not '{}'", name, v))),
        }
    }

    /// Everything left must be exactly `count` positional words.
    fn positionals(self, path: &str, count: usize) -> Result<Vec<String>, UsageError> {
        if let Some(opt) = self.items.iter().find(|a| a.starts_with('-') && a.len() > 1) {
            return Err(err(path, format!("unknown option {}", opt)));
        }
        if self.items.len() != count {
            return Err(err(path, format!("expected {} argument(s), got {}", count, self.items.len())));
        }
        Ok(self.items)
    }
}

/// Parses the arguments after `--cli`.
pub fn parse(args: &[String]) -> Result<Parsed, UsageError> {
    let (mut json, mut verbose, mut profile, mut help, mut version) = (false, false, None, false, false);
    let mut rest = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--json" => json = true,
            "-v" | "--verbose" => verbose = true,
            "-h" | "--help" => help = true,
            "-V" | "--version" => version = true,
            "--profile" => match iter.next() {
                Some(dir) => profile = Some(PathBuf::from(dir)),
                None => return Err(err("", "--profile needs a folder")),
            },
            other => match other.strip_prefix("--profile=") {
                Some(dir) => profile = Some(PathBuf::from(dir)),
                None => rest.push(arg.clone()),
            },
        }
    }
    let command = if version && !help {
        Command::Version
    } else {
        command(rest, help)?
    };
    Ok(Parsed { json, verbose, profile, command })
}

fn command(rest: Vec<String>, help: bool) -> Result<Command, UsageError> {
    let Some(first) = rest.first().cloned() else {
        return Ok(Command::Help(help_text("")));
    };
    if NOT_YET.contains(&first.as_str()) || (!first.starts_with('-') && first != "dev") {
        return Ok(if help {
            Command::Help(format!("{}\n(watching from the terminal is not available yet in this build)", TOP))
        } else {
            Command::NotYet(first)
        });
    }
    if first != "dev" {
        return Err(err("", format!("unknown option {}", first)));
    }
    dev(rest[1..].to_vec(), help)
}

fn dev(rest: Vec<String>, help: bool) -> Result<Command, UsageError> {
    let mut words: Vec<&str> = Vec::new();
    for word in rest.iter().map(String::as_str) {
        if word.starts_with('-') {
            break;
        }
        words.push(word);
    }
    // The longest prefix of words that names a command level.
    let path = ["dev db dump", "dev db info", "dev db check", "dev profile new", "dev profile rm"]
        .iter()
        .chain(["dev profile", "dev db", "dev doctor", "dev paths", "dev log", "dev settings", "dev selftest"].iter())
        .find(|p| {
            let all: Vec<&str> = p.split(' ').collect();
            let parts = &all[1..]; // split always yields at least one piece
            words.len() >= parts.len() && words[..parts.len()] == *parts
        })
        .copied();
    let Some(path) = path else {
        return match words.first() {
            None if help => Ok(Command::Help(help_text("dev"))),
            None => Err(err("dev", "a dev command is needed")),
            Some(_) if help => Ok(Command::Help(help_text("dev"))),
            Some(w) => Err(err("dev", format!("unknown dev command '{}'", w))),
        };
    };
    if help {
        return Ok(Command::Help(help_text(path)));
    }
    let depth = path.split(' ').count() - 1;
    let mut rest = Rest { items: rest[depth..].to_vec() };
    let dev = match path {
        "dev profile" => return Err(err(path, "new or rm is needed")),
        "dev db" => return Err(err(path, "info, check or dump is needed")),
        "dev profile new" => Dev::ProfileNew(PathBuf::from(rest.positionals(path, 1)?.remove(0))),
        "dev profile rm" => Dev::ProfileRm(PathBuf::from(rest.positionals(path, 1)?.remove(0))),
        "dev doctor" => {
            let net = rest.flag(&["--net"]);
            rest.positionals(path, 0)?;
            Dev::Doctor { net }
        }
        "dev paths" => {
            rest.positionals(path, 0)?;
            Dev::Paths
        }
        "dev settings" => {
            rest.positionals(path, 0)?;
            Dev::Settings
        }
        "dev selftest" => {
            rest.positionals(path, 0)?;
            Dev::Selftest
        }
        "dev log" => {
            let follow = rest.flag(&["-f", "--follow"]);
            let level = rest.value(path, "--level")?;
            if let Some(level) = level.as_deref().filter(|l| !LEVELS.contains(l)) {
                return Err(err(path, format!("--level is one of {}, not '{}'", LEVELS.join(", "), level)));
            }
            let lines = rest.number(path, "--lines", 50)?;
            rest.positionals(path, 0)?;
            Dev::Log { follow, level, lines }
        }
        "dev db info" => {
            rest.positionals(path, 0)?;
            Dev::Db(Db::Info)
        }
        "dev db check" => {
            rest.positionals(path, 0)?;
            Dev::Db(Db::Check)
        }
        _ => {
            let limit = rest.number(path, "--limit", 50)?;
            Dev::Db(Db::Dump { table: rest.positionals(path, 1)?.remove(0), limit })
        }
    };
    Ok(Command::Dev(dev))
}
