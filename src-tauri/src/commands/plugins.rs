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

/// Which site's check an `anix://verify/<id>` link is about. The id must be a plain extension id of
/// an installed, switched-on extension; nothing else is ever opened. When the extension has not met
/// a check in this run, one search is made (the user asked for it) so the site is found.
pub async fn site_to_verify(registry: &crate::plugins::registry::PluginRegistry, id: &str) -> Result<String, String> {
    use crate::web_session::{self, SessionUse};
    if !crate::plugins::registry::valid_plugin_id(id) {
        return Err(format!("'{}' is not an extension id.", id));
    }
    let Some(plugin) = registry.list_plugins().into_iter().find(|p| p.id == id) else {
        return Err(format!("No plugin named '{}' is installed.", id));
    };
    if !plugin.enabled {
        return Err(format!("{} is switched off. Turn it on first.", plugin.name));
    }
    let pending: Vec<(String, Vec<String>)> = web_session::verification_status()
        .into_iter()
        .map(|p| (p.site.clone(), crate::plugins::net::plugins_for_site(&p.site)))
        .collect();
    if let Some(site) = pending_site_for(&pending, id) {
        return Ok(site);
    }
    let _ = registry.providers();
    let runtime = registry.runtime(id).ok_or_else(|| format!("{} is not loaded.", plugin.name))?;
    let options = serde_json::json!({ "media": health::test_media(), "query": "One Piece", "dub": false, "year": 1999 });
    let started = std::time::Instant::now();
    let _ = runtime.call("search", &[options], health::TEST_TIMEOUT, SessionUse::Create).await;
    match runtime.running().and_then(|engine| engine.net().failure_since(started)) {
        Some(crate::error::AppError::VerificationRequired { site, .. }) => Ok(site),
        _ => Err(format!("{} does not ask for a check right now.", plugin.name)),
    }
}

/// Opens the "Verify to continue" window of an extension's site (the `anix://verify/<id>` link).
#[tauri::command]
pub async fn open_extension_verification(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let site = site_to_verify(&state.plugins, &id).await?;
    crate::web_session::open_verification(&site).await.map_err(|e| e.reason())
}
