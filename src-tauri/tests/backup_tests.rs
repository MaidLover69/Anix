//! Backup and restore: a round trip into a fresh profile, the version check, and logins only
//! when sealed with a passphrase.

use anix_lib::backup;
use anix_lib::bookmarks;
use anix_lib::db;
use anix_lib::models::{CustomPlaylistItem, HistoryEntry};
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct Profile {
    dir: PathBuf,
    pool: SqlitePool,
}

impl Profile {
    async fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "anix-backup-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self { dir, pool: db::init_db_in_memory().await.unwrap() }
    }

    fn settings_path(&self) -> PathBuf {
        self.dir.join("settings.json")
    }

    fn settings(&self) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.settings_path()).unwrap_or("{}".into())).unwrap()
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn count(pool: &SqlitePool, table: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {}", table))).fetch_one(pool).await.unwrap()
}

async fn filled() -> Profile {
    let profile = Profile::new().await;
    let pool = &profile.pool;
    db::add_to_watchlist(pool, 1, "One", Some("c1.jpg"), Some("TV"), Some(70)).await.unwrap();
    db::set_watchlist_status(pool, 2, "Two", None, None, None, "COMPLETED", false).await.unwrap();
    db::set_watchlist_status(pool, -100_005_300, "Stand-in", None, None, None, "PAUSED", true).await.unwrap();
    for (episode, position) in [(1.0, 1_400_000), (2.0, 300_000), (12.5, 10)] {
        db::update_watch_progress(
            pool,
            &HistoryEntry {
                anilist_id: 1,
                title: "One".into(),
                episode_number: episode,
                provider: "auto".into(),
                category: "sub".into(),
                position_ms: position,
                duration_ms: 1_440_000,
                updated_at: db::current_unix_millis(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    }
    let playlist = db::create_custom_playlist(pool, "Weekend", Some("Two episodes"), Some("genre=Drama&sort=score")).await.unwrap();
    let item = |n: f64| CustomPlaylistItem {
        id: format!("item-{}", n),
        playlist_id: playlist.id.clone(),
        anilist_id: 1,
        mal_id: Some(5100),
        episode_num: n,
        episode_title: None,
        series_title: "One".into(),
        series_cover: None,
        category: "sub".into(),
        sort_order: n as i64,
        added_at: 0,
    };
    db::add_items_to_custom_playlist(pool, &[item(1.0), item(2.0)]).await.unwrap();
    bookmarks::add(pool, 1, 1.0, 95.5, "The fight").await.unwrap();
    bookmarks::add(pool, 1, 2.0, 12.0, "").await.unwrap();

    let settings = json!({
        "theme": "mocha",
        "anilist_token": "secret-anilist",
        "mal_access_token": "secret-mal",
        "mal_refresh_token": "secret-refresh",
        "anilist_viewer_name": "viewer",
    });
    std::fs::write(profile.settings_path(), settings.to_string()).unwrap();
    profile
}

#[tokio::test]
async fn backup_round_trip_restores_the_same_counts_without_logins() {
    let source = filled().await;
    let made = backup::create(&source.pool, &source.settings_path(), json!(["frieren", "one piece"]), None)
        .await
        .unwrap();
    let bytes = backup::to_bytes(&made, true).unwrap();
    assert_eq!(&bytes[..2], &[0x1f, 0x8b], "gzip");
    let text = String::from_utf8_lossy(&backup::to_bytes(&made, false).unwrap()).to_string();
    // No token, and no login at all, in a file without a passphrase.
    for secret in ["secret-anilist", "secret-mal", "secret-refresh", "anilist_viewer_name"] {
        assert!(!text.contains(secret), "{} leaked", secret);
    }
    assert!(made.logins.is_none());

    let target = Profile::new().await;
    std::fs::write(target.settings_path(), json!({ "theme": "dark", "mal_access_token": "kept" }).to_string()).unwrap();
    let parsed = backup::from_bytes(&bytes).unwrap();
    let summary = backup::restore(&target.pool, &target.settings_path(), &parsed, None).await.unwrap();

    for table in backup::TABLES {
        assert_eq!(count(&target.pool, table).await, count(&source.pool, table).await, "{}", table);
        assert_eq!(summary.counts[table] as i64, count(&source.pool, table).await, "{}", table);
    }
    assert_eq!(count(&target.pool, "watchlist").await, 3);
    assert_eq!(count(&target.pool, "watch_history").await, 3);
    assert_eq!(db::get_watchlist(&target.pool).await.unwrap(), db::get_watchlist(&source.pool).await.unwrap());
    assert_eq!(db::get_watched_episodes(&target.pool, 1).await.unwrap(), vec![1.0]);
    assert_eq!(db::get_episode_progress(&target.pool, 1, 12.5).await.unwrap(), Some((10, 1_440_000)));
    let playlists = db::list_custom_playlists(&target.pool).await.unwrap();
    assert_eq!((playlists[0].name.as_str(), playlists[0].description.as_deref()), ("Weekend", Some("Two episodes")));
    assert_eq!(playlists[0].rule.as_deref(), Some("genre=Drama&sort=score"), "the smart-collection rule comes back");
    assert_eq!(db::get_custom_playlist_items(&target.pool, &playlists[0].id).await.unwrap().len(), 2);
    assert_eq!(summary.search_history, json!(["frieren", "one piece"]));
    assert!(!summary.has_logins && !summary.logins_restored);

    // Settings come back; the target's own login stays, none comes from the file.
    let settings = target.settings();
    assert_eq!(settings["theme"], "mocha");
    assert_eq!(settings["mal_access_token"], "kept");
    assert!(settings.get("anilist_token").is_none());

    // The days of watching come back too (streak, yearly recap).
    let events = db::get_recap_events(&source.pool, 0, i64::MAX).await.unwrap();
    assert!(!events.events.is_empty());
    assert_eq!(db::get_recap_events(&target.pool, 0, i64::MAX).await.unwrap(), events);

    // Restoring twice does not duplicate anything.
    backup::restore(&target.pool, &target.settings_path(), &parsed, None).await.unwrap();
    assert_eq!(count(&target.pool, "watch_history").await, 3);
    assert_eq!(count(&target.pool, "watch_events").await, count(&source.pool, "watch_events").await);
    assert_eq!(count(&target.pool, "custom_playlist_items").await, 2);
}

#[tokio::test]
async fn backup_from_before_smart_collections_restores_playlists_without_a_rule() {
    let source = filled().await;
    let mut made = backup::create(&source.pool, &source.settings_path(), json!([]), None).await.unwrap();
    // A 1.4.0 backup: playlist rows have no `rule` key at all.
    for row in made.tables["custom_playlists"].as_array_mut().unwrap() {
        assert!(row.as_object_mut().unwrap().remove("rule").is_some(), "1.4.1 backups carry the rule");
    }
    let old = String::from_utf8(backup::to_bytes(&made, false).unwrap()).unwrap();
    assert!(!old.contains("\"rule\""));

    let target = Profile::new().await;
    let parsed = backup::from_bytes(old.as_bytes()).unwrap();
    backup::restore(&target.pool, &target.settings_path(), &parsed, None).await.unwrap();
    let playlists = db::list_custom_playlists(&target.pool).await.unwrap();
    assert_eq!(playlists.len(), 1);
    assert_eq!((playlists[0].name.as_str(), playlists[0].rule.as_deref()), ("Weekend", None));
    assert_eq!(count(&target.pool, "custom_playlist_items").await, 2);
}

#[tokio::test]
async fn restored_playlist_rule_that_is_not_valid_is_not_handed_to_the_page() {
    let source = filled().await;
    let mut made = backup::create(&source.pool, &source.settings_path(), json!([]), None).await.unwrap();
    made.tables["custom_playlists"][0]["rule"] = json!("<img src=x>");

    let target = Profile::new().await;
    backup::restore(&target.pool, &target.settings_path(), &made, None).await.unwrap();
    let playlists = db::list_custom_playlists(&target.pool).await.unwrap();
    assert_eq!((playlists[0].name.as_str(), playlists[0].rule.as_deref()), ("Weekend", None));
}

#[tokio::test]
async fn backup_restore_keeps_newer_items_and_progress() {
    let profile = filled().await;
    let pool = &profile.pool;
    let made = backup::create(pool, &profile.settings_path(), json!([]), None).await.unwrap();

    // After the backup: one more playlist item, and episode 2 finished.
    let playlist = db::list_custom_playlists(pool).await.unwrap().remove(0);
    let mut item = db::get_custom_playlist_items(pool, &playlist.id).await.unwrap().remove(0);
    item.id = "item-added-later".into();
    item.episode_num = 3.0;
    db::add_items_to_custom_playlist(pool, &[item]).await.unwrap();
    db::update_watch_progress(
        pool,
        &HistoryEntry {
            anilist_id: 1,
            title: "One".into(),
            episode_number: 2.0,
            provider: "auto".into(),
            category: "sub".into(),
            position_ms: 1_430_000,
            duration_ms: 1_440_000,
            updated_at: db::current_unix_millis() + 60_000,
            ..Default::default()
        },
    )
    .await
    .unwrap();

    backup::restore(pool, &profile.settings_path(), &made, None).await.unwrap();

    assert_eq!(db::get_custom_playlist_items(pool, &playlist.id).await.unwrap().len(), 3);
    assert_eq!(db::get_episode_progress(pool, 1, 2.0).await.unwrap(), Some((1_430_000, 1_440_000)));
    assert_eq!(db::get_watched_episodes(pool, 1).await.unwrap(), vec![1.0, 2.0]);
}

#[tokio::test]
async fn backup_with_passphrase_seals_the_logins() {
    let source = filled().await;
    let made = backup::create(&source.pool, &source.settings_path(), json!([]), Some("correct horse")).await.unwrap();
    let text = String::from_utf8(backup::to_bytes(&made, false).unwrap()).unwrap();
    assert!(!text.contains("secret-anilist") && !text.contains("secret-refresh"));
    assert!(made.logins.is_some());
    let parsed = backup::from_bytes(text.as_bytes()).unwrap();

    // A wrong passphrase writes nothing.
    let target = Profile::new().await;
    let result = backup::restore(&target.pool, &target.settings_path(), &parsed, Some("wrong")).await;
    assert!(result.unwrap_err().to_string().contains("passphrase"));
    assert_eq!(count(&target.pool, "watchlist").await, 0);

    // No passphrase: everything but the logins.
    let summary = backup::restore(&target.pool, &target.settings_path(), &parsed, None).await.unwrap();
    assert!(summary.has_logins && !summary.logins_restored);
    assert!(target.settings().get("anilist_token").is_none());

    let summary = backup::restore(&target.pool, &target.settings_path(), &parsed, Some("correct horse")).await.unwrap();
    assert!(summary.logins_restored);
    let settings = target.settings();
    assert_eq!(settings["anilist_token"], "secret-anilist");
    assert_eq!(settings["mal_refresh_token"], "secret-refresh");
    assert_eq!(settings["anilist_viewer_name"], "viewer");
}

#[tokio::test]
async fn restoring_logins_keeps_a_sign_in_the_backup_does_not_have() {
    let source = filled().await;
    let made = backup::create(&source.pool, &source.settings_path(), json!([]), Some("correct horse")).await.unwrap();

    // The target signed in to Comick and AniList after the backup; the backup has AniList and MAL.
    let target = Profile::new().await;
    let current = json!({
        "comick_access_token": "current-comick",
        "comick_user_name": "reader",
        "anilist_token": "current-anilist",
        "anilist_token_expires_at": 99,
    });
    std::fs::write(target.settings_path(), current.to_string()).unwrap();

    // Without the passphrase every current login stays as it is.
    backup::restore(&target.pool, &target.settings_path(), &made, None).await.unwrap();
    assert_eq!(target.settings()["comick_access_token"], "current-comick");
    assert_eq!(target.settings()["anilist_token"], "current-anilist");

    let summary = backup::restore(&target.pool, &target.settings_path(), &made, Some("correct horse")).await.unwrap();
    assert!(summary.logins_restored);
    let settings = target.settings();
    assert!(settings["comick_access_token"] == "current-comick", "the Comick sign-in was dropped");
    assert_eq!(settings["comick_user_name"], "reader");
    assert!(settings["anilist_token"] == "secret-anilist", "the backup's AniList sign-in was not restored");
    assert!(settings["mal_refresh_token"] == "secret-refresh", "the backup's MAL sign-in was not restored");
    // A service comes back whole: no expiry left over from the replaced AniList sign-in.
    assert!(settings.get("anilist_token_expires_at").is_none());
}

#[tokio::test]
async fn backup_refuses_newer_formats_and_other_files() {
    let source = filled().await;
    let made = backup::create(&source.pool, &source.settings_path(), json!([]), None).await.unwrap();
    let mut newer = serde_json::to_value(&made).unwrap();
    newer["version"] = json!(backup::VERSION + 1);
    let error = backup::from_bytes(newer.to_string().as_bytes()).unwrap_err().to_string();
    assert!(error.contains("newer version of Anix"), "{}", error);

    for not_backup in [&b"{\"format\":\"other\",\"version\":1}"[..], b"not json", b""] {
        let error = backup::from_bytes(not_backup).unwrap_err().to_string();
        assert!(error.contains("not an Anix backup"), "{}", error);
    }

    // Tokens written in plain settings by hand are never restored.
    let mut forged = made.clone();
    forged.settings["anilist_token"] = json!("forged");
    let target = Profile::new().await;
    backup::restore(&target.pool, &target.settings_path(), &forged, None).await.unwrap();
    assert!(target.settings().get("anilist_token").is_none());
}

#[test]
fn backup_pbkdf2_matches_the_rfc_7914_vector() {
    // PBKDF2-HMAC-SHA256, P = "passwd", S = "salt", c = 1 (first 32 bytes).
    let key = backup::pbkdf2(b"passwd", b"salt", 1);
    let hex: String = key.iter().map(|b| format!("{:02x}", b)).collect();
    assert_eq!(hex, "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc");
}

#[test]
fn backup_file_name_dates_land_on_the_right_civil_day() {
    use anix_lib::commands::backup::civil_date;
    assert_eq!(civil_date(0), "1970-01-01");
    assert_eq!(civil_date(-1), "1969-12-31");
    assert_eq!(civil_date(364), "1970-12-31");
    assert_eq!(civil_date(365), "1971-01-01");
    assert_eq!(civil_date(11_016), "2000-02-29");
    assert_eq!(civil_date(11_017), "2000-03-01");
    assert_eq!(civil_date(19_782), "2024-02-29");
    assert_eq!(civil_date(19_783), "2024-03-01");
    assert_eq!(civil_date(20_088), "2024-12-31");
    assert_eq!(civil_date(20_089), "2025-01-01");
    // 2100 is not a leap year: 28 February is followed by 1 March.
    assert_eq!(civil_date(47_540), "2100-02-28");
    assert_eq!(civil_date(47_541), "2100-03-01");
}

#[tokio::test]
async fn restoring_bookmarks_adds_the_missing_ones_and_keeps_the_profiles_own() {
    let source = filled().await;
    let made = backup::create(&source.pool, &source.settings_path(), json!([]), None).await.unwrap();
    let target = Profile::new().await;
    // The target's own bookmark has the same row id as the backup's first one, but is another bookmark.
    let own = bookmarks::add(&target.pool, 7, 3.0, 40.0, "Mine").await.unwrap();
    assert_eq!(own.id, 1);

    backup::restore(&target.pool, &target.settings_path(), &made, None).await.unwrap();
    assert_eq!(bookmarks::list(&target.pool, 7, 3.0).await.unwrap().len(), 1, "the profile's own bookmark stays");
    let first = bookmarks::list(&target.pool, 1, 1.0).await.unwrap();
    assert_eq!((first.len(), first[0].position_ms, first[0].label.as_str()), (1, 95_500, "The fight"));
    assert_eq!(count(&target.pool, "episode_bookmarks").await, 3);

    // Restoring the same file again adds nothing twice.
    backup::restore(&target.pool, &target.settings_path(), &made, None).await.unwrap();
    assert_eq!(count(&target.pool, "episode_bookmarks").await, 3);
}

#[test]
fn writing_a_backup_file_leaves_no_temporary_file_and_replaces_the_old_one() {
    let dir = std::env::temp_dir().join(format!("anix-backup-write-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("anix-backup.json.gz");
    std::fs::write(&target, b"old").unwrap();
    anix_lib::commands::playlists::write_atomic(&target, b"new").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"new");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_backup_file_is_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("anix-backup-mode-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("backup.json.gz");
    std::fs::write(&target, b"old").unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644)).unwrap();
    anix_lib::commands::playlists::write_atomic(&target, b"new").unwrap();
    let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o777;
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(mode, 0o600);
}

#[test]
fn writing_through_a_symlink_keeps_the_link_and_updates_its_target() {
    let dir = std::env::temp_dir().join(format!("anix-backup-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let real = dir.join("real.json.gz");
    let link = dir.join("link.json.gz");
    std::fs::write(&real, b"old").unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    anix_lib::commands::playlists::write_atomic(&link, b"new").unwrap();
    let still_link = std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink();
    let target = std::fs::read(&real).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(still_link, "the link must stay a link");
    assert_eq!(target, b"new");
}
