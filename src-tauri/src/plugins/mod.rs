//! Streaming plugins: JavaScript providers in Seanime's `onlinestream-provider` format, run in
//! a sandboxed engine and installed from repositories the user adds.

pub mod dom;
pub mod engine;
pub mod health;
pub mod net;
pub mod transpile;
pub mod provider;
pub mod registry;
pub mod userconfig;
pub mod scanner_utils;

use once_cell::sync::Lazy;
use std::collections::HashSet;
use std::sync::Mutex;

static INTERNED: Lazy<Mutex<HashSet<&'static str>>> = Lazy::new(|| Mutex::new(HashSet::new()));

/// A `'static` copy of a plugin id, which the provider interfaces name providers by. Each
/// distinct id is kept once for the life of the process.
pub fn intern(text: &str) -> &'static str {
    let mut known = INTERNED.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(found) = known.get(text) {
        return found;
    }
    let leaked: &'static str = Box::leak(text.to_string().into_boxed_str());
    known.insert(leaked);
    leaked
}

/// How long after launch the installed plugins are started and their lists refreshed. The first
/// seconds belong to the window, the catalogue and the cover pictures; starting all the plugins
/// at once there (a thread and a script runtime each) took about a second of processor time and
/// slowed the Home screen. A lookup that comes sooner starts the plugins it needs by itself.
pub const LOAD_DELAY: std::time::Duration = std::time::Duration::from_secs(8);

/// Waits `delay`, then loads the installed plugins and, when `refresh` is set, looks for new
/// versions in their lists.
pub async fn load_after(registry: registry::PluginRegistry, delay: std::time::Duration, refresh: bool) {
    tokio::time::sleep(delay).await;
    registry.load_all().await;
    if refresh {
        registry.refresh_repos().await;
    }
    // What the load and the refresh freed is handed back once things have been quiet.
    engine::note_activity();
}

/// Announces plugin changes to the frontend and, in the background, loads the installed
/// plugins and looks for new versions once the first seconds have passed.
pub fn start(app: tauri::AppHandle, registry: registry::PluginRegistry) {
    use tauri::Emitter;
    let announcer = app.clone();
    registry.set_notifier(std::sync::Arc::new(move || {
        if let Err(e) = announcer.emit(registry::EVENT_PLUGINS_CHANGED, ()) {
            tracing::warn!("could not announce a plugin change: {}", e);
        }
    }));
    let health_announcer = app.clone();
    health::start_background(
        registry.clone(),
        std::sync::Arc::new(move || {
            let _ = health_announcer.emit(health::EVENT_HEALTH_CHANGED, ());
        }),
    );
    let refresh = !crate::system::safe_mode::active();
    if !refresh {
        tracing::info!("Safe mode: the extension lists are not refreshed at start");
    }
    tauri::async_runtime::spawn(load_after(registry, LOAD_DELAY, refresh));
}
