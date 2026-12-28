//! What a watched episode sends to AniList and MyAnimeList, the queue that holds it until it
//! can be sent, and editing a list entry by hand. The two services are a loopback server.

mod account_support;

use anix_lib::accounts;

use accounts::oauth::Service;
use accounts::session::Notice;
use accounts::store::{ComickTokenSet, Profile};
use accounts::sync::{
    self, anilist_status_from_mal, ComickMirror, mal_status, plan_progress_update, whole_episode, MalMirror,
    PendingKind, ProgressUpdate, SkipReason, MAX_ATTEMPTS,
};
use account_support::{closed_address, far_future, FakeServer, Recorded, World};
use anix_lib::clients::anilist::ListEntryState;
use anix_lib::db;
use anix_lib::error::AppError;
use anix_lib::models::HistoryEntry;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

// ---- A small AniList + MyAnimeList ----------------------------------------------------------

#[derive(Clone)]
struct Anime {
    id_mal: Option<i32>,
    episodes: Option<i32>,
    status: &'static str,
    /// The viewer's AniList entry: (status, progress).
    anilist_entry: Option<(String, i32)>,
    /// The viewer's MAL entry: (status, watched, rewatching).
    mal_entry: Option<(String, i32, bool)>,
}

impl Anime {
    fn new(id_mal: Option<i32>, episodes: Option<i32>, status: &'static str) -> Self {
        Self { id_mal, episodes, status, anilist_entry: None, mal_entry: None }
    }

    fn on_anilist(mut self, status: &str, progress: i32) -> Self {
        self.anilist_entry = Some((status.to_string(), progress));
        self
    }

    fn on_mal(mut self, status: &str, watched: i32) -> Self {
        self.mal_entry = Some((status.to_string(), watched, false));
        self
    }
}

#[derive(Default)]
struct Remote {
    /// Keyed by AniList id.
    anime: HashMap<i32, Anime>,
    /// Status every request is answered with instead, while set.
    broken: Option<u16>,
    /// The same for MyAnimeList requests only.
    mal_broken: Option<u16>,
    /// The body sent with `broken` instead of the default one.
    broken_body: Option<String>,
    /// One AniList id whose list saves are answered with this status.
    broken_for: Option<(i32, u16)>,
    /// Comick writes received: (path, body). Comick writes go to the "show-hid" title.
    comick_puts: Vec<(String, Value)>,
    /// Status every Comick library write is answered with instead, while set.
    comick_broken: Option<u16>,
    /// AniList answers the anime lookups (not the list writes) with a server error while set.
    lookup_broken: Option<u16>,
    /// Comick library writes for this title only are answered with this status.
    comick_broken_for: Vec<(String, u16)>,
}

type Shared = Arc<Mutex<Remote>>;

