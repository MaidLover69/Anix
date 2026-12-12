//! `anix --cli ext`: the extension list of Settings > Plugins from a terminal. Every change goes
//! through `PluginRegistry`, so the same validation and limits apply; nothing here checks less.

use super::args::Ext;
use super::out::{self, Out, EXIT_FAILED, EXIT_NEEDS_VERIFY, EXIT_NOT_FOUND, EXIT_NO_EXTENSION, EXIT_OK, EXIT_USAGE};
use super::watch::Failure;
use crate::i18n;
use crate::plugins::health::{self, PluginHealth};
use crate::plugins::registry::{valid_plugin_id, PluginInfo, PluginRegistry};
use serde_json::{json, Value};
use std::sync::Arc;

/// How many extensions `ext test` searches through at once, like the app's Test all.
pub const TEST_PARALLEL: usize = 2;

/// The link that asks Anix to open an extension's check window.
pub fn verify_link(id: &str) -> String {
    format!("anix://verify/{}", id)
}

/// Whether a desktop session is there to show a window.
pub fn has_desktop(var: impl Fn(&str) -> Option<String>) -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"].iter().any(|name| var(name).is_some_and(|v| !v.is_empty()))
}

fn state_word(lang: &str, plugin: &PluginInfo) -> &'static str {
    let key = match (plugin.enabled, plugin.status.as_str()) {
        (_, "error") => "cli_ext_state_error",
        (true, _) => "cli_ext_state_on",
        (false, _) => "cli_ext_state_off",
    };
    i18n::text(lang, key)
}

/// One installed extension as JSON (English keys).
pub fn plugin_json(plugin: &PluginInfo) -> Value {
    json!({
        "id": plugin.id,
        "name": plugin.name,
        "version": plugin.version,
        "lang": plugin.lang,
        "enabled": plugin.enabled,
        "status": plugin.status,
        "error": plugin.error,
        "repo": plugin.repo_url,
    })
}

/// One line of `ext list`.
pub fn plugin_line(lang: &str, plugin: &PluginInfo) -> String {
    format!("{}\t{} {}\t{}", out::clean(&plugin.id), out::clean(&plugin.name), out::clean(&plugin.version), state_word(lang, plugin))
}

fn find(registry: &PluginRegistry, id: &str) -> Result<PluginInfo, Failure> {
    let unknown = || Failure { code: EXIT_USAGE, message: crate::cli::out::fill(i18n::current(), "cli_ext_unknown", &[("id", id)]) };
    if !valid_plugin_id(id) {
        return Err(unknown());
    }
    registry.list_plugins().into_iter().find(|p| p.id == id).ok_or_else(unknown)
}

/// The test search through `ids`, `parallel` at a time; the results come back in the order of `ids`.
pub async fn test_all(registry: &PluginRegistry, ids: &[String], parallel: usize) -> Vec<PluginHealth> {
    let gate = Arc::new(tokio::sync::Semaphore::new(parallel.max(1)));
    let mut tasks = tokio::task::JoinSet::new();
    for (order, id) in ids.iter().cloned().enumerate() {
        let (registry, gate) = (registry.clone(), gate.clone());
        tasks.spawn(async move {
            let _turn = gate.acquire().await;
            (order, health::test_plugin(&registry, &id).await)
        });
    }
    let mut results = Vec::new();
    while let Some(done) = tasks.join_next().await {
        if let Ok(result) = done {
            results.push(result);
        }
    }
    results.sort_by_key(|(order, _)| *order);
    results.into_iter().map(|(_, health)| health).collect()
}

/// One line per test result, in the user's language.
pub fn health_line(lang: &str, health: &PluginHealth) -> String {
    let ms = health.latency_ms.to_string();
    let reason = health.error.clone().unwrap_or_default();
    let key = match health.status.as_str() {
        "ok" => "cli_ext_test_ok",
        "empty" => "cli_ext_test_empty",
        "timeout" => "cli_ext_test_timeout",
        "verification" => "cli_ext_test_verify",
        _ => "cli_ext_test_error",
    };
    crate::cli::out::fill(lang, key, &[("id", &health.id), ("ms", &ms), ("reason", &reason)])
}

