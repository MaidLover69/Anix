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
