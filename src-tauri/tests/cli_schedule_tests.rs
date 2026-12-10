//! `anix --cli schedule` and `bell`: the airing list for the followed titles, from the cached copy,
//! and the bell switch that writes the app's own row. In-memory database, no network.

mod english_ui;

use anix_lib::cli::args::Range;
use anix_lib::cli::bell::set_bell;
use anix_lib::cli::schedule::{fetch_window, followed_ids, is_estimated, schedule_line, wanted, window_end};
use anix_lib::cli::watch::Title;
use anix_lib::db;
use anix_lib::models::AiringEntry;
use anix_lib::state::AppState;
use english_ui::english_ui;
use std::collections::HashSet;

fn entry(id: i64, airing_at: i64, episode: i32, media_id: i64, title: &str) -> AiringEntry {
    AiringEntry::new(id, airing_at, episode, media_id, title.to_string(), None, None, None, None, None)
}

fn title(id: i64, name: &str) -> Title {
    Title { id, title: name.to_string(), year: None, format: None, episodes: None, mal_id: None, released: None }
}

#[test]
fn only_followed_titles_inside_the_window_are_kept_earliest_first() {
    let all = vec![entry(1, 300, 4, 10, "Late"), entry(2, 100, 2, 10, "Early"), entry(3, 150, 1, 99, "Not followed"), entry(4, 5000, 1, 10, "Too far"), entry(5, 50, 1, 10, "Before")];
    let kept = wanted(all, &HashSet::from([10]), 100, 1000);
    assert_eq!(kept.iter().map(|e| e.media_title.as_str()).collect::<Vec<_>>(), ["Early", "Late"]);
}

#[test]
fn an_estimated_time_is_marked_and_an_exact_one_is_not() {
    english_ui();
    let exact = schedule_line("en", &entry(7, 1_000_000, 5, 1, "Frieren"), 1_000_000);
    let estimated = schedule_line("en", &entry(-7, 1_000_000, 5, 1, "Frieren"), 1_000_000);
    assert!(is_estimated(&entry(-1, 0, 1, 1, "x")) && !is_estimated(&entry(1, 0, 1, 1, "x")));
    assert!(exact.contains("Frieren") && exact.contains("Ep 5"), "{}", exact);
    assert!(!exact.contains("estimated"), "{}", exact);
    assert!(estimated.ends_with(" (estimated time)"), "{}", estimated);
}

#[test]
fn the_window_is_a_week_or_the_rest_of_the_local_day() {
    let now = 1_800_000_000;
    assert_eq!(window_end(Range::Week, now), now + 7 * 24 * 3600);
    let end = window_end(Range::Today, now);
    assert!(end > now && end - now <= 24 * 3600, "{}", end - now);
}

#[tokio::test]
async fn the_week_comes_from_the_cached_copy_for_bells_and_watching_titles() {
    english_ui();
    let pool = db::init_db_in_memory().await.unwrap();
    let (from, to) = (1_000, 1_000 + 7 * 24 * 3600);
    db::cache_schedule(&pool, from, to, &[entry(1, 2_000, 3, 21, "Belled"), entry(2, 3_000, 8, 22, "Other"), entry(-3, 4_000, 2, 23, "Watching")], false).await.unwrap();
    db::save_notification_preference(&pool, &anix_lib::models::NotificationPreference::new(21, true, "Belled".into(), None)).await.unwrap();
    db::save_notification_preference(&pool, &anix_lib::models::NotificationPreference::new(22, false, "Other".into(), None)).await.unwrap();
    let state = AppState::new(pool.clone());

    let entries = fetch_window(&state, from, to, false).await.unwrap();
    let mut ids = followed_ids(&pool).await.unwrap();
    ids.insert(23); // on the Watching list
    let shown = wanted(entries, &ids, from, to);

    assert_eq!(shown.iter().map(|e| e.media_title.as_str()).collect::<Vec<_>>(), ["Belled", "Watching"]);
    assert!(is_estimated(&shown[1]));
}

#[tokio::test]
async fn the_bell_is_switched_in_the_database_the_way_the_app_does_it() {
    let pool = db::init_db_in_memory().await.unwrap();
    set_bell(&pool, &title(154587, "Frieren"), true).await.unwrap();
    let on = db::list_notification_preferences(&pool).await.unwrap();
    assert_eq!((on.len(), on[0].media_id, on[0].media_title.as_str()), (1, 154587, "Frieren"));
    assert!(followed_ids(&pool).await.unwrap().contains(&154587));

    set_bell(&pool, &title(154587, "Frieren"), false).await.unwrap();
    assert!(db::list_notification_preferences(&pool).await.unwrap().is_empty());

    // A stand-in id (negative) may have a bell; id 0 is no title.
    set_bell(&pool, &title(-300_000_099, "Stand-in"), true).await.unwrap();
    assert_eq!(db::list_notification_preferences(&pool).await.unwrap().len(), 1);
    assert!(set_bell(&pool, &title(0, "Nothing"), true).await.is_err());
}