/// 0 when at least one extension works, else 1.
pub fn test_exit(results: &[PluginHealth]) -> i32 {
    if results.iter().any(|h| h.status == "ok") {
        EXIT_OK
    } else {
        EXIT_FAILED
    }
}

/// Asks Anix to open the check window of extension `id`. `hand_off` starts or reaches Anix with
/// the link; without a desktop session nothing is started and the user is told what to do instead.
/// Returns what to print.
pub fn verify(
    registry: &PluginRegistry,
    id: &str,
    desktop: bool,
    hand_off: &dyn Fn(&str) -> Result<(), String>,
) -> Result<Vec<String>, Failure> {
    let lang = i18n::current();
    let plugin = find(registry, id)?;
    if !plugin.enabled {
        return Err(Failure { code: EXIT_USAGE, message: crate::cli::out::fill(lang, "cli_ext_verify_off", &[("name", &plugin.name)]) });
    }
    if !desktop {
        return Err(Failure { code: EXIT_NEEDS_VERIFY, message: crate::cli::out::fill(lang, "cli_ext_verify_desktop", &[("name", &plugin.name)]) });
    }
    hand_off(&verify_link(id)).map_err(|reason| Failure {
        code: EXIT_FAILED,
        message: crate::cli::out::fill(lang, "cli_ext_verify_failed", &[("reason", &reason)]),
    })?;
    Ok(vec![crate::cli::out::fill(lang, "cli_ext_verify_opening", &[("name", &plugin.name)]), i18n::text(lang, "cli_ext_verify_limit").to_string()])
}

/// The program that opens Anix: the AppImage when this runs from one (its own exe is a mount that
/// vanishes when the CLI exits), else this executable.
pub fn hand_off_target() -> Result<std::path::PathBuf, String> {
    crate::system::autostart::current_exec_target().ok_or_else(|| "could not find the Anix program".to_string())
}

/// Starts Anix with `url` (or hands it to the running one, through the single-instance check) and
/// does not wait for it.
pub fn open_in_anix(url: &str) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    let exe = hand_off_target()?;
    std::process::Command::new(exe)
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .process_group(0)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn fail(failure: &Failure) -> i32 {
    if !failure.message.is_empty() {
        out::error(&failure.message);
    }
    failure.code
}

/// The commands that change the extension list. A running Anix keeps the list in memory and writes
/// it back, so a change made here would be lost.
pub fn changes_the_list(command: &Ext) -> bool {
    matches!(command, Ext::On(_) | Ext::Off(_) | Ext::Add(_) | Ext::Remove(_) | Ext::Refresh)
}

/// The refusal for a list-changing command while Anix runs.
pub fn refuse_while_running(command: &Ext, anix_running: bool) -> Option<Failure> {
    (changes_the_list(command) && anix_running).then(|| Failure { code: EXIT_FAILED, message: i18n::text(i18n::current(), "cli_ext_app_running").to_string() })
}

/// Runs one `ext` command; returns the exit code.
pub async fn run(command: Ext, out: Out) -> i32 {
    // The single-instance check is the app's own (never with a profile); asked only when it matters.
    if changes_the_list(&command) {
        if let Some(refusal) = refuse_while_running(&command, crate::system::second_launch::this_start()) {
            return fail(&refusal);
        }
    }
    run_with(&PluginRegistry::open_default(), command, out, &open_in_anix).await
}

