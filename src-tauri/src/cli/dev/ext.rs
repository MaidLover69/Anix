//! `dev ext`: the `plugin_run` example's commands inside the app, plus the list and the health
//! run over the installed extensions. English output only.

use super::plugin_run::{self, Options};
use crate::cli::args::Lookup;
use crate::cli::ext as user_ext;
use crate::cli::out::{self, Out, EXIT_FAILED, EXIT_NO_EXTENSION, EXIT_OK, EXIT_USAGE};
use crate::models::AnimeQuery;
use crate::plugins::health::PluginHealth;
use crate::plugins::registry::PluginRegistry;
use serde_json::{json, Value};

/// The installed list without loading, creating or moving anything. `PluginRegistry::open` would
/// rename an unreadable state file aside, so that file is checked first and reported instead.
pub fn list_active(out: Out) -> i32 {
    if let Some(path) = super::data_dir().map(|d| d.join("plugins").join("state.json")).filter(|p| p.is_file()) {
        let readable = std::fs::read_to_string(&path).ok().is_some_and(|text| serde_json::from_str::<Value>(&text).is_ok());
        if !readable {
            out::error(&format!("{} is unreadable (not valid JSON); it was left as it is", path.display()));
            return EXIT_FAILED;
        }
    }
    list(&read_only_registry(), out)
}

pub fn list(registry: &PluginRegistry, out: Out) -> i32 {
    let plugins = registry.list_plugins();
    if out.json {
        out.emit(&Value::Array(plugins.iter().map(user_ext::plugin_json).collect()));
    } else if plugins.is_empty() {
        println!("no extensions installed");
    } else {
        for p in &plugins {
            let state = if p.status == "error" { "error" } else if p.enabled { "on" } else { "off" };
            println!("{}\t{} {}\t{}", p.id, p.name, p.version, state);
        }
    }
    EXIT_OK
}

/// Running an installed extension can write (its stored values, the registry's state file), so it
/// is only allowed in a scratch profile.
pub fn require_scratch(profile: Option<std::path::PathBuf>) -> Result<(), String> {
    match profile {
        Some(dir) if crate::profile::is_scratch(&dir) => Ok(()),
        _ => Err("running installed extensions can write to the profile, so it needs a scratch profile: \
                  make one with `anix --cli dev profile new <dir>`, add extensions with `--profile <dir> ext add <link>`, \
                  then run this with `--profile <dir>` (a manifest path needs none)"
            .to_string()),
    }
}

/// The registry of the active profile without loading or creating anything.
pub fn read_only_registry() -> PluginRegistry {
    let dir = super::data_dir().map(|d| d.join("plugins")).unwrap_or_else(|| std::env::temp_dir().join("anix-plugins-none"));
    PluginRegistry::open(dir, crate::plugins::registry::RegistryOptions::default())
}

/// A path names a manifest or payload file; anything else is an installed extension's id.
fn is_file_target(target: &str) -> bool {
    target.contains('/') || std::path::Path::new(target).is_file()
}

/// `ext test`: a manifest or payload file runs through the shared runner; an installed id runs the
/// same play path on the installed provider.
pub async fn test(target: &str, title: &str, episode: f64, dub: bool, allow_local: bool) -> i32 {
    test_with(target, title, episode, dub, allow_local, &Lookup::default()).await
}

/// `dev ext run`: the words go to the shared runner as they are.
pub async fn run_words(words: &[String]) -> i32 {
    match plugin_run::parse(words) {
        Ok(options) => plugin_run::run(options).await,
        Err(stop) => {
            let reason = match stop {
                plugin_run::Stop::Usage(Some(r)) | plugin_run::Stop::Fail(r) => r,
                plugin_run::Stop::Usage(None) => plugin_run::USAGE.to_string(),
            };
            out::error(&reason);
            EXIT_USAGE
        }
    }
}