fn respond(remote: &Shared, request: &Recorded) -> (u16, String) {
    let mut remote = remote.lock().unwrap();
    if let Some(status) = remote.broken {
        let body = remote.broken_body.clone();
        return (status, body.unwrap_or_else(|| r#"{"errors":[{"message":"broken","status":500}],"error":"broken"}"#.to_string()));
    }

    if request.url == "/graphql" {
        let body = request.json();
        let query = body["query"].as_str().unwrap_or_default();
        let variables = &body["variables"];
        let signed_in = request.authorization.is_some();

        if query.contains("SaveMediaListEntry") {
            if !signed_in {
                return (400, r#"{"errors":[{"message":"Invalid token","status":400}],"data":null}"#.to_string());
            }
            let id = variables["mediaId"].as_i64().unwrap_or(0) as i32;
            if let Some((_, status)) = remote.broken_for.filter(|(broken, _)| *broken == id) {
                return (status, r#"{"errors":[{"message":"broken","status":500}],"data":null}"#.to_string());
            }
            let Some(anime) = remote.anime.get_mut(&id) else {
                return (404, r#"{"errors":[{"message":"Not Found.","status":404}],"data":{"SaveMediaListEntry":null}}"#.to_string());
            };
            let (mut status, mut progress) = anime.anilist_entry.clone().unwrap_or(("CURRENT".to_string(), 0));
            if let Some(new_status) = variables["status"].as_str() {
                status = new_status.to_string();
            }
            if let Some(new_progress) = variables["progress"].as_i64() {
                progress = new_progress as i32;
            }
            anime.anilist_entry = Some((status.clone(), progress));
            return (
                200,
                json!({ "data": { "SaveMediaListEntry": { "id": 1, "mediaId": id, "status": status, "progress": progress, "score": 0 } } })
                    .to_string(),
            );
        }

        if query.contains("MediaListCollection") {
            let entries: Vec<Value> = remote
                .anime
                .iter()
                .filter_map(|(id, anime)| anime.anilist_entry.as_ref().map(|(status, progress)| (id, status, progress)))
                .map(|(id, status, progress)| json!({ "id": id + 10_000, "mediaId": id, "status": status, "progress": progress, "score": 0, "media": { "id": id } }))
                .collect();
            return (200, json!({ "data": { "MediaListCollection": { "lists": [{ "name": "all", "entries": entries }] } } }).to_string());
        }

        if let Some(status) = remote.lookup_broken {
            let message = if status == 403 { "The AniList API has been temporarily disabled" } else { "broken" };
            return (status, json!({ "errors": [{ "message": message, "status": status }], "data": null }).to_string());
        }
        let id = variables["id"].as_i64().unwrap_or(0) as i32;
        return match remote.anime.get(&id) {
            None => (404, r#"{"errors":[{"message":"Not Found.","status":404}],"data":{"Media":null}}"#.to_string()),
            Some(anime) => {
                let entry = match (&anime.anilist_entry, signed_in) {
                    (Some((status, progress)), true) => json!({ "id": 1, "status": status, "progress": progress }),
                    _ => Value::Null,
                };
                (
                    200,
                    json!({ "data": { "Media": {
                        "idMal": anime.id_mal,
                        "episodes": anime.episodes,
                        "status": anime.status,
                        "mediaListEntry": entry,
                    } } })
                    .to_string(),
                )
            }
        };
    }

    if request.url.starts_with("/comick/v1/titles") {
        let hit = json!({ "hid": "show-hid", "title": "Show",
            "external_ids": { "anilist": "100", "myanimelist": "5100", "mangabaka": null, "mangaupdates": null } });
        return (200, json!({ "data": [hit] }).to_string());
    }
    if let Some(hid) = request.url.strip_prefix("/comick/v1/me/library/") {
        if request.method == "PUT" {
            remote.comick_puts.push((request.url.clone(), request.json()));
            if let Some((_, status)) = remote.comick_broken_for.iter().find(|(broken, _)| broken == hid).cloned() {
                return (status, r#"{"error":"broken"}"#.to_string());
            }
            if let Some(status) = remote.comick_broken {
                return (status, r#"{"error":"broken"}"#.to_string());
            }
            // Comick refuses to add a title without a status (no title is in the library here).
            if request.json().get("status").is_none() {
                return (422, r#"{"error":"status is required"}"#.to_string());
            }
            let body = json!({ "data": { "hid": hid, "title": "Show", "status": 1 } });
            return (200, body.to_string());
        }
        return (404, r#"{"error":"not_found"}"#.to_string());
    }

    if let Some(rest) = request.url.strip_prefix("/v2/anime/") {
        if let Some(status) = remote.mal_broken {
            return (status, r#"{"error":"broken","message":"MAL is down"}"#.to_string());
        }
        let mal_id: i32 = rest
            .split(['/', '?'])
            .next()
            .and_then(|id| id.parse().ok())
            .unwrap_or(0);
        let Some(anime) = remote.anime.values_mut().find(|anime| anime.id_mal == Some(mal_id)) else {
            return (404, r#"{"error":"not_found"}"#.to_string());
        };
        let entry_json = |entry: &(String, i32, bool)| {
            json!({ "status": entry.0, "num_episodes_watched": entry.1, "is_rewatching": entry.2, "score": 0 })
        };

        if request.method == "PUT" && rest.contains("/my_list_status") {
            let mut entry = anime.mal_entry.clone().unwrap_or(("watching".to_string(), 0, false));
            if let Some(status) = request.form("status") {
                entry.0 = status;
            }
            if let Some(watched) = request.form("num_watched_episodes") {
                entry.1 = watched.parse().unwrap_or(0);
            }
            anime.mal_entry = Some(entry.clone());
            return (200, entry_json(&entry).to_string());
        }
        if request.method == "GET" {
            let mut body = json!({ "id": mal_id, "title": "x" });
            if let Some(entry) = &anime.mal_entry {
                body["my_list_status"] = entry_json(entry);
            }
            return (200, body.to_string());
        }
    }

    (404, r#"{"error":"not_found"}"#.to_string())
}

fn remote_with(anime: Vec<(i32, Anime)>) -> (Shared, FakeServer) {
    let shared: Shared = Arc::new(Mutex::new(Remote { anime: anime.into_iter().collect(), ..Default::default() }));
    let for_server = Arc::clone(&shared);
    let server = FakeServer::start(move |request| respond(&for_server, request));
    (shared, server)
}

fn anilist_entry(remote: &Shared, id: i32) -> Option<(String, i32)> {
    remote.lock().unwrap().anime[&id].anilist_entry.clone()
}

fn mal_entry(remote: &Shared, id: i32) -> Option<(String, i32)> {
    remote.lock().unwrap().anime[&id].mal_entry.clone().map(|(status, watched, _)| (status, watched))
}

fn connect_comick(world: &World) {
    let tokens = ComickTokenSet {
        access_token: "ck-access",
        refresh_token: Some("ck-refresh"),
        expires_at: far_future(),
        scope: Some("library:read library:write offline_access"),
    };
    world.store.save_comick(&tokens, "1234-uuid", "Reader", None).unwrap();
}

fn comick_puts(remote: &Shared) -> Vec<(String, Value)> {
    remote.lock().unwrap().comick_puts.clone()
}

fn some(status: &str, progress: i32) -> Option<(String, i32)> {
    Some((status.to_string(), progress))
}

fn profile() -> Profile {
    Profile { id: 42, name: "viewer".to_string(), avatar_url: None }
}

fn connect_anilist(world: &World) {
    world.store.save_anilist("ani-token", Some(far_future()), &profile()).unwrap();
}

fn connect_mal(world: &World) {
    world.store.save_mal("mal-access", "mal-refresh", far_future(), &profile()).unwrap();
}

fn mutations(server: &FakeServer) -> Vec<Value> {
    server
        .requests_to("/graphql")
        .iter()
        .map(Recorded::json)
        .filter(|body| body["query"].as_str().unwrap_or_default().contains("SaveMediaListEntry"))
        .map(|body| body["variables"].clone())
        .collect()
}

fn mal_updates(server: &FakeServer) -> Vec<Recorded> {
    server.requests().into_iter().filter(|r| r.method == "PUT").collect()
}

async fn queued(world: &World, service: Service) -> Vec<(i32, PendingKind, i32, i64)> {
    sync::pending(&world.pool, service)
        .await
        .unwrap()
        .into_iter()
        .map(|item| (item.anilist_id, item.kind, item.progress, item.attempts))
        .collect()
}

// ---- What to send -------------------------------------------------------------------------

#[test]
fn test_account_only_whole_episodes_are_list_progress() {
    assert_eq!(whole_episode(1.0), Some(1));
    assert_eq!(whole_episode(1070.0), Some(1070));
    for not_progress in [0.0, 0.5, 5.5, 12.01, -1.0, f64::NAN, f64::INFINITY, 1e12] {
        assert_eq!(whole_episode(not_progress), None, "{}", not_progress);
    }
}

fn entry(status: &str, progress: i32) -> ListEntryState {
    ListEntryState { status: status.to_string(), progress }
}

#[test]
fn test_account_plan_never_lowers_progress() {
    for (current, watched) in [(5, 5), (5, 4), (12, 1)] {
        assert_eq!(
            plan_progress_update(Some(&entry("CURRENT", current)), watched, Some(24), true),
            Err(SkipReason::AlreadyAtOrAhead)
        );
    }
    assert_eq!(
        plan_progress_update(Some(&entry("CURRENT", 5)), 6, Some(24), true),
        Ok(ProgressUpdate { progress: 6, status: None })
    );
    // A completed entry is not reopened by watching an episode again.
    assert_eq!(
        plan_progress_update(Some(&entry("COMPLETED", 12)), 3, Some(12), true),
        Err(SkipReason::RemoteCompleted)
    );
    assert_eq!(
        plan_progress_update(Some(&entry("COMPLETED", 0)), 3, Some(12), true),
        Err(SkipReason::RemoteCompleted)
    );
    for invalid in [0, -3] {
        assert_eq!(plan_progress_update(None, invalid, Some(12), true), Err(SkipReason::InvalidProgress));
    }
}

#[test]
fn test_account_plan_status_transitions() {
    let plan = |current: Option<ListEntryState>, watched| {
        plan_progress_update(current.as_ref(), watched, Some(12), true).map(|update| update.status)
    };
    // Not on the list yet, or only planned: now being watched.
    assert_eq!(plan(None, 1), Ok(Some("CURRENT")));
    assert_eq!(plan(Some(entry("PLANNING", 0)), 1), Ok(Some("CURRENT")));
    // Already watching: only the progress moves.
    assert_eq!(plan(Some(entry("CURRENT", 3)), 4), Ok(None));
    // Statuses the user chose are kept, mid-show and at the end.
    for kept in ["REPEATING", "PAUSED", "DROPPED"] {
        assert_eq!(plan(Some(entry(kept, 3)), 4), Ok(None), "{}", kept);
        assert_eq!(plan(Some(entry(kept, 3)), 12), Ok(None), "{}", kept);
    }
}

#[test]
fn test_account_plan_completes_on_the_final_episode_of_a_finished_show() {
    let done = Ok(ProgressUpdate { progress: 12, status: Some("COMPLETED") });
    assert_eq!(plan_progress_update(Some(&entry("CURRENT", 11)), 12, Some(12), true), done);
    assert_eq!(plan_progress_update(Some(&entry("PLANNING", 0)), 12, Some(12), true), done);
    assert_eq!(plan_progress_update(None, 12, Some(12), true), done);

    // Still airing: the last listed episode does not complete it.
    assert_eq!(
        plan_progress_update(Some(&entry("CURRENT", 11)), 12, Some(12), false),
        Ok(ProgressUpdate { progress: 12, status: None })
    );
    assert_eq!(
        plan_progress_update(None, 12, Some(12), false),
        Ok(ProgressUpdate { progress: 12, status: Some("CURRENT") })
    );
    // Episode count unknown: never completed, never clamped.
    for unknown in [None, Some(0)] {
        assert_eq!(
            plan_progress_update(Some(&entry("CURRENT", 11)), 500, unknown, true),
            Ok(ProgressUpdate { progress: 500, status: None })
        );
    }
}

#[test]
fn test_account_episode_numbers_above_the_known_total_change_nothing() {
    // Absolute numbering or a wrongly matched file: neither clamped to the total nor COMPLETED.
    let cases = [
        (Some(entry("CURRENT", 11)), 13, 12),
        (Some(entry("CURRENT", 3)), 60, 24),
        (Some(entry("PLANNING", 0)), 25, 24),
        (None, 60, 24),
    ];
    for (current, watched, total) in cases {
        assert_eq!(
            plan_progress_update(current.as_ref(), watched, Some(total), true),
            Err(SkipReason::InvalidProgress),
            "{:?} {} of {}",
            current,
            watched,
            total
        );
    }
    assert_eq!(plan_progress_update(None, 60, Some(24), false), Err(SkipReason::InvalidProgress));
    // The total itself still completes a finished show.
    assert_eq!(
        plan_progress_update(Some(&entry("CURRENT", 23)), 24, Some(24), true),
        Ok(ProgressUpdate { progress: 24, status: Some("COMPLETED") })
    );
}

#[test]
fn test_account_only_real_refusals_count_toward_dropping_a_push() {
    let network = |m: &str| AppError::Network(m.to_string());
    for refused in [
        network("AniList HTTP 400: Validation error"),
        network("AniList HTTP 404"),
        network("MyAnimeList HTTP 422: bad value"),
        network("Comick HTTP 404: title not found"),
        network("AniList HTTP 401"),
        AppError::Parse("Anime with ID 5 not found".to_string()),
        AppError::Parse("MyAnimeList rejected the request (HTTP 422)".to_string()),
        AppError::Other("MyAnimeList did not take the update".to_string()),
    ] {
        assert!(sync::is_refusal(&refused), "{}", refused);
    }
    for passing in [
        network("graphql.anilist.co timed out"),
        network("graphql.anilist.co: connection reset by peer"),
        network("AniList HTTP 403: The AniList API has been temporarily disabled due to severe stability issues."),
        network("AniList HTTP 500: Internal Server Error"),
        network("MyAnimeList HTTP 503"),
        network("Comick HTTP 502"),
        network("AniList HTTP 408"),
        network("AniList HTTP 429"),
        // A Cloudflare block page or an ISP in the way, not an answer about this push.
        network("AniList HTTP 403"),
        network("AniList HTTP 403: Forbidden"),
        // A body cut off mid-read, or a captive portal's page sent with HTTP 200.
        AppError::Parse("graphql.anilist.co: error decoding response body".to_string()),
        AppError::Parse("AniList sent invalid JSON".to_string()),
        AppError::Unreachable("graphql.anilist.co: dns error".to_string()),
        AppError::RateLimited { retry_after_s: 60 },
        AppError::AuthRequired,
        AppError::Database("database is locked".to_string()),
    ] {
        assert!(!sync::is_refusal(&passing), "{}", passing);
    }
}

#[test]
fn test_account_status_vocabularies() {
    let pairs = [
        ("CURRENT", "watching"),
        ("COMPLETED", "completed"),
        ("PAUSED", "on_hold"),
        ("DROPPED", "dropped"),
        ("PLANNING", "plan_to_watch"),
    ];
    for (anilist, mal) in pairs {
        assert_eq!(mal_status(anilist), mal);
        assert_eq!(anilist_status_from_mal(Some(mal), false), anilist);
    }
    assert_eq!(mal_status("REPEATING"), "watching");
    assert_eq!(anilist_status_from_mal(Some("completed"), true), "REPEATING");
    assert_eq!(anilist_status_from_mal(None, false), "PLANNING");
}

// ---- The queue ----------------------------------------------------------------------------

#[tokio::test]
async fn test_account_queue_keeps_the_latest_episode_per_anime() {
    let world = World::new("http://127.0.0.1:9").await;
    assert!(queued(&world, Service::AniList).await.is_empty());

    assert!(sync::queue_watched_episode(&world.pool, 100, 3.0).await.unwrap());
    assert!(sync::queue_watched_episode(&world.pool, 100, 5.0).await.unwrap());
    // An earlier episode watched afterwards does not replace the later one.
    assert!(sync::queue_watched_episode(&world.pool, 100, 4.0).await.unwrap());
    assert!(sync::queue_watched_episode(&world.pool, 200, 1.0).await.unwrap());
    // Not list progress: nothing is queued.
    assert!(!sync::queue_watched_episode(&world.pool, 100, 5.5).await.unwrap());
    assert!(!sync::queue_watched_episode(&world.pool, 100, 0.0).await.unwrap());
    assert!(!sync::queue_watched_episode(&world.pool, 0, 1.0).await.unwrap());

    // Every service this build can sign in to gets it, connected or not.
    for service in Service::ALL.into_iter().filter(|service| service.available()) {
        let mut rows = queued(&world, service).await;
        rows.sort_by_key(|row| row.0);
        assert_eq!(
            rows,
            vec![(100, PendingKind::Progress, 5, 0), (200, PendingKind::Progress, 1, 0)],
            "{:?}",
            service
        );
    }
}

#[tokio::test]
async fn test_account_watchlist_additions_are_queued_for_connected_services_only() {
    let world = World::new("http://127.0.0.1:9").await;
    assert!(!sync::queue_watchlist_addition(&world.ctx(), 100).await.unwrap());
    assert!(queued(&world, Service::AniList).await.is_empty());

    connect_mal(&world);
    assert!(sync::queue_watchlist_addition(&world.ctx(), 100).await.unwrap());
    assert!(sync::queue_watchlist_addition(&world.ctx(), 100).await.unwrap());
    assert!(queued(&world, Service::AniList).await.is_empty());
    assert_eq!(queued(&world, Service::Mal).await, vec![(100, PendingKind::Planning, 0, 0)]);

    // Taking it off the watchlist before it was pushed forgets the addition, not the progress.
    sync::queue_watched_episode(&world.pool, 100, 2.0).await.unwrap();
    sync::cancel_watchlist_addition(&world.pool, 100).await.unwrap();
    assert_eq!(queued(&world, Service::Mal).await, vec![(100, PendingKind::Progress, 2, 0)]);
}

#[tokio::test]
async fn test_account_save_watch_progress_reports_the_moment_an_episode_is_watched() {
    let world = World::new("http://127.0.0.1:9").await;
    let at = |position_ms: i64, duration_ms: i64| HistoryEntry {
        anilist_id: 100,
        title: "Show".to_string(),
        episode_number: 3.0,
        provider: "auto".to_string(),
        category: "sub".to_string(),
        position_ms,
        duration_ms,
        updated_at: db::current_unix_millis(),
        ..Default::default()
    };

    assert!(!sync::save_watch_progress(&world.pool, &at(60_000, 1_440_000)).await.unwrap());
    assert!(!sync::save_watch_progress(&world.pool, &at(1_200_000, 1_440_000)).await.unwrap());
    // Duration not known yet: never "watched".
    assert!(!sync::save_watch_progress(&world.pool, &at(1_400_000, 0)).await.unwrap());
    // 85%: this save is the one.
    assert!(sync::save_watch_progress(&world.pool, &at(1_224_000, 1_440_000)).await.unwrap());
    assert_eq!(db::get_watched_episodes(&world.pool, 100).await.unwrap(), vec![3.0]);
    // Later saves of the same episode, and a replay from the start, are not.
    assert!(!sync::save_watch_progress(&world.pool, &at(1_400_000, 1_440_000)).await.unwrap());
    assert!(!sync::save_watch_progress(&world.pool, &at(5_000, 1_440_000)).await.unwrap());
    assert!(!sync::save_watch_progress(&world.pool, &at(1_300_000, 1_440_000)).await.unwrap());

    // Another episode has its own moment.
    let mut next = at(1_440_000, 1_440_000);
    next.episode_number = 4.0;
    assert!(sync::save_watch_progress(&world.pool, &next).await.unwrap());
}

// ---- Pushing ------------------------------------------------------------------------------

#[tokio::test]
async fn test_account_watched_episode_updates_both_lists() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(24), "FINISHED"))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_mal(&world);

    sync::queue_watched_episode(&world.pool, 100, 3.0).await.unwrap();
    let report = sync::drain(&world.ctx()).await;
    assert_eq!((report.updated, report.skipped, report.failed), (2, 0, 0));

    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 3));
    assert_eq!(mutations(&server), vec![json!({ "mediaId": 100, "status": "CURRENT", "progress": 3 })]);
    assert!(server.requests_to("/graphql").iter().all(|r| r.authorization.as_deref() == Some("Bearer ani-token")));

    assert_eq!(mal_entry(&remote, 100), some("watching", 3));
    let update = &mal_updates(&server)[0];
    assert_eq!(update.url, "/v2/anime/5100/my_list_status");
    assert_eq!(update.authorization.as_deref(), Some("Bearer mal-access"));
    assert_eq!(update.form("num_watched_episodes").as_deref(), Some("3"));
    assert_eq!(update.form("status").as_deref(), Some("watching"));
    // The MAL id came from the AniList record that was already fetched: one lookup, one save.
    assert_eq!(server.requests_to("/graphql").len(), 2);

    assert!(queued(&world, Service::AniList).await.is_empty());
    assert!(queued(&world, Service::Mal).await.is_empty());
    assert_eq!(
        world.recorder.notices(),
        vec![
            Notice::Synced { service: Service::AniList, anilist_id: 100 },
            Notice::Synced { service: Service::Mal, anilist_id: 100 },
        ]
    );

    // The next episode only moves the progress.
    sync::queue_watched_episode(&world.pool, 100, 4.0).await.unwrap();
    sync::drain(&world.ctx()).await;
    assert_eq!(mutations(&server).last().unwrap(), &json!({ "mediaId": 100, "progress": 4 }));
    let update = mal_updates(&server).pop().unwrap();
    assert_eq!(update.form("num_watched_episodes").as_deref(), Some("4"));
    assert_eq!(update.form("status"), None);
}

#[tokio::test]
async fn test_account_remote_progress_is_never_lowered() {
    let (remote, server) = remote_with(vec![
        (100, Anime::new(Some(5100), Some(24), "FINISHED").on_anilist("CURRENT", 10).on_mal("watching", 12)),
        (200, Anime::new(Some(5200), Some(12), "FINISHED").on_anilist("COMPLETED", 12).on_mal("completed", 12)),
    ]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_mal(&world);

    sync::queue_watched_episode(&world.pool, 100, 4.0).await.unwrap();
    sync::queue_watched_episode(&world.pool, 200, 2.0).await.unwrap();
    let report = sync::drain(&world.ctx()).await;
    assert_eq!((report.updated, report.skipped, report.failed), (0, 4, 0));

    assert!(mutations(&server).is_empty());
    assert!(mal_updates(&server).is_empty());
    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 10));
    assert_eq!(mal_entry(&remote, 100), some("watching", 12));
    assert_eq!(anilist_entry(&remote, 200), some("COMPLETED", 12));
    // Decided: nothing stays queued, nothing is announced.
    assert!(queued(&world, Service::AniList).await.is_empty());
    assert!(queued(&world, Service::Mal).await.is_empty());
    assert!(world.recorder.notices().is_empty());

    // Each list is judged on its own: AniList is behind episode 11, MAL is not.
    sync::queue_watched_episode(&world.pool, 100, 11.0).await.unwrap();
    sync::drain(&world.ctx()).await;
    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 11));
    assert_eq!(mal_entry(&remote, 100), some("watching", 12));
}

#[tokio::test]
async fn test_account_final_episode_completes_and_chosen_statuses_stay() {
    let (remote, server) = remote_with(vec![
        (100, Anime::new(Some(5100), Some(12), "FINISHED").on_anilist("CURRENT", 11).on_mal("plan_to_watch", 0)),
        (200, Anime::new(Some(5200), Some(12), "RELEASING").on_anilist("CURRENT", 11)),
        (300, Anime::new(Some(5300), Some(12), "FINISHED").on_anilist("REPEATING", 3).on_mal("on_hold", 3)),
    ]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_mal(&world);

    for id in [100, 200, 300] {
        sync::queue_watched_episode(&world.pool, id, 12.0).await.unwrap();
    }
    sync::drain(&world.ctx()).await;

    assert_eq!(anilist_entry(&remote, 100), some("COMPLETED", 12));
    assert_eq!(mal_entry(&remote, 100), some("completed", 12));
    // Still airing: watching the last listed episode keeps it current.
    assert_eq!(anilist_entry(&remote, 200), some("CURRENT", 12));
    assert_eq!(mal_entry(&remote, 200), some("watching", 12));
    // A rewatch and a paused entry keep their status; the progress still moves.
    assert_eq!(anilist_entry(&remote, 300), some("REPEATING", 12));
    assert_eq!(mal_entry(&remote, 300), some("on_hold", 12));

    let sent = mutations(&server);
    assert!(sent.contains(&json!({ "mediaId": 100, "status": "COMPLETED", "progress": 12 })));
    assert!(sent.contains(&json!({ "mediaId": 300, "progress": 12 })));
}

#[tokio::test]
async fn test_account_anime_without_mal_id_or_unknown_to_anilist_is_skipped() {
    let (remote, server) = remote_with(vec![(100, Anime::new(None, Some(12), "FINISHED"))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_mal(&world);

    sync::queue_watched_episode(&world.pool, 100, 1.0).await.unwrap();
    sync::queue_watched_episode(&world.pool, 999, 1.0).await.unwrap();
    let report = sync::drain(&world.ctx()).await;
    assert_eq!((report.updated, report.skipped, report.failed), (1, 3, 0));

    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 1));
    assert!(server.requests_to("/v2/").is_empty());
    assert!(queued(&world, Service::AniList).await.is_empty());
    assert!(queued(&world, Service::Mal).await.is_empty());
}

#[tokio::test]
async fn test_account_only_mal_connected_looks_the_anime_up_without_a_token() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(12), "FINISHED").on_anilist("CURRENT", 9))]);
    let world = World::new(&server.base).await;
    connect_mal(&world);

    sync::queue_watched_episode(&world.pool, 100, 2.0).await.unwrap();
    let report = sync::drain(&world.ctx()).await;
    assert_eq!((report.updated, report.failed), (1, 0));

    assert_eq!(mal_entry(&remote, 100), some("watching", 2));
    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 9));
    let lookups = server.requests_to("/graphql");
    assert_eq!(lookups.len(), 1);
    assert_eq!(lookups[0].authorization, None);
    // AniList is not connected: its copy waits for a sign-in.
    assert_eq!(queued(&world, Service::AniList).await, vec![(100, PendingKind::Progress, 2, 0)]);
    assert!(queued(&world, Service::Mal).await.is_empty());
}

