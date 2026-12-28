//! The yearly recap: its query of the watch events and the check of its picture.

use anix_lib::db;
use anix_lib::screenshots::decode_png;
use base64::Engine as _;

#[tokio::test]
async fn returns_the_watch_events_of_a_range_with_what_history_knows() {
    let pool = db::init_db_in_memory().await.expect("in-memory database");
    for sql in [
        "INSERT INTO watch_history (anilist_id, episode_number, position_ms, duration_ms, updated_at, title, cover, category, completed) \
         VALUES (1, 1.0, 1400000, 1440000, 2000, 'One', 'https://img/1.jpg', 'dub', 1)",
        // Marked by hand: history without a watch event.
        "INSERT INTO watch_history (anilist_id, episode_number, position_ms, duration_ms, updated_at, title, completed, hand_marked) \
         VALUES (2, 1.0, 1, 1, 2000, 'Two', 1, 1)",
        "INSERT INTO watch_events (anilist_id, episode_number, day, watched_at) VALUES (1, 1.0, 0, 500)",
        "INSERT INTO watch_events (anilist_id, episode_number, day, watched_at) VALUES (1, 1.0, 1, 2000)",
        "INSERT INTO watch_events (anilist_id, episode_number, day, watched_at) VALUES (3, 2.0, 1, 2500)",
        "INSERT INTO watch_events (anilist_id, episode_number, day, watched_at) VALUES (1, 2.0, 2, 3000)",
        // A stand-in id merged into its AniList id.
        "INSERT INTO watch_events (anilist_id, episode_number, day, watched_at) VALUES (-100000007, 1.0, 1, 100)",
        "INSERT INTO catalogue_merged_ids (stand_in, anilist_id, merged_at) VALUES (-100000007, 7, 0)",
    ] {
        sqlx::query(sql).execute(&pool).await.expect(sql);
    }

    let data = db::get_recap_events(&pool, 1000, 3000).await.unwrap();
    assert_eq!(data.first_watched_at, Some(500), "the first event ever, outside the range too");
    assert_eq!(data.events.len(), 2, "from is included, to is not; stand-ins are left out");
    let one = &data.events[0];
    assert_eq!((one.anilist_id, one.watched_at, one.title.as_str(), one.duration_ms), (1, 2000, "One", 1_440_000));
    assert_eq!((one.cover.as_deref(), one.category.as_deref()), (Some("https://img/1.jpg"), Some("dub")));
    let unknown = &data.events[1];
    assert_eq!((unknown.anilist_id, unknown.title.as_str(), unknown.duration_ms), (3, "", 0));
}

#[tokio::test]
async fn an_empty_history_has_no_first_event() {
    let pool = db::init_db_in_memory().await.expect("in-memory database");
    let data = db::get_recap_events(&pool, 0, i64::MAX).await.unwrap();
    assert_eq!((data.events.len(), data.first_watched_at), (0, None));
}

#[test]
fn takes_only_a_png_from_the_page() {
    let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    assert_eq!(decode_png(&encode(&png)).unwrap(), png);
    assert!(decode_png(&encode(b"#!/bin/sh\n")).is_err());
    assert!(decode_png("not base64!").is_err());
}
