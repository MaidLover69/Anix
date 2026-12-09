//! The font families installed on the system, for the subtitle font choice.

use std::process::Stdio;

/// The most families returned; a desktop has a few hundred, so this only stops a runaway list.
pub const MAX_FONT_FAMILIES: usize = 10_000;
/// Longest family name kept, matching what mpv's `sub-font` action accepts.
const MAX_NAME: usize = 100;

/// Family names from `fc-list --format '%{family[0]}\n'` output: the primary family of each
/// face, one per line (the style aliases like `Noto Sans Gujarati UI Thin` are left out). Sorted,
/// without duplicates (ignoring case), without names that are blank or contain control
/// characters, capped.
pub fn parse_fc_families(output: &str) -> Vec<String> {
    let mut names: Vec<String> = output
        .lines()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty() && name.chars().count() <= MAX_NAME && !name.chars().any(char::is_control))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup_by(|a, b| a.to_lowercase() == b.to_lowercase());
    names.truncate(MAX_FONT_FAMILIES);
    names
}

/// Installed font families; empty when fontconfig's `fc-list` is missing or fails.
#[tauri::command]
pub async fn list_system_fonts() -> Vec<String> {
    tokio::task::spawn_blocking(|| {
        let output = crate::commands::player::sanitized_command("fc-list").args(["--format", "%{family[0]}\\n"]).stdin(Stdio::null()).stderr(Stdio::null()).output();
        match output {
            Ok(out) if out.status.success() => parse_fc_families(&String::from_utf8_lossy(&out.stdout)),
            _ => Vec::new(),
        }
    })
    .await
    .unwrap_or_default()
}