#[tokio::test]
async fn test_account_progress_made_signed_out_or_offline_is_pushed_later() {
    let (remote, server) = remote_with(vec![
        (100, Anime::new(Some(5100), Some(24), "FINISHED")),
        (200, Anime::new(Some(5200), Some(24), "FINISHED")),
    ]);

    // Signed out: queued, nothing sent.
    let world = World::new(&server.base).await;
    sync::queue_watched_episode(&world.pool, 100, 1.0).await.unwrap();
    sync::queue_watched_episode(&world.pool, 100, 2.0).await.unwrap();
    let report = sync::drain(&world.ctx()).await;
    assert_eq!(report, sync::DrainReport::default());
    assert!(server.requests().is_empty());
    assert_eq!(queued(&world, Service::AniList).await.len(), 1);

    // Signed in: the next drain (run after a login and at startup) sends the latest episode.
    connect_anilist(&world);
    sync::drain(&world.ctx()).await;
    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 2));
    assert!(queued(&world, Service::AniList).await.is_empty());
    assert_eq!(queued(&world, Service::Mal).await, vec![(100, PendingKind::Progress, 2, 0)]);

    // Offline: the push fails, stays queued and is not counted as a refusal.
    let offline = World::new(&closed_address()).await;
    connect_anilist(&offline);
    connect_mal(&offline);
    sync::queue_watched_episode(&offline.pool, 200, 7.0).await.unwrap();
    for _ in 0..3 {
        let report = sync::drain(&offline.ctx()).await;
        assert_eq!((report.updated, report.failed), (0, 2));
    }
    assert_eq!(queued(&offline, Service::AniList).await, vec![(200, PendingKind::Progress, 7, 0)]);
    assert_eq!(queued(&offline, Service::Mal).await, vec![(200, PendingKind::Progress, 7, 0)]);
    assert!(offline.store.is_connected(Service::AniList) && offline.store.is_connected(Service::Mal));
    assert!(offline.recorder.notices().is_empty());
}