/// `run` on a given registry and hand-off (tests use their own).
pub async fn run_with(registry: &PluginRegistry, command: Ext, out: Out, hand_off: &dyn Fn(&str) -> Result<(), String>) -> i32 {
    let lang = i18n::current();
    match command {
        Ext::List => {
            let plugins = registry.list_plugins();
            if out.json {
                out.emit(&Value::Array(plugins.iter().map(plugin_json).collect()));
            } else if plugins.is_empty() {
                println!("{}", i18n::text(lang, "cli_ext_none"));
            } else {
                plugins.iter().for_each(|p| println!("{}", plugin_line(lang, p)));
            }
            EXIT_OK
        }
        Ext::On(id) => switch(registry, &id, true, out).await,
        Ext::Off(id) => switch(registry, &id, false, out).await,
        Ext::Refresh => {
            let repos = registry.refresh_repos().await;
            if out.json {
                out.emit(&json!(repos));
            }
            for repo in repos.iter().filter(|_| !out.json) {
                let count = repo.plugin_count.to_string();
                let line = crate::cli::out::fill(lang, "cli_ext_repo_line", &[("name", &repo.name), ("count", &count)]);
                println!("{}{}", line, repo.error.as_ref().map(|e| format!(" ({})", out::clean(e))).unwrap_or_default());
            }
            EXIT_OK
        }
        Ext::Add(link) => match registry.add_repo(&link).await {
            Ok(repo) => {
                if out.json {
                    out.emit(&json!(repo));
                } else {
                    let count = repo.plugin_count.to_string();
                    println!("{}", crate::cli::out::fill(lang, "cli_ext_added", &[("name", &repo.name), ("count", &count)]));
                }
                EXIT_OK
            }
            Err(e) => {
                out::error(&e);
                EXIT_FAILED
            }
        },
        Ext::Remove(what) => remove(registry, &what, out).await,
        Ext::Test(id) => test(registry, id, out).await,
        Ext::Verify(id) => {
            let desktop = has_desktop(|name| std::env::var(name).ok());
            match verify(registry, &id, desktop, hand_off) {
                Ok(lines) => {
                    if out.json {
                        out.emit(&json!({ "id": id, "link": verify_link(&id) }));
                    } else {
                        lines.iter().for_each(|l| println!("{}", l));
                    }
                    EXIT_OK
                }
                Err(f) => fail(&f),
            }
        }
    }
}

async fn switch(registry: &PluginRegistry, id: &str, enabled: bool, out: Out) -> i32 {
    let lang = i18n::current();
    let plugin = match find(registry, id) {
        Ok(plugin) => plugin,
        Err(f) => return fail(&f),
    };
    if let Err(e) = registry.set_enabled(id, enabled).await {
        out::error(&e);
        return EXIT_FAILED;
    }
    let now = registry.list_plugins().into_iter().find(|p| p.id == id).unwrap_or(plugin);
    if out.json {
        out.emit(&plugin_json(&now));
    } else {
        println!("{}", crate::cli::out::fill(lang, "cli_ext_switched", &[("name", &now.name), ("state", state_word(lang, &now))]));
    }
    EXIT_OK
}

/// `remove <link|id>`: a link names a list; an installed extension's id names the list it came from.
async fn remove(registry: &PluginRegistry, what: &str, out: Out) -> i32 {
    let lang = i18n::current();
    let target = match registry.list_plugins().into_iter().find(|p| p.id == what) {
        Some(plugin) => plugin.repo_url,
        None => what.to_string(),
    };
    let before = registry.list_repos();
    if let Err(e) = registry.remove_repo(&target).await {
        out::error(&e);
        return EXIT_FAILED;
    }
    let after = registry.list_repos();
    let Some(gone) = before.iter().find(|r| !after.iter().any(|a| a.url == r.url)) else {
        out::error(&crate::cli::out::fill(lang, "cli_ext_remove_none", &[("what", what)]));
        return EXIT_NOT_FOUND;
    };
    if out.json {
        out.emit(&json!({ "removed": gone.url, "name": gone.name }));
    } else {
        println!("{}", crate::cli::out::fill(lang, "cli_ext_removed", &[("name", &gone.name)]));
    }
    EXIT_OK
}

async fn test(registry: &PluginRegistry, id: Option<String>, out: Out) -> i32 {
    let lang = i18n::current();
    registry.load_all().await;
    let ids = match &id {
        Some(id) => match find(registry, id) {
            Ok(plugin) => vec![plugin.id],
            Err(f) => return fail(&f),
        },
        None => registry.list_plugins().into_iter().filter(|p| p.enabled).map(|p| p.id).collect(),
    };
    if ids.is_empty() {
        out::error(i18n::text(lang, "cli_no_extension"));
        return EXIT_NO_EXTENSION;
    }
    let results = test_all(registry, &ids, TEST_PARALLEL).await;
    results.iter().for_each(health::remember);
    if out.json {
        out.emit(&json!(results));
    } else {
        results.iter().for_each(|h| println!("{}", health_line(lang, h)));
    }
    test_exit(&results)
}
