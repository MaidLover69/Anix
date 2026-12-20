//! Downloads › Hold queue: while the queue is held it claims no queued row; after Resume it does.
//! Runs against an in-memory database and no providers (a claimed row fails at once).

use anix_lib::db;
use anix_lib::downloads;
use anix_lib::models::DownloadRecord;
use anix_lib::providers::manager::ProviderManager;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn queued_row() -> DownloadRecord {
    DownloadRecord {
        id: "pause-test-row".to_string(),
        anilist_id: 1,
        episode_num: 1.0,
        episode_title: None,
        series_title: "Test Show".to_string(),
        series_cover: None,
        provider: "auto".to_string(),
        category: "sub".to_string(),
        quality: "720p".to_string(),
        status: db::STATUS_QUEUED.to_string(),
        progress: 0.0,
        file_path: None,
        file_size: None,
        duration_s: None,
        error_msg: None,
        created_at: 0,
        updated_at: 0,
        audio_lang: None,
        sub_lang: None,
    }
}

#[tokio::test]
async fn a_held_queue_claims_nothing_until_it_is_resumed() {
    let dir = std::env::temp_dir().join(format!("anix-pause-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pool = db::init_db_in_memory().await.expect("in-memory database");
    db::create_download(&pool, &queued_row()).await.expect("insert row");

    downloads::set_queue_paused(true);
    assert!(downloads::queue_paused());
    let manager = ProviderManager::with_providers(vec![]);
    downloads::spawn_queue_under(pool.clone(), downloads::lookup_with(Arc::new(manager)), dir.clone());

    tokio::time::sleep(Duration::from_millis(1500)).await;
    let held = db::get_download_by_id(&pool, "pause-test-row").await.unwrap().unwrap();
    assert_eq!(held.status, db::STATUS_QUEUED, "a held queue must not start the row");

    downloads::set_queue_paused(false);
    assert!(!downloads::queue_paused());
    let start = Instant::now();
    loop {
        let rec = db::get_download_by_id(&pool, "pause-test-row").await.unwrap().unwrap();
        if rec.status != db::STATUS_QUEUED {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "the row was never claimed after Resume");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let _ = std::fs::remove_dir_all(&dir);
}