#[tokio::test]
async fn test_account_refused_pushes_are_retried_then_dropped() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(24), "FINISHED"))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    sync::queue_watched_episode(&world.pool, 100, 3.0).await.unwrap();

    // A real refusal (HTTP 400 that is not about the login).
    remote.lock().unwrap().broken = Some(400);
    let report = sync::drain(&world.ctx()).await;
    assert_eq!((report.updated, report.failed), (0, 1));
    assert_eq!(queued(&world, Service::AniList).await, vec![(100, PendingKind::Progress, 3, 1)]);
    let item = &sync::pending(&world.pool, Service::AniList).await.unwrap()[0];
    assert!(item.last_error.as_deref().unwrap_or_default().contains("400"), "{:?}", item.last_error);
    // A refusal is not a sign-out.
    assert!(world.store.is_connected(Service::AniList));

    // A later episode starts counting again.
    sync::queue_watched_episode(&world.pool, 100, 4.0).await.unwrap();
    assert_eq!(queued(&world, Service::AniList).await, vec![(100, PendingKind::Progress, 4, 0)]);

    for attempt in 1..MAX_ATTEMPTS {
        sync::drain(&world.ctx()).await;
        assert_eq!(queued(&world, Service::AniList).await, vec![(100, PendingKind::Progress, 4, attempt)]);
    }
    sync::drain(&world.ctx()).await;
    assert!(queued(&world, Service::AniList).await.is_empty());

    // Working again: a new episode goes through.
    remote.lock().unwrap().broken = None;
    sync::queue_watched_episode(&world.pool, 100, 5.0).await.unwrap();
    sync::drain(&world.ctx()).await;
    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 5));
}

#[tokio::test]
async fn test_account_outages_and_server_errors_never_drop_queued_progress() {
    let disabled = include_str!("fixtures/catalogue/anilist_disabled.json").to_string();
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(24), "FINISHED"))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_mal(&world);
    sync::queue_watched_episode(&world.pool, 100, 7.0).await.unwrap();

    // AniList's API switched off (MAL's push asks AniList first too), then plain server errors.
    for (status, body) in [(403, Some(disabled)), (500, None), (502, None), (503, None)] {
        {
            let mut remote = remote.lock().unwrap();
            remote.broken = Some(status);
            remote.broken_body = body;
        }
        for _ in 0..MAX_ATTEMPTS + 2 {
            let report = sync::drain(&world.ctx()).await;
            assert_eq!((report.updated, report.failed), (0, 2), "HTTP {}", status);
        }
        assert_eq!(queued(&world, Service::AniList).await, vec![(100, PendingKind::Progress, 7, 0)], "HTTP {}", status);
        assert_eq!(queued(&world, Service::Mal).await, vec![(100, PendingKind::Progress, 7, 0)], "HTTP {}", status);
    }
    assert!(world.store.is_connected(Service::AniList) && world.store.is_connected(Service::Mal));

    // Back up: the kept progress goes through.
    remote.lock().unwrap().broken = None;
    sync::drain(&world.ctx()).await;
    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 7));
    assert_eq!(mal_entry(&remote, 100), some("watching", 7));
    assert!(queued(&world, Service::AniList).await.is_empty());
}

#[tokio::test]
async fn test_account_one_push_that_keeps_failing_does_not_hold_back_the_rest() {
    let (remote, server) = remote_with(vec![
        (100, Anime::new(Some(5100), Some(24), "FINISHED")),
        (200, Anime::new(Some(5200), Some(24), "FINISHED")),
    ]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    sync::queue_watched_episode(&world.pool, 100, 3.0).await.unwrap();
    sync::queue_watched_episode(&world.pool, 200, 6.0).await.unwrap();

    // The server fails anime 100 only, every time: 200 still goes through, 100 is kept.
    remote.lock().unwrap().broken_for = Some((100, 500));
    for _ in 0..MAX_ATTEMPTS + 2 {
        sync::drain(&world.ctx()).await;
    }
    assert_eq!(anilist_entry(&remote, 200), some("CURRENT", 6));
    assert_eq!(queued(&world, Service::AniList).await, vec![(100, PendingKind::Progress, 3, 0)]);

    remote.lock().unwrap().broken_for = None;
    sync::drain(&world.ctx()).await;
    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 3));
}

#[tokio::test]
async fn test_account_rate_limited_service_is_left_alone_for_its_retry_after() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(24), "FINISHED"))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    sync::queue_watched_episode(&world.pool, 100, 2.0).await.unwrap();

    remote.lock().unwrap().broken = Some(429);
    let report = sync::drain(&world.ctx()).await;
    assert_eq!((report.updated, report.failed), (0, 1));
    let asked = server.requests().len();
    assert_eq!(asked, 1);
    // Within the wait (60 s without a Retry-After header) nothing is sent and nothing is lost.
    remote.lock().unwrap().broken = None;
    for _ in 0..3 {
        sync::drain(&world.ctx()).await;
    }
    assert_eq!(server.requests().len(), asked);
    assert_eq!(queued(&world, Service::AniList).await, vec![(100, PendingKind::Progress, 2, 0)]);
}

#[tokio::test]
async fn test_account_rejected_token_during_sync_signs_out_and_keeps_the_queue() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(24), "FINISHED"))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    sync::queue_watched_episode(&world.pool, 100, 3.0).await.unwrap();
    sync::queue_watched_episode(&world.pool, 200, 1.0).await.unwrap();

    remote.lock().unwrap().broken = Some(401);
    let report = sync::drain(&world.ctx()).await;
    assert_eq!((report.updated, report.failed), (0, 1));
    assert!(!world.store.is_connected(Service::AniList));
    assert!(matches!(
        world.recorder.notices().as_slice(),
        [Notice::SignedOut { service: Service::AniList, .. }]
    ));
    // One request, then it stopped; both pushes wait for the next sign-in.
    assert_eq!(server.requests().len(), 1);
    assert_eq!(queued(&world, Service::AniList).await.len(), 2);
    assert!(queued(&world, Service::AniList).await.iter().all(|row| row.3 == 0));
}

#[tokio::test]
async fn test_account_watchlist_addition_adds_as_planning_only_when_absent() {
    let (remote, server) = remote_with(vec![
        (100, Anime::new(Some(5100), Some(24), "FINISHED")),
        (200, Anime::new(Some(5200), Some(24), "FINISHED").on_anilist("CURRENT", 7).on_mal("completed", 24)),
    ]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_mal(&world);

    sync::queue_watchlist_addition(&world.ctx(), 100).await.unwrap();
    sync::queue_watchlist_addition(&world.ctx(), 200).await.unwrap();
    let report = sync::drain(&world.ctx()).await;
    assert_eq!((report.updated, report.skipped, report.failed), (2, 2, 0));

    assert_eq!(anilist_entry(&remote, 100), some("PLANNING", 0));
    assert_eq!(mal_entry(&remote, 100), some("plan_to_watch", 0));
    assert_eq!(mutations(&server), vec![json!({ "mediaId": 100, "status": "PLANNING" })]);
    let update = &mal_updates(&server)[0];
    assert_eq!(update.form("status").as_deref(), Some("plan_to_watch"));
    assert_eq!(update.form("num_watched_episodes"), None);
    // Already on the lists: left exactly as it was.
    assert_eq!(anilist_entry(&remote, 200), some("CURRENT", 7));
    assert_eq!(mal_entry(&remote, 200), some("completed", 24));

    // Removing from the in-app watchlist sends nothing.
    let before = server.requests().len();
    sync::cancel_watchlist_addition(&world.pool, 100).await.unwrap();
    sync::drain(&world.ctx()).await;
    assert_eq!(server.requests().len(), before);
    assert_eq!(anilist_entry(&remote, 100), some("PLANNING", 0));
    assert_eq!(mal_entry(&remote, 100), some("plan_to_watch", 0));
}

// ---- Editing an entry by hand -------------------------------------------------------------

#[tokio::test]
async fn test_account_save_entry_writes_what_was_chosen_to_both_lists() {
    let (remote, server) = remote_with(vec![
        (100, Anime::new(Some(5100), Some(12), "FINISHED").on_anilist("CURRENT", 9).on_mal("watching", 9)),
        (200, Anime::new(None, Some(12), "FINISHED").on_anilist("CURRENT", 9)),
    ]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_mal(&world);
    // A push that failed earlier must not undo the edit afterwards.
    sync::queue_watched_episode(&world.pool, 100, 9.0).await.unwrap();

    // Unlike a watched episode, an edit may lower the progress.
    let saved = sync::save_entry(&world.ctx(), 100, Some("PAUSED".to_string()), Some(4), None).await.unwrap();
    assert_eq!(saved.entry.id, 100);
    assert_eq!(saved.entry.progress, 4);
    assert_eq!(saved.entry.status.as_deref(), Some("PAUSED"));
    assert_eq!(saved.mal, MalMirror::Saved);
    assert_eq!(anilist_entry(&remote, 100), some("PAUSED", 4));
    assert_eq!(mal_entry(&remote, 100), some("on_hold", 4));
    assert!(queued(&world, Service::AniList).await.is_empty());
    assert!(queued(&world, Service::Mal).await.is_empty());

    // Progress is clamped to the episode count.
    let saved = sync::save_entry(&world.ctx(), 100, Some("COMPLETED".to_string()), Some(40), None).await.unwrap();
    assert_eq!(saved.entry.progress, 12);
    assert_eq!(mal_entry(&remote, 100), some("completed", 12));
    let saved = sync::save_entry(&world.ctx(), 100, None, Some(-3), None).await.unwrap();
    assert_eq!(saved.entry.progress, 0);

    // No MAL id: AniList only.
    let saved = sync::save_entry(&world.ctx(), 200, Some("DROPPED".to_string()), Some(2), None).await.unwrap();
    assert_eq!(saved.mal, MalMirror::NoMalId);
    assert_eq!(anilist_entry(&remote, 200), some("DROPPED", 2));

    let result = sync::save_entry(&world.ctx(), 100, Some("WATCHING".to_string()), Some(1), None).await;
    assert!(matches!(result, Err(AppError::Other(_))), "{:?}", result);
    let result = sync::save_entry(&world.ctx(), 999, Some("CURRENT".to_string()), Some(1), None).await;
    assert!(matches!(result, Err(AppError::Other(_))), "{:?}", result);

    assert_eq!(
        serde_json::to_value(&saved).unwrap()["mal"],
        json!({ "state": "no_mal_id" })
    );
    assert_eq!(
        serde_json::to_value(MalMirror::Failed { message: "x".to_string() }).unwrap(),
        json!({ "state": "failed", "message": "x" })
    );
}

#[tokio::test]
async fn test_account_save_entry_without_mal_or_anilist() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(12), "FINISHED").on_mal("watching", 2))]);
    let world = World::new(&server.base).await;

    // AniList not connected: nothing is sent.
    let result = sync::save_entry(&world.ctx(), 100, Some("CURRENT".to_string()), Some(3), None).await;
    assert!(matches!(result, Err(AppError::AuthRequired)));
    assert!(server.requests().is_empty());

    // MAL not connected: AniList only.
    connect_anilist(&world);
    let saved = sync::save_entry(&world.ctx(), 100, Some("CURRENT".to_string()), Some(3), None).await.unwrap();
    assert_eq!(saved.mal, MalMirror::NotConnected);
    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 3));
    assert_eq!(mal_entry(&remote, 100), some("watching", 2));
    assert!(server.requests_to("/v2/").is_empty());
}

