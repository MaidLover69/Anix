//! `anix --cli ne`: the list of new episodes of belled titles, built from a seeded database and a
//! fake catalogue (no network), and the picker's parsing.

mod english_ui;

use anix_lib::cli::new_episodes::{build, collect, parse_selection, queues, NewEpisode, Selection, LIST_CAP};
use anix_lib::cli::watch::{Deps, Lookup, Title};
use anix_lib::db;
use anix_lib::error::AppError;
use anix_lib::models::NotificationPreference;
use async_trait::async_trait;
use english_ui::english_ui;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

fn title(id: i64, name: &str, released: Option<i32>) -> Title {
    Title { id, title: name.into(), year: None, format: None, episodes: None, mal_id: None, released }
}

struct Fake(Vec<Title>, Vec<i64>, std::sync::atomic::AtomicUsize);

#[async_trait]
impl Lookup for Fake {
    async fn search(&self, _query: &str) -> Result<Vec<Title>, AppError> {
        Ok(self.0.clone())
    }
    async fn title(&self, id: i64) -> Result<Title, AppError> {
        self.2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.0.iter().find(|t| t.id == id).cloned().ok_or_else(|| AppError::Other("all down".into()))
    }
    async fn title_and_finished(&self, id: i64) -> Result<(Title, bool), AppError> {
        Ok((self.title(id).await?, self.1.contains(&id)))
    }
}

async fn deps(titles: Vec<Title>) -> Deps {
    deps_with_finished(titles, vec![]).await
}

async fn deps_with_finished(titles: Vec<Title>, finished: Vec<i64>) -> Deps {
    english_ui();
    let pool = db::init_db_in_memory().await.unwrap();
    Deps { state: Arc::new(anix_lib::state::AppState::new(pool.clone())), pool, lookup: Arc::new(Fake(titles, finished, Default::default())), providers: None }
}

async fn bell(pool: &sqlx::SqlitePool, id: i64, name: &str) {
    db::save_notification_preference(pool, &NotificationPreference { media_id: id, enabled: true, media_title: name.into(), cover_image: None }).await.unwrap();
}

async fn watched(pool: &sqlx::SqlitePool, id: i32, episodes: &[f64]) {
    db::set_episodes_watched(pool, id, "x", None, episodes, true).await.unwrap();
}

fn pairs(list: &[NewEpisode]) -> Vec<(i64, u32, bool)> {
    list.iter().map(|i| (i.title.id, i.episode, i.source_found)).collect()
}

#[test]
fn the_list_holds_the_aired_episodes_after_the_last_watched_one_with_their_state() {
    let bells = [title(1, "A", None), title(2, "B", None)];
    let aired = HashMap::from([(1, 6), (2, 3)]);
    let watched = HashMap::from([(1, vec![1.0, 2.0, 4.0]), (2, vec![])]);
    let found = HashSet::from([(1, 6), (2, 1)]);
    let list = build(&bells, &aired, &watched, &found);
    assert_eq!(pairs(&list), vec![(1, 5, false), (1, 6, true), (2, 1, true), (2, 2, false), (2, 3, false)]);
}

#[test]
fn a_title_with_nothing_after_its_last_watched_episode_or_no_aired_count_is_left_out() {
    let bells = [title(1, "A", None), title(2, "B", None)];
    let aired = HashMap::from([(1, 4)]);
    let watched = HashMap::from([(1, vec![4.0])]);
    assert!(build(&bells, &aired, &watched, &HashSet::new()).is_empty());
}

#[test]
fn a_long_show_lists_only_its_newest_episodes() {
    let bells = [title(1, "One Piece", None)];
    let list = build(&bells, &HashMap::from([(1, 1100)]), &HashMap::new(), &HashSet::new());
    assert_eq!(list.len() as u32, LIST_CAP);
    assert_eq!(list.last().unwrap().episode, 1100);
    assert_eq!(list[0].episode, 1100 - LIST_CAP + 1);
}

#[test]
fn the_picker_reads_numbers_ranges_all_and_quit() {
    assert_eq!(parse_selection("1,3,5-7", 8), Selection::Picked(vec![0, 2, 4, 5, 6]));
    assert_eq!(parse_selection(" a ", 3), Selection::Picked(vec![0, 1, 2]));
    assert_eq!(parse_selection("ALL", 2), Selection::Picked(vec![0, 1]));
    assert_eq!(parse_selection("q", 3), Selection::Quit);
    assert_eq!(parse_selection("4", 3), Selection::Invalid, "past the end of the list");
    assert_eq!(parse_selection("0", 3), Selection::Invalid);
    assert_eq!(parse_selection("3-1", 5), Selection::Invalid);
    assert_eq!(parse_selection("x", 5), Selection::Invalid);
    assert_eq!(parse_selection("", 5), Selection::Invalid);
}

#[test]
fn picked_episodes_play_per_title_lowest_first_in_the_order_titles_were_picked() {
    let a = title(1, "A", None);
    let b = title(2, "B", None);
    let list: Vec<NewEpisode> = [(&b, 3), (&a, 5), (&a, 4), (&b, 1)]
        .iter()
        .map(|(t, e)| NewEpisode { title: (*t).clone(), episode: *e, source_found: false })
        .collect();
    let groups = queues(&list, &[0, 1, 2, 3, 2]);
    let shaped: Vec<(i64, Vec<u32>)> = groups.iter().map(|(t, e)| (t.id, e.clone())).collect();
    assert_eq!(shaped, vec![(2, vec![1, 3]), (1, vec![4, 5])]);
}