/// [`test`] with what the extension is told about the title (media.id, year, episode count, other names).
pub async fn test_with(target: &str, title: &str, episode: f64, dub: bool, allow_local: bool, lookup: &Lookup) -> i32 {
    if is_file_target(target) {
        let mut options = Options::new(vec![target.to_string(), "play".to_string(), title.to_string(), episode.to_string()]);
        options.dub = dub;
        options.allow_local = allow_local;
        options.year = lookup.year;
        options.episodes = lookup.episodes;
        options.anilist = lookup.anilist;
        options.alt = lookup.alt.clone();
        return plugin_run::run(options).await;
    }
    if allow_local {
        out::error("--allow-local only applies to a manifest or payload file, not to an installed extension");
        return EXIT_USAGE;
    }
    if let Err(reason) = require_scratch(crate::profile::active()) {
        out::error(&reason);
        return EXIT_USAGE;
    }
    // Not `open_default`: that creates the data folders of a scratch profile that has no extensions.
    let registry = read_only_registry();
    registry.load_all().await;
    let Some(provider) = registry.providers().into_iter().find(|p| p.name() == target) else {
        out::error(&format!("'{}' is not an installed, enabled extension (see: anix --cli dev ext list)", target));
        return EXIT_USAGE;
    };
    let mut query = AnimeQuery::new(lookup.anilist, None, Some(title));
    lookup.alt.iter().for_each(|alt| query.add_title(alt));
    query.year = lookup.year;
    query.episodes = lookup.episodes;
    match plugin_run::play(&*provider, &query, episode, dub).await {
        Ok(sources) => {
            println!("{}", serde_json::to_string_pretty(&sources).unwrap_or_default());
            EXIT_OK
        }
        Err(plugin_run::Stop::Fail(reason)) | Err(plugin_run::Stop::Usage(Some(reason))) => {
            out::error(&reason);
            EXIT_FAILED
        }
        Err(plugin_run::Stop::Usage(None)) => EXIT_USAGE,
    }
}

/// The one word a test result is reported as.
pub fn health_word(health: &PluginHealth) -> &'static str {
    match health.status.as_str() {
        "ok" => "working",
        "empty" => "nothing",
        "verification" => "verify",
        _ => "error",
    }
}

/// One line per result: id, word, time and the reason when there is one.
pub fn health_line(health: &PluginHealth) -> String {
    let reason = health.error.as_deref().map(|r| format!("\t{}", r)).unwrap_or_default();
    format!("{}\t{}\t{} ms{}", health.id, health_word(health), health.latency_ms, reason)
}

/// 0 when no extension failed (an extension that found nothing or needs Verify is not a failure).
pub fn health_exit(results: &[PluginHealth]) -> i32 {
    if results.iter().any(|h| health_word(h) == "error") {
        EXIT_FAILED
    } else {
        EXIT_OK
    }
}

pub async fn health(jobs: usize, out: Out) -> i32 {
    if let Err(reason) = require_scratch(crate::profile::active()) {
        out::error(&reason);
        return EXIT_USAGE;
    }
    let registry = read_only_registry();
    registry.load_all().await;
    let ids: Vec<String> = registry.list_plugins().into_iter().filter(|p| p.enabled).map(|p| p.id).collect();
    if ids.is_empty() {
        out::error("no extension is enabled");
        return EXIT_NO_EXTENSION;
    }
    let results = user_ext::test_all(&registry, &ids, jobs).await;
    if out.json {
        let rows: Vec<Value> = results.iter().map(|h| json!({ "id": h.id, "result": health_word(h), "latency_ms": h.latency_ms, "error": h.error })).collect();
        out.emit(&Value::Array(rows));
    } else {
        results.iter().for_each(|h| println!("{}", health_line(h)));
    }
    health_exit(&results)
}

pub async fn repo(link: &str) -> i32 {
    plugin_run::run(Options::new(vec!["repo".to_string(), link.to_string()])).await
}