#[tokio::test]
async fn test_account_save_entry_reports_a_failed_mal_copy() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(12), "FINISHED").on_mal("watching", 2))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_mal(&world);
    remote.lock().unwrap().mal_broken = Some(503);

    // AniList is saved; the failure of the copy is reported, not returned as an error.
    let saved = sync::save_entry(&world.ctx(), 100, Some("CURRENT".to_string()), Some(5), None).await.unwrap();
    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 5));
    assert_eq!(mal_entry(&remote, 100), some("watching", 2));
    match saved.mal {
        MalMirror::Failed { message } => assert!(message.contains("503"), "{}", message),
        other => panic!("{:?}", other),
    }
    assert!(world.store.is_connected(Service::Mal));
    assert_eq!(server.requests_to("/v2/").len(), 1);
}

#[tokio::test]
async fn test_account_save_entry_mirrors_status_and_progress_to_comick() {
    let (remote, server) = remote_with(vec![
        (100, Anime::new(Some(5100), Some(12), "FINISHED").on_anilist("CURRENT", 9)),
        (300, Anime::new(None, Some(12), "FINISHED").on_anilist("CURRENT", 9)),
    ]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);

    let saved = sync::save_entry(&world.ctx(), 100, Some("PAUSED".to_string()), Some(4), None).await.unwrap();
    assert_eq!(saved.comick, ComickMirror::NotConnected);
    assert!(comick_puts(&remote).is_empty());

    connect_comick(&world);
    // Finding the Comick title is covered by the Comick tests; here it is already known.
    sync::remember_comick_hid(&world.pool, 100, Some("show-hid")).await.unwrap();
    sync::remember_comick_hid(&world.pool, 300, None).await.unwrap();
    // A lowered progress goes through too: the edit is exactly what was asked for.
    let saved = sync::save_entry(&world.ctx(), 100, Some("PAUSED".to_string()), Some(4), None).await.unwrap();
    assert_eq!(saved.comick, ComickMirror::Saved);
    assert_eq!(
        comick_puts(&remote),
        vec![("/comick/v1/me/library/show-hid".to_string(), json!({ "status": 3, "progress": { "number": "4" } }))]
    );

    // Comick has no title for this anime: reported, nothing written.
    let saved = sync::save_entry(&world.ctx(), 300, Some("CURRENT".to_string()), Some(1), None).await.unwrap();
    assert_eq!(saved.comick, ComickMirror::NoTitle);
    assert_eq!(comick_puts(&remote).len(), 1);
}

#[tokio::test]
async fn test_account_chosen_status_is_pushed_to_comick() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(24), "FINISHED").on_anilist("CURRENT", 4))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_comick(&world);
    sync::remember_comick_hid(&world.pool, 100, Some("show-hid")).await.unwrap();
    db::add_to_watchlist(&world.pool, 100, "Show", None, None, None).await.unwrap();

    sync::set_status(&world.pool, 100, "Show", None, None, None, "DROPPED").await.unwrap();
    let report = sync::drain(&world.ctx()).await;
    assert_eq!(report.failed, 0);
    assert_eq!(
        comick_puts(&remote),
        vec![("/comick/v1/me/library/show-hid".to_string(), json!({ "status": 4 }))]
    );
    assert_eq!(local_status(&world, 100).await, Some(("DROPPED".to_string(), true)));
}

#[tokio::test]
async fn test_account_comick_edit_without_status_sends_the_saved_one_and_never_an_empty_body() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(12), "FINISHED").on_anilist("CURRENT", 2))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_comick(&world);
    sync::remember_comick_hid(&world.pool, 100, Some("show-hid")).await.unwrap();

    sync::save_entry(&world.ctx(), 100, None, Some(3), None).await.unwrap();
    assert_eq!(
        comick_puts(&remote),
        vec![("/comick/v1/me/library/show-hid".to_string(), json!({ "status": 1, "progress": { "number": "3" } }))]
    );
    // Nothing to change: nothing is sent.
    let saved = sync::save_entry(&world.ctx(), 100, None, None, None).await.unwrap();
    assert_eq!(saved.comick, ComickMirror::NothingToSend);
    assert_eq!(comick_puts(&remote).len(), 1);
}

#[tokio::test]
async fn test_account_comick_failure_keeps_the_save_and_a_save_clears_queued_comick_progress() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(12), "FINISHED").on_anilist("CURRENT", 2))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_comick(&world);
    sync::remember_comick_hid(&world.pool, 100, Some("show-hid")).await.unwrap();
    sync::enqueue(&world.pool, Service::Comick, 100, PendingKind::Progress, 5).await.unwrap();
    assert_eq!(queued(&world, Service::Comick).await.len(), 1);

    remote.lock().unwrap().comick_broken = Some(503);
    let saved = sync::save_entry(&world.ctx(), 100, Some("PAUSED".to_string()), Some(4), None).await.unwrap();
    assert_eq!(anilist_entry(&remote, 100), some("PAUSED", 4));
    match saved.comick {
        ComickMirror::Failed { message } => assert!(message.contains("503"), "{}", message),
        other => panic!("{:?}", other),
    }
    // The failed copy leaves the queued progress alone.
    assert_eq!(queued(&world, Service::Comick).await.len(), 1);

    remote.lock().unwrap().comick_broken = None;
    let saved = sync::save_entry(&world.ctx(), 100, Some("PAUSED".to_string()), Some(4), None).await.unwrap();
    assert_eq!(saved.comick, ComickMirror::Saved);
    assert!(queued(&world, Service::Comick).await.is_empty());
}

#[tokio::test]
async fn test_account_explicit_edit_replaces_a_status_waiting_to_be_sent() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(12), "FINISHED").on_anilist("CURRENT", 2).on_mal("watching", 2))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_mal(&world);
    db::add_to_watchlist(&world.pool, 100, "Show", None, None, None).await.unwrap();
    sync::set_status(&world.pool, 100, "Show", None, None, None, "PAUSED").await.unwrap();

    sync::save_entry(&world.ctx(), 100, Some("COMPLETED".to_string()), Some(12), None).await.unwrap();
    assert_eq!(local_status(&world, 100).await, Some(("COMPLETED".to_string(), true)));
    sync::drain(&world.ctx()).await;
    assert_eq!(anilist_entry(&remote, 100), some("COMPLETED", 12));
    assert_eq!(mal_entry(&remote, 100), some("completed", 12));
}

#[tokio::test]
async fn test_account_comick_refusal_of_a_status_does_not_hold_back_the_others() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(12), "FINISHED").on_anilist("CURRENT", 2).on_mal("watching", 2))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_mal(&world);
    connect_comick(&world);
    sync::remember_comick_hid(&world.pool, 100, Some("show-hid")).await.unwrap();
    db::add_to_watchlist(&world.pool, 100, "Show", None, None, None).await.unwrap();
    remote.lock().unwrap().comick_broken = Some(422);

    sync::set_status(&world.pool, 100, "Show", None, None, None, "DROPPED").await.unwrap();
    sync::drain(&world.ctx()).await;
    assert_eq!(comick_puts(&remote).len(), 1, "the Comick write was attempted");
    assert_eq!(anilist_entry(&remote, 100), some("DROPPED", 2));
    assert_eq!(mal_entry(&remote, 100), some("dropped", 2));
    // Refused for good: counted as done, so later drains leave AniList and MyAnimeList alone.
    assert_eq!(local_status(&world, 100).await, Some(("DROPPED".to_string(), true)));
    let sent = mutations(&server).len();
    sync::drain(&world.ctx()).await;
    assert_eq!(mutations(&server).len(), sent);
}

