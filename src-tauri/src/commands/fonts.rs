//! The font families installed on the system, for the subtitle font choice.

use std::process::{Command, Stdio};

/// The most families returned; a desktop has a few hundred, so this only stops a runaway list.
pub const MAX_FONT_FAMILIES: usize = 1000;
/// Longest family name kept, matching what mpv's `sub-font` action accepts.
const MAX_NAME: usize = 100;

/// Family names from `fc-list : family` output: one line per face, each line possibly several
/// comma-separated names (`Noto Sans,Noto Sans Regular`) and `\-` escapes. Sorted, without
/// duplicates (ignoring case), without names that are blank or contain control characters, capped.
pub fn parse_fc_families(output: &str) -> Vec<String> {
    let mut names: Vec<String> = output
        .lines()
        .flat_map(|line| line.split(','))
        .map(|name| name.replace("\\-", "-").trim().to_string())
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
        let output = Command::new("fc-list").args([":", "family"]).stdin(Stdio::null()).stderr(Stdio::null()).output();
        match output {
            Ok(out) if out.status.success() => parse_fc_families(&String::from_utf8_lossy(&out.stdout)),
            _ => Vec::new(),
        }
    })
    .await
    .unwrap_or_default()
}
