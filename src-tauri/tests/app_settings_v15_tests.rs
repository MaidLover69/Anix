//! A settings save, and a backup restore, are seen by the next read, not up to three seconds later.

use anix_lib::backup;
use anix_lib::clients::app_settings::{self, CatalogueSource};
use anix_lib::commands::settings::write_settings_file;
use anix_lib::db;
use serde_json::json;

// One test: both parts share the process-wide config folder and the read cache.
#[tokio::test]
async fn a_saved_or_restored_catalogue_source_is_seen_by_the_next_read() {
    // Arrange: a config folder with one value, read once (and so cached).
    let dir = std::env::temp_dir().join(format!("anix-settings-v15-{}", std::process::id()));
    let app = dir.join("anix");
    let path = app.join("settings.json");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(&path, r#"{"catalogue_source":"anilist"}"#).unwrap();
    std::env::set_var("XDG_CONFIG_HOME", &dir);
    assert_eq!(app_settings::current().catalogue_source, CatalogueSource::AniList);

    // Act: the save command's write path stores a new value; the page asks again at once.
    write_settings_file(&path, &json!({ "catalogue_source": "mal" })).unwrap();
    let after_save = app_settings::current().catalogue_source;

    // Act: a backup made elsewhere is restored over it.
    let source = dir.join("source.json");
    std::fs::write(&source, r#"{"catalogue_source":"kitsu"}"#).unwrap();
    let pool = db::init_db_in_memory().await.unwrap();
    let made = backup::create(&pool, &source, json!([]), None).await.unwrap();
    backup::restore(&pool, &path, &made, None).await.unwrap();
    let after_restore = app_settings::current().catalogue_source;
    let _ = std::fs::remove_dir_all(&dir);

    // Assert
    assert_eq!(after_save, CatalogueSource::MyAnimeList);
    assert_eq!(after_restore, CatalogueSource::Kitsu);
}
