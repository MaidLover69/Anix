//! A mapping that flips back to an AniList id copies stand-in bookmarks again.

use anix_lib::bookmarks;
use anix_lib::catalogue::ids::{self, ExtIds, Site};
use anix_lib::db;

#[tokio::test]
async fn a_mapping_that_flips_back_does_not_duplicate_bookmarks() {
    // Arrange: a bookmark under a stand-in id whose mapping goes A, then B, then A again.
    let pool = db::init_db_in_memory().await.unwrap();
    let (a, b) = (154_587_i32, 154_588_i32);
    let stand_in = ids::synthetic_id(Site::Mal, 52_991).unwrap() as i32;
    bookmarks::add(&pool, stand_in, 1.0, 300.0, "mark").await.unwrap();
    // Act
    for target in [a, b, a] {
        ids::remember(&pool, &ExtIds { anilist: Some(target as i64), mal: Some(52_991), ..Default::default() }, 1)
            .await
            .unwrap();
        db::merge_stand_in_ids(&pool).await.unwrap();
    }
    // Assert
    assert_eq!(bookmarks::list(&pool, a, 1.0).await.unwrap().len(), 1, "one copy under A");
    assert_eq!(bookmarks::list(&pool, b, 1.0).await.unwrap().len(), 1, "one copy under B");
}

async fn plan(pool: &sqlx::SqlitePool, sql: &str) -> String {
    use sqlx::Row;
    sqlx::query(sqlx::AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")))
        .fetch_all(pool)
        .await
        .unwrap()
        .iter()
        .map(|r| r.get::<String, _>("detail"))
        .collect::<Vec<_>>()
        .join(" | ")
}

#[tokio::test]
async fn watched_list_and_unread_count_use_their_indexes() {
    let pool = db::init_db_in_memory().await.unwrap();
    let watched = plan(&pool, "SELECT anilist_id FROM watch_history WHERE completed = 1 ORDER BY updated_at DESC").await;
    assert!(watched.contains("idx_history_completed"), "{watched}");
    assert!(!watched.contains("TEMP B-TREE"), "{watched}");
    let unread = plan(&pool, "SELECT COUNT(*) FROM notices WHERE read = 0").await;
    assert!(unread.contains("idx_notices_unread"), "{unread}");
}