#[tokio::test]
async fn collect_reads_bells_history_and_release_checks_from_the_database() {
    let deps = deps(vec![title(10, "Frieren", Some(5)), title(20, "Other", Some(2))]).await;
    bell(&deps.pool, 10, "Frieren").await;
    bell(&deps.pool, 20, "Other").await;
    watched(&deps.pool, 10, &[1.0, 2.0]).await;
    watched(&deps.pool, 20, &[1.0, 2.0]).await;
    sqlx::query("INSERT INTO release_checks (media_id, episode, track, airing_at, outcome, provider) VALUES (10, 4, 'sub', 1, 'found', 'alpha'), (10, 5, 'sub', 2, 'missing', NULL)")
        .execute(&deps.pool)
        .await
        .unwrap();
    let before_notified = db::list_notified_episodes(&deps.pool).await.unwrap();
    let before_checks: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM release_checks").fetch_one(&deps.pool).await.unwrap();

    let list = collect(&deps).await.unwrap();

    assert_eq!(pairs(&list), vec![(10, 3, false), (10, 4, true), (10, 5, false)]);
    assert_eq!(db::list_notified_episodes(&deps.pool).await.unwrap(), before_notified, "notified_episodes is not touched");
    let after_checks: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM release_checks").fetch_one(&deps.pool).await.unwrap();
    assert_eq!(after_checks, before_checks);
}

#[tokio::test]
async fn with_the_catalogue_down_the_aired_count_comes_from_the_release_checks() {
    let deps = deps(vec![]).await;
    bell(&deps.pool, 10, "Frieren").await;
    bell(&deps.pool, 30, "Never checked").await;
    watched(&deps.pool, 10, &[1.0]).await;
    sqlx::query("INSERT INTO release_checks (media_id, episode, track, airing_at, outcome) VALUES (10, 3, 'sub', 1, 'found')")
        .execute(&deps.pool)
        .await
        .unwrap();
    let list = collect(&deps).await.unwrap();
    assert_eq!(pairs(&list), vec![(10, 2, false), (10, 3, true)]);
    assert_eq!(list[0].title.title, "Frieren", "the bell's own title is used offline");
}

#[tokio::test]
async fn a_bell_that_is_off_is_not_listed() {
    let deps = deps(vec![title(10, "Frieren", Some(5))]).await;
    db::save_notification_preference(&deps.pool, &NotificationPreference { media_id: 10, enabled: false, media_title: "Frieren".into(), cover_image: None })
        .await
        .unwrap();
    assert!(collect(&deps).await.unwrap().is_empty());
}

fn with_total(mut t: Title, total: i32) -> Title {
    t.episodes = Some(total);
    t
}

#[tokio::test]
async fn an_airing_show_with_only_a_total_lists_nothing_past_the_confirmed_episodes() {
    let deps = deps(vec![with_total(title(10, "Airing", None), 24)]).await;
    bell(&deps.pool, 10, "Airing").await;
    watched(&deps.pool, 10, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0]).await;
    sqlx::query("INSERT INTO release_checks (media_id, episode, track, airing_at, outcome) VALUES (10, 12, 'sub', 1, 'found')")
        .execute(&deps.pool)
        .await
        .unwrap();
    let list = collect(&deps).await.unwrap();
    assert_eq!(pairs(&list), vec![(10, 11, false), (10, 12, true)], "episodes 13 to 24 have not aired");
}

#[tokio::test]
async fn an_airing_show_with_a_total_and_no_confirmed_episode_lists_nothing() {
    let deps = deps(vec![with_total(title(10, "Airing", None), 24)]).await;
    bell(&deps.pool, 10, "Airing").await;
    watched(&deps.pool, 10, &[1.0]).await;
    assert!(collect(&deps).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_finished_show_counts_its_total_as_aired() {
    let deps = deps_with_finished(vec![with_total(title(10, "Done", None), 12)], vec![10]).await;
    bell(&deps.pool, 10, "Done").await;
    watched(&deps.pool, 10, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0]).await;
    let list = collect(&deps).await.unwrap();
    assert_eq!(pairs(&list), vec![(10, 11, false), (10, 12, false)]);
}

#[tokio::test]
async fn a_finished_title_is_looked_up_once_not_twice() {
    english_ui();
    let pool = db::init_db_in_memory().await.unwrap();
    let fake = Arc::new(Fake(vec![with_total(title(10, "Done", None), 12), with_total(title(11, "Airing", None), 24)], vec![10], Default::default()));
    let deps = Deps { state: Arc::new(anix_lib::state::AppState::new(pool.clone())), pool, lookup: fake.clone(), providers: None };
    bell(&deps.pool, 10, "Done").await;
    bell(&deps.pool, 11, "Airing").await;
    watched(&deps.pool, 10, &[11.0]).await;

    let list = collect(&deps).await.unwrap();

    assert_eq!(pairs(&list), vec![(10, 12, false)]);
    assert_eq!(fake.2.load(std::sync::atomic::Ordering::SeqCst), 2, "one catalogue request per title");
}