/// A world with AniList, MAL and Comick connected and a watchlist row for anime 100.
async fn all_connected(remote_anime: Anime) -> (Shared, FakeServer, World) {
    let (remote, server) = remote_with(vec![(100, remote_anime)]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_mal(&world);
    connect_comick(&world);
    sync::remember_comick_hid(&world.pool, 100, Some("show-hid")).await.unwrap();
    db::add_to_watchlist(&world.pool, 100, "Show", None, None, None).await.unwrap();
    (remote, server, world)
}

fn show() -> Anime {
    Anime::new(Some(5100), Some(12), "FINISHED").on_anilist("CURRENT", 2).on_mal("watching", 2)
}

#[tokio::test]
async fn test_account_edit_with_a_failed_mal_copy_stays_unsynced_until_a_drain_sends_it() {
    let (remote, _server, world) = all_connected(show()).await;
    remote.lock().unwrap().mal_broken = Some(503);

    sync::save_entry(&world.ctx(), 100, Some("PAUSED".to_string()), Some(4), None).await.unwrap();
    assert_eq!(local_status(&world, 100).await, Some(("PAUSED".to_string(), false)));
    assert_eq!(mal_entry(&remote, 100), some("watching", 2));

    remote.lock().unwrap().mal_broken = None;
    sync::drain(&world.ctx()).await;
    assert_eq!(mal_entry(&remote, 100), some("on_hold", 4));
    assert_eq!(local_status(&world, 100).await, Some(("PAUSED".to_string(), true)));
}

#[tokio::test]
async fn test_account_edit_with_a_failed_comick_copy_stays_unsynced_until_a_drain_sends_it() {
    let (remote, _server, world) = all_connected(show()).await;
    remote.lock().unwrap().comick_broken = Some(503);

    sync::save_entry(&world.ctx(), 100, Some("PAUSED".to_string()), Some(4), None).await.unwrap();
    assert_eq!(local_status(&world, 100).await, Some(("PAUSED".to_string(), false)));

    remote.lock().unwrap().comick_broken = None;
    sync::drain(&world.ctx()).await;
    assert_eq!(comick_puts(&remote).last().unwrap().1, json!({ "status": 3 }));
    assert_eq!(local_status(&world, 100).await, Some(("PAUSED".to_string(), true)));
}

#[tokio::test]
async fn test_account_progress_only_edit_leaves_the_status_row_alone() {
    let (_remote, _server, world) = all_connected(show()).await;
    sync::set_status(&world.pool, 100, "Show", None, None, None, "DROPPED").await.unwrap();

    sync::save_entry(&world.ctx(), 100, None, Some(3), None).await.unwrap();
    assert_eq!(local_status(&world, 100).await, Some(("DROPPED".to_string(), false)));
}

async fn attempts_of(world: &World, id: i32) -> (i64, Option<i64>) {
    use sqlx::Row;
    let row = sqlx::query("SELECT sync_attempts, sync_failed_since FROM watchlist WHERE anilist_id = ?1")
        .bind(id)
        .fetch_one(&world.pool)
        .await
        .unwrap();
    (row.get("sync_attempts"), row.get("sync_failed_since"))
}

#[tokio::test]
async fn test_account_comick_server_error_rests_comick_for_the_drain() {
    let (remote, _server, world) = all_connected(show()).await;
    remote.lock().unwrap().anime.insert(
        101,
        Anime::new(Some(5101), Some(12), "FINISHED").on_anilist("CURRENT", 2).on_mal("watching", 2),
    );
    sync::remember_comick_hid(&world.pool, 101, Some("other-hid")).await.unwrap();
    db::add_to_watchlist(&world.pool, 101, "Other", None, None, None).await.unwrap();
    remote.lock().unwrap().comick_broken = Some(500);
    sync::set_status(&world.pool, 100, "Show", None, None, None, "DROPPED").await.unwrap();
    sync::set_status(&world.pool, 101, "Other", None, None, None, "DROPPED").await.unwrap();

    sync::drain(&world.ctx()).await;
    assert_eq!(comick_puts(&remote).len(), 1, "one request for two waiting rows");
    assert_eq!(mal_entry(&remote, 101), some("dropped", 2));
}

#[tokio::test]
async fn test_account_comick_failures_are_given_up_only_after_the_attempts_and_a_day() {
    let (remote, _server, world) = all_connected(show()).await;
    remote.lock().unwrap().comick_broken = Some(500);
    sync::set_status(&world.pool, 100, "Show", None, None, None, "DROPPED").await.unwrap();

    // Many failures within a day: still waiting.
    for _ in 0..(MAX_ATTEMPTS + 2) {
        sync::drain(&world.ctx()).await;
    }
    assert_eq!(anilist_entry(&remote, 100), some("DROPPED", 2));
    assert_eq!(mal_entry(&remote, 100), some("dropped", 2));
    assert_eq!(local_status(&world, 100).await, Some(("DROPPED".to_string(), false)));
    assert!(attempts_of(&world, 100).await.0 >= MAX_ATTEMPTS);

    // The first failure was more than a day ago: given up.
    sqlx::query("UPDATE watchlist SET sync_failed_since = sync_failed_since - 90000 WHERE anilist_id = 100")
        .execute(&world.pool)
        .await
        .unwrap();
    sync::drain(&world.ctx()).await;
    assert_eq!(local_status(&world, 100).await, Some(("DROPPED".to_string(), true)));
}

#[tokio::test]
async fn test_account_lowering_the_count_replaces_a_higher_queued_one_and_reaches_the_trackers() {
    let anime = Anime::new(Some(5100), Some(12), "FINISHED").on_anilist("CURRENT", 8).on_mal("watching", 8);
    let (remote, _server, world) = all_connected(anime).await;
    sync::enqueue(&world.pool, Service::Mal, 100, PendingKind::Progress, 8).await.unwrap();
    {
        let mut remote = remote.lock().unwrap();
        remote.mal_broken = Some(503);
        remote.comick_broken = Some(503);
    }

    sync::save_entry(&world.ctx(), 100, None, Some(5), None).await.unwrap();
    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 5));
    assert_eq!(queued(&world, Service::Mal).await.first().map(|q| q.2), Some(5));

    {
        let mut remote = remote.lock().unwrap();
        remote.mal_broken = None;
        remote.comick_broken = None;
    }
    sync::drain(&world.ctx()).await;
    // The tracker held 8, the user chose 5: the lower number is sent.
    assert_eq!(mal_entry(&remote, 100), some("watching", 5));
    // A title new to Comick is added with a status, or Comick refuses it.
    assert_eq!(comick_puts(&remote).last().unwrap().1, json!({ "status": 1, "progress": { "number": "5" } }));
    assert!(queued(&world, Service::Comick).await.is_empty());
    assert!(queued(&world, Service::Mal).await.is_empty());
}

#[tokio::test]
async fn test_account_a_watched_episode_clears_the_explicit_flag_and_never_lowers() {
    let anime = Anime::new(Some(5100), Some(12), "FINISHED").on_anilist("CURRENT", 10).on_mal("watching", 10);
    let (remote, _server, world) = all_connected(anime).await;
    remote.lock().unwrap().mal_broken = Some(503);
    sync::save_entry(&world.ctx(), 100, None, Some(5), None).await.unwrap();
    assert!(sync::pending(&world.pool, Service::Mal).await.unwrap()[0].explicit);

    sync::enqueue(&world.pool, Service::Mal, 100, PendingKind::Progress, 9).await.unwrap();
    let item = sync::pending(&world.pool, Service::Mal).await.unwrap().remove(0);
    assert_eq!((item.progress, item.explicit), (9, false));

    remote.lock().unwrap().mal_broken = None;
    sync::drain(&world.ctx()).await;
    assert_eq!(mal_entry(&remote, 100), some("watching", 10));
}

#[tokio::test]
async fn test_account_a_403_streak_is_broken_by_a_success() {
    let (remote, _server, world) = all_connected(show()).await;
    for id in 101..=104 {
        remote.lock().unwrap().anime.insert(
            id,
            Anime::new(Some(5000 + id), Some(12), "FINISHED").on_anilist("CURRENT", 2).on_mal("watching", 2),
        );
        sync::remember_comick_hid(&world.pool, id, Some(&format!("h{}", id))).await.unwrap();
        db::add_to_watchlist(&world.pool, id, "Other", None, None, None).await.unwrap();
    }
    // 403, 403, success (h102), 403, 403: never three in a row.
    remote.lock().unwrap().comick_broken_for = vec![
        ("show-hid".to_string(), 403),
        ("h101".to_string(), 403),
        ("h103".to_string(), 403),
        ("h104".to_string(), 403),
    ];
    for id in 100..=104 {
        sync::set_status(&world.pool, id, "Show", None, None, None, "DROPPED").await.unwrap();
    }
    // Same time stamps would make the order depend on the id; the ids are in the wanted order.
    sync::drain(&world.ctx()).await;
    assert_eq!(comick_puts(&remote).len(), 5, "every title was tried");
}

#[tokio::test]
async fn test_account_titles_that_keep_failing_go_to_the_back_of_the_line() {
    let (remote, _server, world) = all_connected(show()).await;
    for id in 101..=104 {
        remote.lock().unwrap().anime.insert(
            id,
            Anime::new(Some(5000 + id), Some(12), "FINISHED").on_anilist("CURRENT", 2).on_mal("watching", 2),
        );
        sync::remember_comick_hid(&world.pool, id, Some(&format!("h{}", id))).await.unwrap();
        db::add_to_watchlist(&world.pool, id, "Other", None, None, None).await.unwrap();
    }
    remote.lock().unwrap().comick_broken_for = vec![
        ("show-hid".to_string(), 403),
        ("h101".to_string(), 403),
        ("h102".to_string(), 403),
    ];
    for id in 100..=104 {
        sync::set_status(&world.pool, id, "Show", None, None, None, "DROPPED").await.unwrap();
    }

    sync::drain(&world.ctx()).await; // three 403s: Comick rests, 103 and 104 wait
    assert_eq!(comick_puts(&remote).len(), 3);
    sync::drain(&world.ctx()).await; // the failed ones now come last
    let puts = comick_puts(&remote);
    let urls: Vec<&str> = puts[3..].iter().map(|(url, _)| url.as_str()).collect(); // the second drain's PUTs
    assert_eq!(urls[0], "/comick/v1/me/library/h103");
    assert_eq!(urls[1], "/comick/v1/me/library/h104");
    assert_eq!(local_status(&world, 103).await, Some(("DROPPED".to_string(), true)));
}

#[tokio::test]
async fn test_account_queued_counts_behind_a_403_streak_are_reached_by_the_next_drain() {
    let (remote, _server, world) = all_connected(show()).await;
    for id in 101..=103 {
        remote.lock().unwrap().anime.insert(
            id,
            Anime::new(Some(5000 + id), Some(12), "FINISHED").on_anilist("CURRENT", 2).on_mal("watching", 2),
        );
        sync::remember_comick_hid(&world.pool, id, Some(&format!("h{}", id))).await.unwrap();
    }
    remote.lock().unwrap().comick_broken_for = vec![
        ("show-hid".to_string(), 403),
        ("h101".to_string(), 403),
        ("h102".to_string(), 403),
    ];
    for id in 100..=103 {
        sync::enqueue(&world.pool, Service::Comick, id, PendingKind::Progress, 3).await.unwrap();
    }

    sync::drain(&world.ctx()).await; // three 403s: Comick rests, 103 waits
    assert_eq!(comick_puts(&remote).len(), 3);
    sync::drain(&world.ctx()).await;
    assert_eq!(comick_puts(&remote)[3].0, "/comick/v1/me/library/h103");
}

