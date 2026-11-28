//! Bookmarks inside an episode: validation, listing order, limits and deleting.

use anix_lib::bookmarks::{self, MAX_BOOKMARKS_PER_EPISODE, MAX_LABEL_CHARS};
use anix_lib::db;

#[tokio::test]
async fn bookmarks_are_listed_by_time_and_deleted_by_id() {
    let pool = db::init_db_in_memory().await.expect("in-memory database");
    let late = bookmarks::add(&pool, 21, 3.0, 612.5, "  the duel  ").await.unwrap();
    let early = bookmarks::add(&pool, 21, 3.0, 61.0, "").await.unwrap();
    bookmarks::add(&pool, 21, 4.0, 5.0, "other episode").await.unwrap();
    bookmarks::add(&pool, 22, 3.0, 5.0, "other anime").await.unwrap();

    let list = bookmarks::list(&pool, 21, 3.0).await.unwrap();
    assert_eq!(list.iter().map(|b| b.id).collect::<Vec<_>>(), vec![early.id, late.id], "earliest first");
    assert_eq!(list[1].label, "the duel", "the label is trimmed");
    assert_eq!(list[1].position_ms, 612_500);

    assert!(bookmarks::delete(&pool, early.id).await.unwrap());
    assert!(!bookmarks::delete(&pool, early.id).await.unwrap(), "already gone");
    assert_eq!(bookmarks::list(&pool, 21, 3.0).await.unwrap().len(), 1);
    assert_eq!(bookmarks::list(&pool, 21, 4.0).await.unwrap().len(), 1, "other episodes are untouched");
}

#[tokio::test]
async fn bad_positions_labels_and_ids_are_refused() {
    let pool = db::init_db_in_memory().await.expect("in-memory database");
    for seconds in [f64::NAN, f64::INFINITY, -1.0, 24.0 * 3600.0 + 1.0] {
        assert!(bookmarks::add(&pool, 1, 1.0, seconds, "").await.is_err(), "{seconds}");
    }
    assert!(bookmarks::add(&pool, 1, f64::NAN, 5.0, "").await.is_err());
    assert!(bookmarks::add(&pool, 1, -1.0, 5.0, "").await.is_err());
    assert!(bookmarks::add(&pool, 0, 1.0, 5.0, "").await.is_err());
    let long = "x".repeat(MAX_LABEL_CHARS + 1);
    assert!(bookmarks::add(&pool, 1, 1.0, 5.0, &long).await.is_err());
    assert!(bookmarks::add(&pool, 1, 1.0, 5.0, "bad\nlabel").await.is_err(), "control characters");
    assert!(bookmarks::add(&pool, 1, 1.0, 5.0, &"x".repeat(MAX_LABEL_CHARS)).await.is_ok());
    assert!(bookmarks::list(&pool, 1, f64::NAN).await.is_err());
}

#[tokio::test]
async fn an_episode_keeps_a_bounded_number_of_bookmarks() {
    let pool = db::init_db_in_memory().await.expect("in-memory database");
    for i in 0..MAX_BOOKMARKS_PER_EPISODE {
        bookmarks::add(&pool, 7, 1.0, i as f64, "").await.unwrap();
    }
    assert!(bookmarks::add(&pool, 7, 1.0, 999.0, "").await.is_err());
    assert!(bookmarks::add(&pool, 7, 2.0, 1.0, "").await.is_ok(), "the limit is per episode");
}

/// A backup restore keeps the same rules as adding by hand: at most the cap per episode (the
/// profile's own bookmarks first) and no label with a control character.
#[tokio::test]
async fn a_restore_keeps_the_per_episode_cap_and_the_label_rule() {
    let pool = db::init_db_in_memory().await.expect("in-memory database");
    for i in 0..MAX_BOOKMARKS_PER_EPISODE - 2 {
        bookmarks::add(&pool, 7, 1.0, i as f64, "own").await.unwrap();
    }
    let row = |e: f64, p: i64, l: &str| serde_json::json!({ "anilist_id": 7, "episode_number": e, "position_ms": p, "label": l, "created_at": 1 });
    let mut rows: Vec<serde_json::Value> = (0..5).map(|i| row(1.0, 500_000 + i, "backup")).collect();
    rows.push(row(2.0, 1_000, "bell\u{7}"));
    rows.push(row(2.0, 2_000, "next\u{85}line"));
    rows.push(row(2.0, 3_000, "fine"));
    rows.extend((0..150).map(|i| row(3.0, i, "")));
    let mut conn = pool.acquire().await.unwrap();
    bookmarks::restore(&mut conn, &serde_json::Value::Array(rows).to_string()).await.unwrap();
    drop(conn);

    let first = bookmarks::list(&pool, 7, 1.0).await.unwrap();
    assert_eq!(first.len(), MAX_BOOKMARKS_PER_EPISODE, "only up to the cap");
    assert_eq!(first.iter().filter(|b| b.label == "own").count(), MAX_BOOKMARKS_PER_EPISODE - 2, "the profile's own stay");
    let second = bookmarks::list(&pool, 7, 2.0).await.unwrap();
    assert_eq!(second.iter().map(|b| b.label.as_str()).collect::<Vec<_>>(), vec!["fine"], "control characters are refused");
    assert_eq!(bookmarks::list(&pool, 7, 3.0).await.unwrap().len(), MAX_BOOKMARKS_PER_EPISODE);
    assert!(bookmarks::add(&pool, 7, 4.0, 1.0, "").await.is_ok(), "other episodes still take bookmarks");
}
