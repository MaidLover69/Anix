//! Screenshots of the player. The page never gives a path: the folder is the user's Pictures
//! folder (`Anix` inside), the file name is built here from a sanitised hint and the position,
//! and a file that exists is never overwritten.

use base64::Engine as _;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

/// The biggest picture accepted from the page (a 4K PNG is a few MB).
pub const MAX_PNG_BYTES: usize = 32 * 1024 * 1024;
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const MAX_NAME_CHARS: usize = 80;
/// Leaves room for " - 1h02m05s (1000).png" within the 255-byte file name limit.
const MAX_NAME_BYTES: usize = 200;
const FOLDER: &str = "Anix";

/// A file name part that cannot hold a path, a dot or a control character.
pub fn sanitize_name(hint: &str) -> String {
    let kept: String = hint
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '\'' | '(' | ')') { c } else { ' ' })
        .collect();
    let name = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut name: String = name.chars().take(MAX_NAME_CHARS).collect();
    while name.len() > MAX_NAME_BYTES {
        name.pop();
    }
    let name = name.trim().to_string();
    if name.is_empty() { FOLDER.to_string() } else { name }
}

/// `<name> - 12m34s.png` (`1h02m05s` from an hour on).
pub fn file_name(hint: &str, position_secs: f64) -> String {
    let total = if position_secs.is_finite() && position_secs > 0.0 { position_secs as u64 } else { 0 };
    let (h, m, s) = (total / 3600, total % 3600 / 60, total % 60);
    let at = if h > 0 { format!("{h}h{m:02}m{s:02}s") } else { format!("{m}m{s:02}s") };
    format!("{} - {}.png", sanitize_name(hint), at)
}

pub fn check_png(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_PNG_BYTES {
        return Err("The screenshot is too big".to_string());
    }
    if !bytes.starts_with(&PNG_MAGIC) {
        return Err("The screenshot is not a PNG picture".to_string());
    }
    Ok(())
}

/// The screenshot folder: the user's Pictures folder from the XDG user dirs (or `~/Pictures`),
/// then `Anix`. Created when missing.
pub fn screenshot_dir() -> Result<PathBuf, String> {
    let pictures = dirs::picture_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Pictures")))
        .ok_or("The Pictures folder is unknown")?;
    let dir = pictures.join(FOLDER);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {}", dir.display(), e))?;
    Ok(dir)
}

/// Creates a new, empty file for `hint` and `position` in `dir`, adding " (2)", " (3)" … to the
/// name when it exists (`create_new`: an existing file is never opened for writing).
pub fn reserve(dir: &Path, hint: &str, position_secs: f64) -> Result<(PathBuf, File), String> {
    let base = file_name(hint, position_secs);
    let stem = base.trim_end_matches(".png");
    for n in 1..=1000 {
        let name = if n == 1 { base.clone() } else { format!("{stem} ({n}).png") };
        let path = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Could not save {}: {}", path.display(), e)),
        }
    }
    Err("Too many screenshots with the same name".to_string())
}

/// Saves a PNG from the page into `dir`. Nothing is left behind when it fails.
pub fn save_png(dir: &Path, hint: &str, position_secs: f64, bytes: &[u8]) -> Result<PathBuf, String> {
    check_png(bytes)?;
    let (path, mut file) = reserve(dir, hint, position_secs)?;
    if let Err(e) = file.write_all(bytes) {
        let _ = std::fs::remove_file(&path);
        return Err(format!("Could not save {}: {}", path.display(), e));
    }
    Ok(path)
}

/// The web player's screenshot (the PNG as base64, drawn from the `<video>`).
#[tauri::command]
pub async fn save_screenshot(png_base64: String, name: String, position: f64) -> Result<(), String> {
    save_png(&screenshot_dir()?, &name, position, &decode_png(&png_base64)?).map(drop)
}

/// The page's base64 as PNG bytes, refused when it is too big or not a PNG.
pub fn decode_png(png_base64: &str) -> Result<Vec<u8>, String> {
    // 4 base64 characters carry 3 bytes; refuse before decoding something huge.
    if png_base64.len() > MAX_PNG_BYTES / 3 * 4 + 4 {
        return Err("The screenshot is too big".to_string());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(png_base64.as_bytes())
        .map_err(|_| "The screenshot is not valid".to_string())?;
    check_png(&bytes)?;
    Ok(bytes)
}

/// The yearly recap's picture, written where the user says in the save dialog (which starts in
/// the screenshot folder and asks before replacing a file). False when it was cancelled.
#[tauri::command]
pub async fn save_recap_picture(app: AppHandle, png_base64: String, year: i32) -> Result<bool, String> {
    let bytes = decode_png(&png_base64)?;
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = app
            .dialog()
            .file()
            .set_file_name(format!("Anix {year}.png"))
            .add_filter("PNG", &["png"]);
        if let Ok(dir) = screenshot_dir() {
            dialog = dialog.set_directory(dir);
        }
        dialog.blocking_save_file().and_then(|p| p.into_path().ok())
    })
    .await
    .map_err(|e| format!("The file picker failed: {}", e))?;
    let Some(path) = picked else { return Ok(false) };
    std::fs::write(&path, bytes).map_err(|e| format!("Could not save {}: {}", path.display(), e))?;
    Ok(true)
}

/// Opens the screenshot folder (only that folder) in the file manager.
#[tauri::command]
pub async fn open_screenshot_folder() -> Result<(), String> {
    let dir = screenshot_dir()?;
    crate::commands::player::spawn_reaped(
        crate::commands::player::sanitized_command("xdg-open")
            .arg(&dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null()),
    )
    .map(drop)
    .map_err(|e| format!("Could not open {}: {}", dir.display(), e))
}