#[tokio::test]
async fn test_account_a_queue_from_an_older_version_gets_the_explicit_column_once() {
    let (_remote, _server, world) = all_connected(show()).await;
    sqlx::query(
        "CREATE TABLE account_sync_queue (service TEXT NOT NULL, anilist_id INTEGER NOT NULL, kind TEXT NOT NULL, \
         progress INTEGER NOT NULL DEFAULT 0, attempts INTEGER NOT NULL DEFAULT 0, last_error TEXT, \
         updated_at INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (service, anilist_id, kind))",
    )
    .execute(&world.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO account_sync_queue (service, anilist_id, kind, progress) VALUES ('mal', 100, 'progress', 4)")
        .execute(&world.pool)
        .await
        .unwrap();

    // Two first uses at once must both succeed.
    let (a, b) = tokio::join!(
        sync::enqueue(&world.pool, Service::Mal, 101, PendingKind::Progress, 2),
        sync::enqueue(&world.pool, Service::AniList, 101, PendingKind::Progress, 2),
    );
    a.unwrap();
    b.unwrap();
    let old = sync::pending(&world.pool, Service::Mal).await.unwrap();
    assert_eq!(old.iter().map(|q| (q.anilist_id, q.progress, q.explicit)).collect::<Vec<_>>(), vec![(100, 4, false), (101, 2, false)]);
}

#[tokio::test]
async fn test_account_watched_progress_still_never_lowers_a_tracker() {
    let anime = Anime::new(Some(5100), Some(12), "FINISHED").on_anilist("CURRENT", 8).on_mal("watching", 8);
    let (remote, _server, world) = all_connected(anime).await;
    sync::enqueue(&world.pool, Service::Mal, 100, PendingKind::Progress, 5).await.unwrap();

    sync::drain(&world.ctx()).await;
    assert_eq!(mal_entry(&remote, 100), some("watching", 8));
}

#[tokio::test]
async fn test_account_three_comick_403s_in_a_row_rest_comick_for_the_drain() {
    let (remote, _server, world) = all_connected(show()).await;
    for id in 101..=103 {
        remote.lock().unwrap().anime.insert(
            id,
            Anime::new(Some(5000 + id), Some(12), "FINISHED").on_anilist("CURRENT", 2).on_mal("watching", 2),
        );
        sync::remember_comick_hid(&world.pool, id, Some(&format!("h{}", id))).await.unwrap();
        db::add_to_watchlist(&world.pool, id, "Other", None, None, None).await.unwrap();
    }
    remote.lock().unwrap().comick_broken = Some(403);
    for id in 100..=103 {
        sync::set_status(&world.pool, id, "Show", None, None, None, "DROPPED").await.unwrap();
    }

    sync::drain(&world.ctx()).await;
    assert_eq!(comick_puts(&remote).len(), 3, "the fourth title is not tried");
    assert_eq!(mal_entry(&remote, 103), some("dropped", 2));
}

#[tokio::test]
async fn test_account_a_repeat_drain_does_not_raise_synced_notices_again() {
    let (remote, _server, world) = all_connected(show()).await;
    remote.lock().unwrap().comick_broken = Some(403);
    sync::set_status(&world.pool, 100, "Show", None, None, None, "DROPPED").await.unwrap();
    let synced = |world: &World| {
        world.recorder.notices().iter().filter(|n| matches!(n, Notice::Synced { .. })).count()
    };

    sync::drain(&world.ctx()).await;
    assert_eq!(synced(&world), 2, "AniList and MyAnimeList, once each");
    sync::drain(&world.ctx()).await;
    assert_eq!(synced(&world), 2);
}

#[tokio::test]
async fn test_account_an_edit_during_a_running_drain_is_refused_not_saved_without_the_lock() {
    let (remote, _server, world) = all_connected(show()).await;
    // The 10 s wait must not take 10 s: time jumps once everything is idle.
    tokio::time::pause();
    let guard = sync::lock_drain().await;

    let result = sync::save_entry(&world.ctx(), 100, Some("PAUSED".to_string()), Some(4), None).await;
    assert!(matches!(&result, Err(AppError::Other(m)) if m == sync::SYNC_BUSY), "{:?}", result);
    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 2));
    drop(guard);
}

#[tokio::test]
async fn test_account_a_day_without_enough_attempts_is_still_waiting() {
    let (remote, _server, world) = all_connected(show()).await;
    remote.lock().unwrap().comick_broken = Some(500);
    sync::set_status(&world.pool, 100, "Show", None, None, None, "DROPPED").await.unwrap();

    sync::drain(&world.ctx()).await;
    sqlx::query("UPDATE watchlist SET sync_failed_since = sync_failed_since - 90000 WHERE anilist_id = 100")
        .execute(&world.pool)
        .await
        .unwrap();
    sync::drain(&world.ctx()).await;
    assert_eq!(attempts_of(&world, 100).await.0, 2);
    assert_eq!(local_status(&world, 100).await, Some(("DROPPED".to_string(), false)));
}

#[tokio::test]
async fn test_account_a_comick_403_on_one_title_does_not_hold_back_the_next() {
    let (remote, server, world) = all_connected(show()).await;
    remote.lock().unwrap().anime.insert(
        101,
        Anime::new(Some(5101), Some(12), "FINISHED").on_anilist("CURRENT", 2).on_mal("watching", 2),
    );
    sync::remember_comick_hid(&world.pool, 101, Some("other-hid")).await.unwrap();
    db::add_to_watchlist(&world.pool, 101, "Other", None, None, None).await.unwrap();
    remote.lock().unwrap().comick_broken_for = vec![("show-hid".to_string(), 403)];
    sync::set_status(&world.pool, 100, "Show", None, None, None, "DROPPED").await.unwrap();
    sync::set_status(&world.pool, 101, "Other", None, None, None, "DROPPED").await.unwrap();

    sync::drain(&world.ctx()).await;
    let puts: Vec<String> = comick_puts(&remote).into_iter().map(|(url, _)| url).collect();
    assert_eq!(puts, vec!["/comick/v1/me/library/show-hid", "/comick/v1/me/library/other-hid"]);
    assert_eq!(local_status(&world, 101).await, Some(("DROPPED".to_string(), true)));
    assert_eq!(local_status(&world, 100).await, Some(("DROPPED".to_string(), false)));

    // The waiting row asks only Comick again: AniList and MyAnimeList already have it.
    let sent = mutations(&server).len();
    let mal_before = server.requests_to("/v2/").len();
    sync::drain(&world.ctx()).await;
    assert_eq!(mutations(&server).len(), sent);
    assert_eq!(server.requests_to("/v2/").len(), mal_before);
}

#[tokio::test]
async fn test_account_comick_403_is_counted_not_refused() {
    let (remote, _server, world) = all_connected(show()).await;
    remote.lock().unwrap().comick_broken = Some(403);
    sync::set_status(&world.pool, 100, "Show", None, None, None, "DROPPED").await.unwrap();

    sync::drain(&world.ctx()).await;
    assert_eq!(mal_entry(&remote, 100), some("dropped", 2));
    assert_eq!(local_status(&world, 100).await, Some(("DROPPED".to_string(), false)));
    assert_eq!(attempts_of(&world, 100).await.0, 1);
}

#[tokio::test]
async fn test_account_comick_404_and_422_are_given_up_at_once() {
    for code in [400, 404, 422] {
        let (remote, _server, world) = all_connected(show()).await;
        remote.lock().unwrap().comick_broken = Some(code);
        sync::set_status(&world.pool, 100, "Show", None, None, None, "DROPPED").await.unwrap();

        sync::drain(&world.ctx()).await;
        assert_eq!(comick_puts(&remote).len(), 1, "{}", code);
        assert_eq!(local_status(&world, 100).await, Some(("DROPPED".to_string(), true)), "{}", code);
    }
}

#[tokio::test]
async fn test_account_unreachable_comick_is_not_counted() {
    let world = World::new(&closed_address()).await;
    connect_comick(&world);
    sync::remember_comick_hid(&world.pool, 100, Some("show-hid")).await.unwrap();
    db::add_to_watchlist(&world.pool, 100, "Show", None, None, None).await.unwrap();
    sync::set_status(&world.pool, 100, "Show", None, None, None, "DROPPED").await.unwrap();

    sync::drain(&world.ctx()).await;
    assert_eq!(attempts_of(&world, 100).await, (0, None));
    assert_eq!(local_status(&world, 100).await, Some(("DROPPED".to_string(), false)));
}

#[tokio::test]
async fn test_account_anilist_disabled_during_the_comick_lookup_is_not_a_comick_failure() {
    let (remote, server) = remote_with(vec![(100, show())]);
    let world = World::new(&server.base).await;
    connect_comick(&world);
    db::add_to_watchlist(&world.pool, 100, "Show", None, None, None).await.unwrap();
    remote.lock().unwrap().lookup_broken = Some(403);
    sync::set_status(&world.pool, 100, "Show", None, None, None, "DROPPED").await.unwrap();

    sync::drain(&world.ctx()).await;
    assert_eq!(local_status(&world, 100).await, Some(("DROPPED".to_string(), false)));
    assert_eq!(attempts_of(&world, 100).await, (0, None));
    assert!(comick_puts(&remote).is_empty());
}

#[tokio::test]
async fn test_account_failed_copy_keeps_the_episode_count_queued() {
    let (remote, _server, world) = all_connected(show()).await;
    remote.lock().unwrap().mal_broken = Some(503);
    remote.lock().unwrap().comick_broken = Some(503);

    sync::save_entry(&world.ctx(), 100, None, Some(6), None).await.unwrap();
    assert_eq!(queued(&world, Service::Mal).await.first().map(|q| q.2), Some(6));
    assert_eq!(queued(&world, Service::Comick).await.first().map(|q| q.2), Some(6));
}

#[tokio::test]
async fn test_account_comick_status_goes_out_while_the_anilist_lookup_is_down() {
    let (remote, _server, world) = all_connected(show()).await;
    remote.lock().unwrap().lookup_broken = Some(500);
    sync::set_status(&world.pool, 100, "Show", None, None, None, "PAUSED").await.unwrap();

    sync::drain(&world.ctx()).await;
    assert_eq!(comick_puts(&remote), vec![("/comick/v1/me/library/show-hid".to_string(), json!({ "status": 3 }))]);
}

