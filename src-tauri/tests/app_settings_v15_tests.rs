//! A settings save is seen by the next read, not up to three seconds later.

use anix_lib::clients::app_settings::{self, CatalogueSource};

#[test]
fn a_saved_catalogue_source_is_seen_by_the_next_read() {
    // Arrange: a config folder with one value, read once (and so cached).
    let dir = std::env::temp_dir().join(format!("anix-settings-v15-{}", std::process::id()));
    let app = dir.join("anix");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("settings.json"), r#"{"catalogue_source":"anilist"}"#).unwrap();
    std::env::set_var("XDG_CONFIG_HOME", &dir);
    let before = app_settings::current().catalogue_source;
    // Act: the user changes it in Settings, and the page asks again at once.
    std::fs::write(app.join("settings.json"), r#"{"catalogue_source":"mal"}"#).unwrap();
    app_settings::invalidate();
    let after = app_settings::current().catalogue_source;
    let _ = std::fs::remove_dir_all(&dir);
    // Assert
    assert_ne!(before, after);
    assert_eq!(after, CatalogueSource::from_setting("mal"));
}
