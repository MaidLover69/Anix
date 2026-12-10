//! `anix --cli dev`: testing and debugging tools. They read, or write only inside a scratch
//! profile. Output is English only.

pub mod catalogue;
pub mod db;
mod doctor;
pub mod ext;
mod log;
mod notify;
pub mod plugin_run;
mod schedule;
pub mod selftest;
mod seed;
mod app;
mod bundle;

use super::args::Dev;
use super::out::{self, Out, EXIT_FAILED, EXIT_OK};
use crate::plugins::registry::PluginRegistry;
use crate::profile;
use serde_json::{json, Value};
use std::path::PathBuf;

pub async fn run(dev: Dev, out: Out, scratch: Option<selftest::Scratch>) -> i32 {
    match dev {
        Dev::ProfileNew(dir) => match profile::create(&dir) {
            Ok(dir) => {
                out.emit(&json!({ "profile": dir, "marker": profile::MARKER }));
                EXIT_OK
            }
            Err(e) => fail(&e),
        },
        Dev::ProfileRm(dir) => match profile::remove(&dir) {
            Ok(()) => {
                out.emit(&json!({ "removed": dir }));
                EXIT_OK
            }
            Err(e) => fail(&e),
        },
        Dev::Doctor { net } => {
            out.emit(&doctor::report(net).await);
            EXIT_OK
        }
        Dev::Paths => {
            out.emit(&paths());
            EXIT_OK
        }
        Dev::Log { follow, level, lines } => log::run(follow, level.as_deref(), lines, out).await,
        Dev::Settings => match settings() {
            Ok(value) => {
                out.emit(&value);
                EXIT_OK
            }
            Err(e) => fail(&e),
        },
        Dev::Db(command) => db::run(command, out).await,
        Dev::ExtList => ext::list(&PluginRegistry::open_default(), out),
        Dev::ExtTest { target, title, episode, dub, allow_local } => {
            ext::test(&PluginRegistry::open_default(), &target, &title, episode, dub, allow_local).await
        }
        Dev::ExtHealth { jobs } => ext::health(&PluginRegistry::open_default(), jobs, out).await,
        Dev::ExtRepo(link) => ext::repo(&link).await,
        Dev::CatalogueSearch { query, source, down } => catalogue::run(&query, source, &down, out).await,
        // Always read-only, so `--dry-run` only states that.
        Dev::Schedule { dry_run: _ } => schedule::run(out).await,
        Dev::NotifyTest => notify::run(out).await,
        Dev::Seed(kind) => seed::run(kind, out).await,
        Dev::App(command) => app::run(command, out).await,
        Dev::Bundle(file) => bundle::run(&file, out).await,
        Dev::Selftest { net } => match scratch {
            Some(scratch) => selftest::run(out, scratch, net).await,
            None => fail("selftest needs its own profile"),
        },
    }
}

fn fail(message: &str) -> i32 {
    out::error(message);
    EXIT_FAILED
}

pub(crate) fn data_dir() -> Option<PathBuf> {
    crate::db::app_dir_path()
}

pub(crate) fn config_dir() -> Option<PathBuf> {
    crate::db::config_dir_path()
}

pub(crate) fn log_path() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join(crate::migration::LOG_FILE_NAME))
}

/// The folders the app uses, without creating any of them.
pub(crate) fn paths() -> Value {
    json!({
        "profile": profile::active(),
        "data": data_dir(),
        "config": config_dir(),
        "cache": dirs::cache_dir().map(|dir| dir.join(crate::db::APP_DIR_NAME)),
        "log": log_path(),
        "plugins": data_dir().map(|dir| dir.join("plugins")),
    })
}

/// `settings.json` with the account logins removed. Read-only: the file is not even re-chmodded.
fn settings() -> Result<Value, String> {
    let path = config_dir().ok_or("the config folder is unknown")?.join("settings.json");
    let mut settings = match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<Value>(&text).map_err(|e| format!("{}: {}", path.display(), e))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(format!("{}: {}", path.display(), e)),
    };
    crate::accounts::store::redact_secrets(&mut settings);
    // Keys that look like logins but are not in the account list.
    if let Some(map) = settings.as_object_mut() {
        map.retain(|key, _| {
            let key = key.to_ascii_lowercase();
            !["token", "secret", "password", "cookie"].iter().any(|w| key.contains(w))
        });
    }
    Ok(settings)
}