// ---- List statuses ------------------------------------------------------------------------

async fn local_status(world: &World, id: i32) -> Option<(String, bool)> {
    db::get_watchlist_status(&world.pool, id).await.unwrap()
}

#[tokio::test]
async fn test_account_connected_tracker_status_is_shown_and_local_change_pushed() {
    let (remote, server) = remote_with(vec![
        (100, Anime::new(Some(5100), Some(24), "FINISHED").on_anilist("PAUSED", 4).on_mal("on_hold", 4)),
        (200, Anime::new(Some(5200), Some(12), "FINISHED").on_anilist("REPEATING", 2)),
    ]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_mal(&world);
    db::add_to_watchlist(&world.pool, 100, "Show", None, None, None).await.unwrap();
    db::add_to_watchlist(&world.pool, 200, "Other", None, None, None).await.unwrap();

    // The tracker wins: its status replaces the watchlist's.
    let shown = sync::list_status(&world.ctx(), 100).await.unwrap();
    assert_eq!(shown, sync::ListStatus { status: Some("PAUSED".to_string()), synced: true, source: "anilist" });
    assert_eq!(local_status(&world, 100).await, Some(("PAUSED".to_string(), true)));
    // The whole list is read back at once too; a rewatch is "Watching" here.
    assert_eq!(sync::pull_statuses(&world.ctx()).await.unwrap(), 1);
    assert_eq!(local_status(&world, 200).await, Some(("CURRENT".to_string(), true)));

    // A status chosen here is sent to both lists and then counts as in sync.
    sync::set_status(&world.pool, 100, "Show", None, None, None, "DROPPED").await.unwrap();
    assert_eq!(local_status(&world, 100).await, Some(("DROPPED".to_string(), false)));
    let report = sync::drain(&world.ctx()).await;
    assert_eq!((report.updated, report.failed), (2, 0));
    assert_eq!(anilist_entry(&remote, 100), some("DROPPED", 4));
    assert_eq!(mal_entry(&remote, 100), some("dropped", 4));
    assert_eq!(mutations(&server).last().unwrap(), &json!({ "mediaId": 100, "status": "DROPPED" }));
    assert_eq!(local_status(&world, 100).await, Some(("DROPPED".to_string(), true)));

    // Unknown statuses are refused.
    assert!(sync::set_status(&world.pool, 100, "Show", None, None, None, "WATCHING").await.is_err());
}

#[tokio::test]
async fn test_account_status_chosen_while_anilist_is_down_is_pushed_on_recovery() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(24), "FINISHED").on_anilist("PLANNING", 0))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    db::add_to_watchlist(&world.pool, 100, "Show", None, None, None).await.unwrap();

    remote.lock().unwrap().broken = Some(503);
    sync::set_status(&world.pool, 100, "Show", None, None, None, "CURRENT").await.unwrap();
    let report = sync::drain(&world.ctx()).await;
    assert_eq!((report.updated, report.failed), (0, 1));
    assert_eq!(local_status(&world, 100).await, Some(("CURRENT".to_string(), false)));
    // The watchlist's status is shown meanwhile, and a pull does not overwrite it.
    let shown = sync::list_status(&world.ctx(), 100).await.unwrap();
    assert_eq!(shown, sync::ListStatus { status: Some("CURRENT".to_string()), synced: false, source: "local" });
    assert!(world.store.is_connected(Service::AniList));

    remote.lock().unwrap().broken = None;
    assert_eq!(sync::pull_statuses(&world.ctx()).await.unwrap(), 0);
    assert_eq!(local_status(&world, 100).await, Some(("CURRENT".to_string(), false)));
    let report = sync::drain(&world.ctx()).await;
    assert_eq!(report.updated, 1);
    assert_eq!(anilist_entry(&remote, 100), some("CURRENT", 0));
    assert_eq!(local_status(&world, 100).await, Some(("CURRENT".to_string(), true)));
}

#[tokio::test]
async fn test_account_status_without_account_stays_local_until_connected() {
    let (remote, server) = remote_with(vec![(100, Anime::new(Some(5100), Some(24), "FINISHED"))]);
    let world = World::new(&server.base).await;

    // Not on the watchlist yet: choosing a status puts it there.
    sync::set_status(&world.pool, 100, "Show", Some("c.jpg"), Some("TV"), Some(80), "COMPLETED").await.unwrap();
    let report = sync::drain(&world.ctx()).await;
    assert_eq!(report, sync::DrainReport::default());
    assert!(server.requests().is_empty());
    let shown = sync::list_status(&world.ctx(), 100).await.unwrap();
    assert_eq!(shown, sync::ListStatus { status: Some("COMPLETED".to_string()), synced: false, source: "local" });
    assert_eq!(sync::pull_statuses(&world.ctx()).await.unwrap(), 0);
    let row = &db::get_watchlist(&world.pool).await.unwrap()[0];
    assert_eq!((row.title.as_str(), row.status.as_str(), row.synced), ("Show", "COMPLETED", false));

    // Connected later: the waiting status is sent.
    connect_anilist(&world);
    sync::drain(&world.ctx()).await;
    assert_eq!(anilist_entry(&remote, 100), some("COMPLETED", 0));
    assert_eq!(local_status(&world, 100).await, Some(("COMPLETED".to_string(), true)));
}

// ---- Stand-in ids ---------------------------------------------------------------------------

#[tokio::test]
async fn test_account_stand_in_with_mal_id_syncs_to_mal_only() {
    // -(1 × 100 000 000 + 5300): an anime known by its MyAnimeList id 5300 only.
    let stand_in = -100_005_300;
    assert_eq!(sync::stand_in_mal_id(stand_in), Some(5300));
    let (remote, server) = remote_with(vec![(1, Anime::new(Some(5300), Some(12), "FINISHED"))]);
    let world = World::new(&server.base).await;
    connect_anilist(&world);
    connect_mal(&world);

    assert!(sync::queue_watched_episode(&world.pool, stand_in, 3.0).await.unwrap());
    assert!(queued(&world, Service::AniList).await.is_empty());
    assert_eq!(queued(&world, Service::Mal).await, vec![(stand_in, PendingKind::Progress, 3, 0)]);
    let report = sync::drain(&world.ctx()).await;
    assert_eq!((report.updated, report.failed), (1, 0));
    assert_eq!(mal_entry(&remote, 1), some("watching", 3));
    assert_eq!(mal_updates(&server)[0].url, "/v2/anime/5300/my_list_status");

    // A status goes to MAL as well; AniList is never asked about a stand-in.
    sync::set_status(&world.pool, stand_in, "Stand-in", None, None, None, "PAUSED").await.unwrap();
    sync::drain(&world.ctx()).await;
    assert_eq!(mal_entry(&remote, 1), some("on_hold", 3));
    assert!(server.requests_to("/graphql").is_empty());
    assert_eq!(local_status(&world, stand_in).await, Some(("PAUSED".to_string(), true)));

    // Stand-ins without a MyAnimeList id (Kitsu 77 here), and id 0, are still skipped.
    for no_mal in [-200_000_077, 0, -5] {
        assert_eq!(sync::stand_in_mal_id(no_mal), None);
        assert!(!sync::queue_watched_episode(&world.pool, no_mal, 1.0).await.unwrap());
        assert!(!sync::queue_watchlist_addition(&world.ctx(), no_mal).await.unwrap());
    }
}

// ---- Scores -------------------------------------------------------------------------------

fn sent_scores(server: &FakeServer) -> (Vec<Value>, Vec<Option<String>>) {
    let anilist = mutations(server).iter().map(|sent| sent["scoreRaw"].clone()).collect();
    assert!(mutations(server).iter().all(|sent| sent.get("score").is_none()), "format-dependent `score` sent");
    let mal = mal_updates(server).iter().filter(|r| r.url.starts_with("/v2/")).map(|r| r.form("score")).collect();
    (anilist, mal)
}

#[tokio::test]
async fn test_account_save_entry_sends_the_score_to_both_lists() {
    for (chosen, raw, mal) in [(Some(7.5), Some(75), Some("8")), (Some(7.34), Some(73), Some("7")), (Some(15.0), Some(100), Some("10")), (Some(0.3), Some(3), Some("1")), (Some(-2.0), Some(0), Some("0")), (None, None, None)] {
        let (_remote, server, world) = all_connected(show()).await;
        sync::save_entry(&world.ctx(), 100, Some("PAUSED".to_string()), Some(4), chosen).await.unwrap();
        let expected = raw.map_or(Value::Null, |raw: i32| json!(raw));
        assert_eq!(sent_scores(&server), (vec![expected], vec![mal.map(String::from)]), "{:?}", chosen);
        // Comick has no field for a score.
        assert!(mal_updates(&server).iter().filter(|r| r.url.starts_with("/comick")).all(|r| !r.body.contains("rating")));
    }

    let (_remote, server, world) = all_connected(show()).await;
    let result = sync::save_entry(&world.ctx(), 100, None, Some(4), Some(f64::NAN)).await;
    assert!(matches!(result, Err(AppError::Other(_))), "{:?}", result);
    assert!(mutations(&server).is_empty() && mal_updates(&server).is_empty());
}

#[tokio::test]
async fn test_account_watched_episode_sync_sends_no_score() {
    let (_remote, server, world) = all_connected(show()).await;
    sync::queue_watched_episode(&world.pool, 100, 10.0).await.unwrap();
    sync::set_status(&world.pool, 100, "Show", None, None, None, "COMPLETED").await.unwrap();
    sync::drain(&world.ctx()).await;
    let (anilist, mal) = sent_scores(&server);
    assert!(!anilist.is_empty() && !mal.is_empty());
    assert!(anilist.iter().all(Value::is_null) && mal.iter().all(Option::is_none));
}

#[tokio::test]
async fn test_account_library_scores_are_asked_for_out_of_ten() {
    let (_remote, server, world) = all_connected(show()).await;
    sync::pull_statuses(&world.ctx()).await.unwrap();
    let asked = server.requests_to("/graphql").iter().map(Recorded::json).any(|body| {
        body["query"].as_str().is_some_and(|q| q.contains("MediaListCollection") && q.contains("score(format: POINT_10_DECIMAL)"))
    });
    assert!(asked);
}
