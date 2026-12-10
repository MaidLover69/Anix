//! `anix --cli mark`: progress without playing, through the app's own history paths, with the
//! tracker update only queued. In-memory database; no network.

mod english_ui;

use anix_lib::cli::mark::mark_episodes;
use anix_lib::cli::watch::{Deps, Lookup, Title};
use anix_lib::db;
use anix_lib::error::AppError;
use async_trait::async_trait;
use english_ui::english_ui;
use std::sync::Arc;

struct Nothing;

#[async_trait]
impl Lookup for Nothing {
    async fn search(&self, _q: &str) -> Result<Vec<Title>, AppError> {
        Ok(vec![])
    }
    async fn title(&self, _id: i64) -> Result<Title, AppError> {
        Err(AppError::Other("none".into()))
    }
}

async fn deps() -> Deps {
    english_ui();
    let pool = db::init_db_in_memory().await.unwrap();
    Deps { state: Arc::new(anix_lib::state::AppState::new(pool.clone())), pool, lookup: Arc::new(Nothing), providers: None }
}

fn frieren() -> Title {
    Title { id: 154587, title: "Sousou no Frieren".into(), year: None, format: None, episodes: Some(28), mal_id: None, released: Some(28) }
}

#[tokio::test]
async fn marking_watched_records_the_episodes_and_leaves_the_others_as_they_were() {
    let deps = deps().await;
    // Episode 7 was watched earlier and episode 9 is half-way through.
    db::set_episodes_watched(&deps.pool, 154587, "Sousou no Frieren", None, &[7.0], true).await.unwrap();
    anix_lib::accounts::sync::save_watch_progress(
        &deps.pool,
        &anix_lib::models::HistoryEntry::new(154587, "Sousou no Frieren".into(), None, 9.0, None, "alpha".into(), "sub".into(), 600_000, 1_440_000, db::current_unix_millis(), false),
    )
    .await
    .unwrap();

    let written = mark_episodes(&deps, &frieren(), &[1, 2, 3], true).await.unwrap();

    assert_eq!(written, 3);
    assert_eq!(db::get_watched_episodes(&deps.pool, 154587).await.unwrap(), vec![1.0, 2.0, 3.0, 7.0]);
    assert_eq!(db::get_episode_progress(&deps.pool, 154587, 9.0).await.unwrap(), Some((600_000, 1_440_000)), "other episodes keep their position");
}

#[tokio::test]
async fn marking_a_finished_episode_watched_again_does_not_shorten_it() {
    let deps = deps().await;
    anix_lib::accounts::sync::save_watch_progress(
        &deps.pool,
        &anix_lib::models::HistoryEntry::new(154587, "Sousou no Frieren".into(), None, 4.0, None, "alpha".into(), "sub".into(), 1_400_000, 1_440_000, db::current_unix_millis(), false),
    )
    .await
    .unwrap();
    mark_episodes(&deps, &frieren(), &[4], true).await.unwrap();
    let (position, duration) = db::get_episode_progress(&deps.pool, 154587, 4.0).await.unwrap().unwrap();
    assert_eq!((position, duration), (1_440_000, 1_440_000), "it goes to its known end, never back");
}

#[tokio::test]
async fn unmarking_takes_only_the_named_episodes_back() {
    let deps = deps().await;
    mark_episodes(&deps, &frieren(), &[1, 2, 3, 4], true).await.unwrap();

    mark_episodes(&deps, &frieren(), &[2, 3], false).await.unwrap();

    assert_eq!(db::get_watched_episodes(&deps.pool, 154587).await.unwrap(), vec![1.0, 4.0]);
}

#[tokio::test]
async fn marking_watched_queues_the_tracker_update_without_sending_it_and_unmarking_queues_nothing() {
    let deps = deps().await;
    let rows = |sql: &'static str| {
        let pool = deps.pool.clone();
        async move { sqlx::query_scalar::<_, i64>(sql).fetch_one(&pool).await.unwrap_or(0) }
    };
    mark_episodes(&deps, &frieren(), &[2, 5], false).await.unwrap();
    assert_eq!(rows("SELECT COUNT(*) FROM account_sync_queue").await, 0, "unmarking queues nothing");

    mark_episodes(&deps, &frieren(), &[2, 5], true).await.unwrap();

    let highest: i64 = rows("SELECT MAX(progress) FROM account_sync_queue").await;
    assert_eq!(highest, 5, "one update for the highest episode, queued and not sent");
    assert_eq!(rows("SELECT COUNT(*) FROM account_sync_queue WHERE progress <> 5").await, 0);
}
