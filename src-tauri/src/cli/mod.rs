//! `anix --cli`: a command line that runs before Tauri starts (no window, no webview, no
//! single-instance clash), so it works next to an open Anix. `watch`/`session` play from the
//! terminal; `dev` holds the testing and debugging tools.

pub mod args;
pub mod bell;
pub mod completions;
pub mod dev;
pub mod download;
pub mod episodes;
pub mod mark;
pub mod new_episodes;
pub mod ext;
pub mod out;
pub mod pick;
pub mod schedule;
pub mod session;
pub mod watch;

use args::Command;
use out::{Out, EXIT_FAILED, EXIT_OK, EXIT_USAGE};

/// The flag that selects this mode.
pub const CLI_ARG: &str = "--cli";

/// Entry point from `main`: `args` is the whole command line. Returns the exit code.
pub fn run(args: Vec<std::ffi::OsString>) -> i32 {
    let words: Vec<String> = args
        .get(1..)
        .unwrap_or_default()
        .iter()
        .filter(|a| *a != CLI_ARG)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let parsed = match args::parse(&words) {
        Ok(parsed) => parsed,
        Err(e) => {
            eprintln!("anix: {}\n{}", e.message, e.usage);
            return EXIT_USAGE;
        }
    };
    let out = Out { json: parsed.json };
    match parsed.command {
        Command::Help(text) => {
            println!("{}", text);
            EXIT_OK
        }
        Command::Version => {
            if out.json {
                out.emit(&serde_json::json!({ "version": env!("CARGO_PKG_VERSION") }));
            } else {
                println!("anix {}", env!("CARGO_PKG_VERSION"));
            }
            EXIT_OK
        }
        Command::Watch(watch) => {
            let profile = parsed.profile.as_ref().filter(|_| crate::profile::active().is_none());
            if let Some(dir) = profile {
                if let Err(e) = crate::profile::apply(dir) {
                    out::error(&format!("{}: {}", dir.display(), e));
                    return EXIT_FAILED;
                }
            }
            init_logging(parsed.verbose);
            match tokio::runtime::Runtime::new() {
                Ok(runtime) => runtime.block_on(session::run(watch, out)),
                Err(e) => {
                    out::error(&format!("cannot start: {}", e));
                    EXIT_FAILED
                }
            }
        }
        Command::Ext(ext) => run_async(&parsed.profile, parsed.verbose, ext::run(ext, out)),
        Command::Schedule(range) => run_async(&parsed.profile, parsed.verbose, schedule::run(range, out)),
        Command::Bell(bell) => run_async(&parsed.profile, parsed.verbose, bell::run(bell, out)),
        Command::Completions(shell) => {
            print!("{}", completions::script(shell));
            EXIT_OK
        }
        Command::Dev(dev) => {
            // A selftest makes its own profile; for the rest `main` applied the flag already.
            let selftest = matches!(dev, args::Dev::Selftest { .. });
            let profile = parsed.profile.as_ref().filter(|_| !selftest && crate::profile::active().is_none());
            if let Some(dir) = profile {
                if let Err(e) = crate::profile::apply(dir) {
                    out::error(&format!("{}: {}", dir.display(), e));
                    return EXIT_FAILED;
                }
            }
            init_logging(parsed.verbose);
            // Before the runtime starts: it changes the environment.
            let scratch = if selftest {
                match dev::selftest::prepare() {
                    Ok(scratch) => Some(scratch),
                    Err(e) => {
                        out::error(&e);
                        return EXIT_FAILED;
                    }
                }
            } else {
                None
            };
            let runtime = match tokio::runtime::Runtime::new() {
                Ok(runtime) => runtime,
                Err(e) => {
                    out::error(&format!("cannot start: {}", e));
                    return EXIT_FAILED;
                }
            };
            runtime.block_on(dev::run(dev, out, scratch))
        }
    }
}

/// Applies `--profile` (unless `main` did), starts logging and a runtime, and runs `job`.
fn run_async(profile: &Option<std::path::PathBuf>, verbose: bool, job: impl std::future::Future<Output = i32>) -> i32 {
    if let Some(dir) = profile.as_ref().filter(|_| crate::profile::active().is_none()) {
        if let Err(e) = crate::profile::apply(dir) {
            out::error(&format!("{}: {}", dir.display(), e));
            return EXIT_FAILED;
        }
    }
    init_logging(verbose);
    match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime.block_on(job),
        Err(e) => {
            out::error(&format!("cannot start: {}", e));
            EXIT_FAILED
        }
    }
}

/// Logs go to stderr: warnings by default, everything with `-v`.
fn init_logging(verbose: bool) {
    let level = if verbose { tracing::Level::DEBUG } else { tracing::Level::WARN };
    let _ = tracing_subscriber::fmt()
        .with_max_level(level)
        .log_internal_errors(false)
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stderr()))
        .with_writer(std::io::stderr)
        .try_init();
}
