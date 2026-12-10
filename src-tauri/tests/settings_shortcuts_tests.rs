//! Keys changed in Settings › Shortcuts and the UI zoom are stored as they are and come back unchanged.

use anix_lib::commands::settings::{read_settings_file, write_settings_file};
use serde_json::json;

#[test]
fn shortcuts_and_zoom_survive_a_save_and_a_read() {
    // Arrange: a settings file with other keys, one rebound key, one cleared key and a zoom.
    let dir = std::env::temp_dir().join(format!("anix-settings-shortcuts-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.json");
    let saved = json!({
        "theme": "dark",
        "shortcuts": { "player.mute": "q", "nav.back": null },
        "ui_zoom": 125,
    });

    // Act
    write_settings_file(&path, &saved).unwrap();
    let read = read_settings_file(&path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    // Assert: nothing dropped, nothing renamed, the cleared key still null.
    assert_eq!(read, saved);
    assert!(read["shortcuts"]["nav.back"].is_null());
}
