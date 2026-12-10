use crate::plugins::health::{self, DirectoryList, PluginHealth};
use crate::plugins::registry::{PluginConfig, PluginInfo, PluginRepo, PluginUpdate};
use serde_json::Value;
use std::collections::HashMap;
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub async fn list_plugin_repos(state: State<'_, AppState>) -> Result<Vec<PluginRepo>, String> {
    Ok(state.plugins.list_repos())
}

/// Downloads the repository's index and every streaming plugin in it.
#[tauri::command]
pub async fn add_plugin_repo(state: State<'_, AppState>, url: String) -> Result<PluginRepo, String> {
    state.plugins.add_repo(&url).await
}

#[tauri::command]
pub async fn remove_plugin_repo(state: State<'_, AppState>, url: String) -> Result<(), String> {
    state.plugins.remove_repo(&url).await
}

#[tauri::command]
pub async fn refresh_plugin_repos(state: State<'_, AppState>) -> Result<Vec<PluginRepo>, String> {
    Ok(state.plugins.refresh_repos().await)
}

#[tauri::command]
pub async fn list_plugins(state: State<'_, AppState>) -> Result<Vec<PluginInfo>, String> {
    Ok(state.plugins.list_plugins())
}

#[tauri::command]
pub async fn set_plugin_enabled(state: State<'_, AppState>, id: String, enabled: bool) -> Result<(), String> {
    state.plugins.set_enabled(&id, enabled).await
}

/// The plugin's own settings (its manifest's `userConfig`) with the values in effect.
#[tauri::command]
pub async fn get_plugin_config(state: State<'_, AppState>, id: String) -> Result<PluginConfig, String> {
    state.plugins.plugin_config(&id)
}

/// Saves values for the plugin's settings and reloads the plugin with them.
#[tauri::command]
pub async fn set_plugin_config(
    state: State<'_, AppState>,
    id: String,
    values: HashMap<String, Value>,
) -> Result<(), String> {
    state.plugins.set_plugin_config(&id, &values).await
}

/// Runs a quick test search through one plugin; nothing is played.
#[tauri::command]
pub async fn test_plugin(state: State<'_, AppState>, id: String) -> Result<PluginHealth, String> {
    let result = health::test_plugin(&state.plugins, &id).await;
    health::remember(&result);
    Ok(result)
}

/// The latest test result of every plugin, from Test, Test all or the background check.
#[tauri::command]
pub async fn get_plugin_health() -> Result<Vec<PluginHealth>, String> {
    Ok(health::remembered())
}

/// The test search through every enabled plugin at once.
#[tauri::command]
pub async fn test_all_plugins(state: State<'_, AppState>) -> Result<Vec<PluginHealth>, String> {
    let ids: Vec<String> = state
        .plugins
        .list_plugins()
        .into_iter()
        .filter(|p| p.enabled)
        .map(|p| p.id)
        .collect();
    let mut tasks = tokio::task::JoinSet::new();
    for (order, id) in ids.into_iter().enumerate() {
        let registry = state.plugins.clone();
        tasks.spawn(async move { (order, health::test_plugin(&registry, &id).await) });
    }
    let mut results = Vec::new();
    while let Some(done) = tasks.join_next().await {
        if let Ok(result) = done {
            results.push(result);
        }
    }
    results.sort_by_key(|(order, _)| *order);
    for (_, health) in &results {
        health::remember(health);
    }
    Ok(results.into_iter().map(|(_, health)| health).collect())
}

/// Installed plugins whose repository lists another version; nothing is installed.
#[tauri::command]
pub async fn check_plugin_updates(state: State<'_, AppState>) -> Result<Vec<PluginUpdate>, String> {
    Ok(state.plugins.available_updates().await)
}

/// The extension lists the project site recommends; empty when it publishes none.
#[tauri::command]
pub async fn get_plugin_directory(state: State<'_, AppState>) -> Result<Vec<DirectoryList>, String> {
    Ok(health::fetch_directory(&state.client, crate::clients::update::SITE_URL).await)
}

/// The site, among `pending` pairs of (site key, ids of the plugins whose requests met its
/// check), that extension `id` is waiting on.
pub fn pending_site_for(pending: &[(String, Vec<String>)], id: &str) -> Option<String> {
    pending.iter().find(|(_, ids)| ids.iter().any(|known| known == id)).map(|(site, _)| site.clone())
}

/// The refusal of a verify link: a fixed sentence the UI turns into its own text by code
/// (`error.rs::code_for_message`, `errorCodes.ts`).
fn refused(word: &str) -> String {
    format!("Verify link: {}", word)
}

/// The installed, switched-on extension an `anix://verify/<id>` link names. Nothing is started.
pub fn check_extension(registry: &crate::plugins::registry::PluginRegistry, id: &str) -> Result<PluginInfo, String> {
    if !crate::plugins::registry::valid_plugin_id(id) {
        return Err(refused("unknown"));
    }
    let plugin = registry.list_plugins().into_iter().find(|p| p.id == id).ok_or_else(|| refused("unknown"))?;
    if !plugin.enabled {
        return Err(refused("off"));
    }
    Ok(plugin)
}

static VERIFYING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Held while the check of one extension is being opened; a second link for it is refused.
pub struct VerifyClaim(String);

impl Drop for VerifyClaim {
    fn drop(&mut self) {
        VERIFYING.lock().unwrap_or_else(|p| p.into_inner()).retain(|id| *id != self.0);
    }
}

pub fn claim_verification(id: &str) -> Result<VerifyClaim, String> {
    let mut busy = VERIFYING.lock().unwrap_or_else(|p| p.into_inner());
    if busy.iter().any(|known| known == id) {
        return Err(refused("busy"));
    }
    busy.push(id.to_string());
    Ok(VerifyClaim(id.to_string()))
}

/// Which site's check extension `id` is waiting on. Only called after the user pressed Open: when
/// the extension has not met a check in this run, one search is made (the user asked for it).
pub async fn site_to_verify(registry: &crate::plugins::registry::PluginRegistry, id: &str) -> Result<String, String> {
    use crate::web_session::{self, SessionUse};
    check_extension(registry, id)?;
    let pending: Vec<(String, Vec<String>)> = web_session::verification_status()
        .into_iter()
        .map(|p| (p.site.clone(), crate::plugins::net::plugins_for_site(&p.site)))
        .collect();
    if let Some(site) = pending_site_for(&pending, id) {
        return Ok(site);
    }
    let _ = registry.providers();
    let runtime = registry.runtime(id).ok_or_else(|| refused("none"))?;
    let options = serde_json::json!({ "media": health::test_media(), "query": "One Piece", "dub": false, "year": 1999 });
    let started = std::time::Instant::now();
    let _ = runtime.call("search", &[options], health::TEST_TIMEOUT, SessionUse::Create).await;
    match runtime.running().and_then(|engine| engine.net().failure_since(started)) {
        Some(crate::error::AppError::VerificationRequired { site, .. }) => Ok(site),
        _ => Err(refused("none")),
    }
}

/// First step of an `anix://verify/<id>` link: checks the id and returns the extension's name for
/// the confirm dialog. Starts nothing.
#[tauri::command]
pub async fn prepare_extension_verification(state: State<'_, AppState>, id: String) -> Result<String, String> {
    check_extension(&state.plugins, &id).map(|p| p.name)
}

/// Second step, after the user pressed Open: opens the "Verify to continue" window of the site.
#[tauri::command]
pub async fn open_extension_verification(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let _claim = claim_verification(&id)?;
    let site = site_to_verify(&state.plugins, &id).await?;
    crate::web_session::open_verification(&site).await.map_err(|e| e.reason())
}
