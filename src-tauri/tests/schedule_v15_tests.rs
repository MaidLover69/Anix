//! A week with more than 500 airings is read completely.

mod account_support;

use account_support::FakeServer;
use anix_lib::clients::anilist::AniListClient;
use serde_json::json;

const PAGES: i64 = 15;

fn page_body(request: &account_support::Recorded) -> String {
    let page = request.json()["variables"]["page"].as_i64().unwrap_or(1);
    let entries: Vec<_> = (0..50)
        .map(|i| {
            let id = page * 100 + i;
            json!({ "id": id, "airingAt": 1_000 + id, "episode": 1, "media": { "id": id, "title": { "romaji": "Show" } } })
        })
        .collect();
    json!({ "data": { "Page": { "pageInfo": { "hasNextPage": page < PAGES }, "airingSchedules": entries } } }).to_string()
}

#[tokio::test]
async fn a_schedule_window_longer_than_ten_pages_is_read_completely() {
    // Arrange: 15 pages of 50 airings
    let server = FakeServer::start(|request| (200, page_body(request)));
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let anilist = AniListClient::with_base_url(client, &format!("{}/graphql", server.base));
    // Act
    let entries = anilist.fetch_airing_schedule(0, 100_000).await.unwrap();
    // Assert
    assert_eq!(entries.len(), (PAGES * 50) as usize);
}

#[tokio::test]
async fn the_schedule_is_asked_in_airing_order() {
    let server = FakeServer::start(|request| (200, page_body(request)));
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let anilist = AniListClient::with_base_url(client, &format!("{}/graphql", server.base));
    anilist.fetch_airing_schedule(0, 100_000).await.unwrap();
    let first = &server.requests()[0];
    assert!(first.body.contains("sort: TIME"), "a cut-off week must lose its last airings, not random ones");
}

// ---- a long week cannot fail the whole schedule call ------------------------------------------

use anix_lib::catalogue::{Catalogue, Endpoints};
use anix_lib::clients::app_settings::CatalogueSource;
use std::time::{Duration, Instant};

fn catalogue_on(server: &FakeServer, limit: Duration) -> Catalogue {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let urls = Endpoints { anilist: format!("{}/graphql", server.base), ..Endpoints::default() };
    Catalogue::with_endpoints(client, None, urls, Some(CatalogueSource::AniList))
        .with_timeout(limit)
        .with_schedule_limit(limit)
}

#[tokio::test]
async fn a_week_whose_pages_arrive_slowly_returns_what_it_has_marked_partial() {
    // Arrange: every page takes 300 ms and there is always a next one; the call may take 1.5 s.
    let server = FakeServer::start(|request| {
        std::thread::sleep(Duration::from_millis(300));
        (200, page_body(request))
    });
    let catalogue = catalogue_on(&server, Duration::from_millis(1500));
    let started = Instant::now();
    // Act
    let served = catalogue.schedule(0, 100_000, false).await.expect("a slow week is not an error");
    // Assert: the pages read so far are returned, flagged so they are not kept as the whole week.
    assert!(served.partial);
    assert!(started.elapsed() < Duration::from_millis(1500), "{:?}", started.elapsed());
    assert!(served.value.len() >= 100 && served.value.len() < (PAGES * 50) as usize, "{}", served.value.len());
}

#[tokio::test]
async fn a_week_read_in_time_is_not_marked_partial() {
    let server = FakeServer::start(|request| (200, page_body(request)));
    let catalogue = catalogue_on(&server, Duration::from_secs(15));
    let served = catalogue.schedule(0, 100_000, false).await.unwrap();
    assert!(!served.partial);
    assert_eq!(served.value.len(), (PAGES * 50) as usize);
}

#[tokio::test]
async fn a_week_cut_off_at_the_page_limit_is_marked_partial() {
    // Arrange: every page says another one follows, so the read stops at the page limit.
    let server = FakeServer::start(|request| {
        let body = page_body(request).replace("\"hasNextPage\":false", "\"hasNextPage\":true");
        (200, body)
    });
    let catalogue = catalogue_on(&server, Duration::from_secs(15));
    // Act
    let served = catalogue.schedule(0, 100_000, false).await.unwrap();
    // Assert: the airings read are kept for this call but not stored as the whole week.
    assert!(served.partial);
    assert_eq!(served.value.len(), 20 * 50);
}

#[tokio::test]
async fn only_a_whole_week_is_cached_and_saved_for_offline_use() {
    use anix_lib::commands::schedule::keep_schedule;
    use anix_lib::{db, offline};
    // Arrange: one week cut off at the page limit, one read completely.
    let cut = FakeServer::start(|request| (200, page_body(request).replace("\"hasNextPage\":false", "\"hasNextPage\":true")));
    let whole = FakeServer::start(|request| (200, page_body(request)));
    let partial = catalogue_on(&cut, Duration::from_secs(15)).schedule(0, 100_000, false).await.unwrap();
    let complete = catalogue_on(&whole, Duration::from_secs(15)).schedule(0, 200_000, false).await.unwrap();
    let pool = db::init_db_in_memory().await.unwrap();
    // Act
    keep_schedule(&pool, 0, 100_000, &partial, false).await;
    keep_schedule(&pool, 0, 200_000, &complete, false).await;
    // Assert
    assert!(db::get_cached_schedule(&pool, 0, 100_000, false).await.unwrap().is_none());
    assert!(offline::load(&pool, offline::Kind::Schedule, "0-100000").await.unwrap().is_none());
    assert!(db::get_cached_schedule(&pool, 0, 200_000, false).await.unwrap().is_some());
    assert!(offline::load(&pool, offline::Kind::Schedule, "0-200000").await.unwrap().is_some());
}

#[test]
fn saved_schedules_are_served_only_under_the_hide_adult_setting_they_were_made_with() {
    use anix_lib::commands::schedule::{offline_key, saved_for_setting};
    let saved = vec![
        (offline_key(0, 10, false), json!([]), 1),
        (offline_key(0, 10, true), json!([]), 2),
    ];
    let shown = saved_for_setting(saved.clone(), false);
    let hidden = saved_for_setting(saved, true);
    assert_eq!(shown.iter().map(|s| s.2).collect::<Vec<_>>(), vec![1]);
    assert_eq!(hidden.iter().map(|s| s.2).collect::<Vec<_>>(), vec![2]);
    assert_eq!(offline_key(0, 10, false), "0-10");
}

#[tokio::test]
async fn a_schedule_kept_under_hide_adult_is_cached_and_saved_under_that_setting() {
    use anix_lib::commands::schedule::{keep_schedule, offline_key};
    use anix_lib::{db, offline};
    let whole = FakeServer::start(|request| (200, page_body(request)));
    let served = catalogue_on(&whole, Duration::from_secs(15)).schedule(0, 100_000, true).await.unwrap();
    let pool = db::init_db_in_memory().await.unwrap();
    keep_schedule(&pool, 0, 100_000, &served, true).await;
    assert!(db::get_cached_schedule(&pool, 0, 100_000, true).await.unwrap().is_some());
    assert!(db::get_cached_schedule(&pool, 0, 100_000, false).await.unwrap().is_none());
    assert!(offline::load(&pool, offline::Kind::Schedule, &offline_key(0, 100_000, true)).await.unwrap().is_some());
    assert!(offline::load(&pool, offline::Kind::Schedule, &offline_key(0, 100_000, false)).await.unwrap().is_none());
}
