//! Provider manager behaviour, exercised with in-process providers and a loopback HTTP server
//! that plays the part of a stream host. No outside network is involved.

mod english_ui;

use english_ui::english_ui;
use anix_lib::error::AppError;
use anix_lib::models::{AnimeQuery, Category, EpisodeItem, ProviderData, SourcesResult, StreamItem};
use anix_lib::clients::anilist::MediaHint;
use anix_lib::providers::manager::{
    apply_order, classify_reason, explain_failure, first_playlist_uri, main_failure,
    summarize_failures, verify_stream_segment, verify_streams, FailureKind, HintSource, ProviderManager,
};
use anix_lib::providers::AnimeProvider;
use anix_lib::web_session::{SessionUse, SiteSpec};
use async_trait::async_trait;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

// ---------------------------------------------------------------- loopback stream host

#[derive(Clone)]
struct Route {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: String,
}

fn ok(body: &str) -> Route {
    Route { status: 200, headers: Vec::new(), body: body.to_string() }
}

fn status(code: u16) -> Route {
    Route { status: code, headers: Vec::new(), body: String::new() }
}

fn redirect(location: &str) -> Route {
    Route { status: 302, headers: vec![("Location", location.to_string())], body: String::new() }
}

/// One request the host received: the request target and its header lines, lower-cased.
type Seen = Arc<Mutex<Vec<(String, Vec<String>)>>>;

struct StreamHost {
    base: String,
    seen: Seen,
}

impl StreamHost {
    /// Serves `routes` (keyed by request target, query included) on 127.0.0.1.
    async fn start(routes: Vec<(&'static str, Route)>) -> StreamHost {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind loopback");
        let base = format!("http://{}", listener.local_addr().unwrap());
        let routes: Arc<HashMap<String, Route>> =
            Arc::new(routes.into_iter().map(|(path, route)| (path.to_string(), route)).collect());
        let seen: Seen = Arc::new(Mutex::new(Vec::new()));

        let seen_by_server = seen.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else { break };
                let (routes, seen) = (routes.clone(), seen_by_server.clone());
                tokio::spawn(async move {
                    let mut buffer = Vec::new();
                    let mut chunk = [0u8; 2048];
                    while !buffer.windows(4).any(|w| w == b"\r\n\r\n") {
                        match socket.read(&mut chunk).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => buffer.extend_from_slice(&chunk[..n]),
                        }
                    }
                    let head = String::from_utf8_lossy(&buffer).to_string();
                    let mut lines = head.split("\r\n");
                    let target = lines.next().and_then(|l| l.split(' ').nth(1)).unwrap_or("/").to_string();
                    let headers: Vec<String> = lines
                        .take_while(|l| !l.is_empty())
                        .map(|l| l.to_ascii_lowercase())
                        .collect();
                    seen.lock().unwrap().push((target.clone(), headers));

                    let route = routes.get(&target).cloned().unwrap_or_else(|| status(404));
                    let reason = if route.status == 200 { "OK" } else { "Status" };
                    let mut response = format!(
                        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                        route.status,
                        reason,
                        route.body.len()
                    );
                    for (name, value) in &route.headers {
                        response.push_str(&format!("{}: {}\r\n", name, value));
                    }
                    response.push_str("\r\n");
                    response.push_str(&route.body);
                    let _ = socket.write_all(response.as_bytes()).await;
                    let _ = socket.shutdown().await;
                });
            }
        });

        StreamHost { base, seen }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    fn requests(&self) -> Vec<String> {
        self.seen.lock().unwrap().iter().map(|(target, _)| target.clone()).collect()
    }

    fn headers_for(&self, target: &str) -> Vec<String> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .find(|(seen, _)| seen == target)
            .map(|(_, headers)| headers.clone())
            .unwrap_or_default()
    }
}

const MEDIA_PLAYLIST: &str = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXTINF:6.0,\nseg0.ts\n#EXTINF:6.0,\nseg1.ts\n#EXT-X-ENDLIST\n";

/// A host with one working HLS stream at `/hls/master.m3u8`.
async fn host_with_good_stream() -> StreamHost {
    StreamHost::start(vec![
        ("/hls/master.m3u8", ok("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000\n720/index.m3u8\n")),
        ("/hls/720/index.m3u8", ok(MEDIA_PLAYLIST)),
        ("/hls/720/seg0.ts", ok("segment-bytes")),
    ])
    .await
}

fn hls(url: String) -> StreamItem {
    StreamItem::new(url, "hls".to_string(), Some("auto".to_string()), Some("sub".to_string()), None, true)
}

// ---------------------------------------------------------------- in-process providers

#[derive(Clone)]
enum Listing {
    Episodes(Vec<f64>),
    Fail(AppError),
    /// Never answers within any budget.
    Hang,
}

struct MockProvider {
    name: &'static str,
    dub: bool,
    by_number: bool,
    listing: Listing,
    sources: Result<Vec<StreamItem>, AppError>,
    delay: Duration,
    list_calls: AtomicUsize,
    source_calls: AtomicUsize,
    /// The titles of every listing request, in order.
    titles_seen: Mutex<Vec<String>>,
    paused: bool,
    /// Returned by the first listing request only; later ones answer as `listing` says.
    first_listing_error: Mutex<Option<AppError>>,
}

impl MockProvider {
    fn new(name: &'static str, sources: Result<Vec<StreamItem>, AppError>) -> MockProvider {
        MockProvider {
            name,
            dub: false,
            by_number: false,
            listing: Listing::Episodes(vec![1.0, 2.0, 3.0]),
            sources,
            delay: Duration::ZERO,
            list_calls: AtomicUsize::new(0),
            source_calls: AtomicUsize::new(0),
            titles_seen: Mutex::new(Vec::new()),
            paused: false,
            first_listing_error: Mutex::new(None),
        }
    }

    fn list_calls(&self) -> usize {
        self.list_calls.load(Ordering::SeqCst)
    }

    fn source_calls(&self) -> usize {
        self.source_calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl AnimeProvider for MockProvider {
    fn allows_private_network(&self) -> bool {
        true // its test streams are served on loopback
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn supports_dub(&self) -> bool {
        self.dub
    }

    fn paused(&self) -> bool {
        self.paused
    }

    fn episode_by_number(&self, query: &AnimeQuery, number: f64) -> Option<EpisodeItem> {
        self.by_number.then(|| {
            EpisodeItem::new(format!("{}-{}", query.anilist_id, number), number, None, None, false)
        })
    }

    async fn get_episodes(&self, query: &AnimeQuery) -> Result<ProviderData, AppError> {
        self.list_calls.fetch_add(1, Ordering::SeqCst);
        self.titles_seen.lock().unwrap().extend(query.titles.iter().cloned());
        if let Some(err) = self.first_listing_error.lock().unwrap().take() {
            return Err(err);
        }
        match &self.listing {
            Listing::Fail(err) => Err(err.clone()),
            Listing::Hang => {
                tokio::time::sleep(Duration::from_secs(24 * 3600)).await;
                Err(AppError::Other("hung".into()))
            }
            Listing::Episodes(numbers) => {
                let list: Vec<EpisodeItem> = numbers
                    .iter()
                    .map(|n| EpisodeItem::new(format!("{}|{}", self.name, n), *n, None, None, false))
                    .collect();
                Ok(ProviderData {
                    name: self.name.to_string(),
                    dub: if self.dub { list.clone() } else { Vec::new() },
                    sub: list,
                })
            }
        }
    }

    async fn get_sources(&self, _episode: &EpisodeItem, _category: Category) -> Result<SourcesResult, AppError> {
        self.source_calls.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(self.delay).await;
        self.sources.clone().map(SourcesResult::new)
    }
}

fn manager_of(providers: &[Arc<MockProvider>]) -> ProviderManager {
    ProviderManager::with_providers(
        providers.iter().map(|p| p.clone() as Arc<dyn AnimeProvider>).collect(),
    )
}

async fn sources(
    manager: &ProviderManager,
    episode: f64,
    category: &str,
    preferred: Option<&str>,
) -> Result<SourcesResult, AppError> {
    manager
        .get_sources_for_episode(21, Some(21), episode, category, Some("One Piece".to_string()), preferred)
        .await
}

/// The plain-words first line of a failure message.
fn headline(message: &str) -> &str {
    message.split('\n').next().unwrap_or_default()
}

/// The per-provider list under it, shown behind Details.
fn details(message: &str) -> &str {
    message.split_once('\n').map_or("", |(_, rest)| rest)
}

fn failure_message(result: Result<SourcesResult, AppError>) -> String {
    match result {
        Err(AppError::SourcesUnavailable(message)) => message,
        other => panic!("expected a per-provider failure message, got {:?}", other),
    }
}

// ---------------------------------------------------------------- playlist URL handling

// Joining entries against the playlist URL is checked end to end by the loopback test below.
#[test]
fn first_playlist_entry_skips_tags_and_blanks() {
    assert_eq!(first_playlist_uri("#EXTM3U\n\n#EXTINF:6,\n  seg0.ts  \nseg1.ts\n"), Some("seg0.ts"));
    assert_eq!(first_playlist_uri("#EXTM3U\n#EXT-X-ENDLIST\n"), None);
}

#[test]
fn failures_are_grouped_by_reason() {
    let failures = vec![
        ("bonk".to_string(), "timed out".to_string()),
        ("SiteK".to_string(), "HTTP 403 from example.org".to_string()),
        ("kiwi".to_string(), "timed out".to_string()),
    ];
    assert_eq!(
        summarize_failures(&failures),
        "bonk, kiwi: timed out; SiteK: HTTP 403 from example.org"
    );
    assert_eq!(summarize_failures(&[]), "");
}

// ---------------------------------------------------------------- stream verification

#[tokio::test]
async fn hls_with_root_relative_and_query_urls_verifies() {
    let host = StreamHost::start(vec![
        ("/a/b/master.m3u8?token=x/y", ok("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\n/proxy/variant.m3u8?id=7\n")),
        ("/proxy/variant.m3u8?id=7", ok(MEDIA_PLAYLIST)),
        ("/proxy/seg0.ts", ok("bytes")),
    ])
    .await;

    assert!(verify_stream_segment(&hls(host.url("/a/b/master.m3u8?token=x/y")), true).await);
    assert_eq!(
        host.requests(),
        vec!["/a/b/master.m3u8?token=x/y", "/proxy/variant.m3u8?id=7", "/proxy/seg0.ts"]
    );
}

#[tokio::test]
async fn media_playlist_without_master_verifies_and_dead_segments_fail() {
    let host = StreamHost::start(vec![
        ("/live/index.m3u8", ok(MEDIA_PLAYLIST)),
        ("/live/seg0.ts", ok("bytes")),
        ("/dead/index.m3u8", ok(MEDIA_PLAYLIST)),
        ("/embed/page", ok("<html>an embed page, not a playlist</html>")),
    ])
    .await;

    assert!(verify_stream_segment(&hls(host.url("/live/index.m3u8")), true).await);
    assert!(!verify_stream_segment(&hls(host.url("/dead/index.m3u8")), true).await, "segment is a 404");
    assert!(!verify_stream_segment(&hls(host.url("/embed/page")), true).await, "HTML is not a playlist");
    assert!(!verify_stream_segment(&hls(host.url("/missing.m3u8")), true).await);
    assert!(!verify_stream_segment(&hls("ftp://example/x.m3u8".to_string()), true).await);
}

#[tokio::test]
async fn mp4_check_follows_relative_redirects_with_one_referer() {
    let host = StreamHost::start(vec![
        ("/play/1/video.mp4", redirect("/files/real.mp4")),
        ("/files/real.mp4", redirect("final.mp4")),
        ("/files/final.mp4", ok("bytes")),
    ])
    .await;

    let mut stream = StreamItem::new(
        host.url("/play/1/video.mp4"),
        "mp4".to_string(),
        None,
        None,
        Some("https://site.example/watch".to_string()),
        true,
    );
    let mut custom = HashMap::new();
    custom.insert("Referer".to_string(), "https://site.example/watch".to_string());
    stream.headers = Some(custom);
    stream.origin = Some("https://origin.example".to_string());

    assert!(verify_stream_segment(&stream, true).await);
    assert_eq!(host.requests(), vec!["/play/1/video.mp4", "/files/real.mp4", "/files/final.mp4"]);

    let headers = host.headers_for("/files/final.mp4");
    let referers: Vec<&String> = headers.iter().filter(|h| h.starts_with("referer:")).collect();
    assert_eq!(referers, vec!["referer: https://site.example/watch"], "exactly one Referer per request");
    assert!(headers.contains(&"origin: https://origin.example".to_string()));
    assert!(headers.iter().any(|h| h.starts_with("range: bytes=0-")));
}

#[tokio::test]
async fn verification_puts_the_working_stream_first_and_keeps_the_rest() {
    let host = host_with_good_stream().await;
    let broken = hls(host.url("/gone/master.m3u8"));
    let working = hls(host.url("/hls/master.m3u8"));
    let other = hls(host.url("/also-gone.m3u8"));

    let ordered = verify_streams(vec![broken.clone(), working.clone(), other.clone()], true).await.unwrap();
    assert_eq!(ordered, vec![working, broken.clone(), other.clone()]);

    let reason = verify_streams(vec![broken, other], true).await.unwrap_err();
    assert!(reason.starts_with("HTTP 404"), "unexpected reason: {}", reason);
    assert_eq!(verify_streams(Vec::new(), true).await.unwrap_err(), "no streams");
}

fn file(url: String) -> StreamItem {
    StreamItem::new(url, "mp4".to_string(), None, None, None, true)
}

const CHECK_PAGE: &str = "<!DOCTYPE html><html><head><title>Just a moment...</title></head><body></body></html>";

#[tokio::test]
async fn a_stream_host_that_answers_with_its_anti_bot_page_is_named_as_such() {
    let check = Route { status: 403, headers: vec![("Content-Type", "text/html".to_string())], body: CHECK_PAGE.to_string() };
    let mitigated = Route {
        status: 200,
        headers: vec![("cf-mitigated", "challenge".to_string()), ("Content-Type", "text/html".to_string())],
        body: "<html></html>".to_string(),
    };
    let host = StreamHost::start(vec![
        ("/guarded/video.mp4", check.clone()),
        ("/guarded/master.m3u8", check.clone()),
        ("/half/index.m3u8", ok(MEDIA_PLAYLIST)),
        ("/half/seg0.ts", check),
        ("/soft/video.mp4", mitigated),
    ])
    .await;

    for stream in [
        file(host.url("/guarded/video.mp4")),
        hls(host.url("/guarded/master.m3u8")),
        hls(host.url("/half/index.m3u8")),
        file(host.url("/soft/video.mp4")),
    ] {
        let reason = verify_streams(vec![stream.clone()], true).await.unwrap_err();
        assert_eq!(reason, "127.0.0.1 answered with its anti-bot check", "{}", stream.url);
    }
    // An ordinary refusal keeps its status.
    let reason = verify_streams(vec![file(host.url("/nowhere.mp4"))], true).await.unwrap_err();
    assert_eq!(reason, "HTTP 404 from 127.0.0.1");
}

#[tokio::test]
async fn a_web_page_is_not_accepted_as_a_video() {
    let page = |content_type: &str| Route {
        status: 200,
        headers: vec![("Content-Type", content_type.to_string())],
        body: "\n <!DOCTYPE html><html><body>Download will start soon</body></html>".to_string(),
    };
    let disguised_segment = Route {
        status: 200,
        headers: vec![("Content-Type", "text/html".to_string())],
        body: "G@\u{11}\u{10} transport stream bytes".to_string(),
    };
    let host = StreamHost::start(vec![
        ("/page/video.mp4", page("text/html; charset=utf-8")),
        ("/mislabelled/video.mp4", page("video/mp4")),
        ("/real/video.mp4", Route { status: 206, headers: vec![("Content-Type", "video/mp4".to_string())], body: "\0\0\0 ftypisom".to_string() }),
        ("/page/index.m3u8", ok(MEDIA_PLAYLIST)),
        ("/page/seg0.ts", page("text/html")),
        ("/odd/index.m3u8", ok(MEDIA_PLAYLIST)),
        ("/odd/seg0.ts", disguised_segment),
        ("/embed.m3u8", page("text/html")),
    ])
    .await;

    for path in ["/page/video.mp4", "/mislabelled/video.mp4"] {
        let reason = verify_streams(vec![file(host.url(path))], true).await.unwrap_err();
        assert_eq!(reason, "127.0.0.1 answered with a web page instead of a video", "{}", path);
    }
    let reason = verify_streams(vec![hls(host.url("/page/index.m3u8"))], true).await.unwrap_err();
    assert_eq!(reason, "127.0.0.1 answered with a web page instead of a video");
    let reason = verify_streams(vec![hls(host.url("/embed.m3u8"))], true).await.unwrap_err();
    assert_eq!(reason, "127.0.0.1 answered with a web page instead of a playlist");

    assert!(verify_stream_segment(&file(host.url("/real/video.mp4")), true).await);
    // Media sent under a text type is still media.
    assert!(verify_stream_segment(&hls(host.url("/odd/index.m3u8")), true).await);
}

// ---------------------------------------------------------------- racing and reporting

#[tokio::test]
async fn first_verified_provider_wins_regardless_of_position() {
    let host = host_with_good_stream().await;
    let good = vec![hls(host.url("/hls/master.m3u8"))];

    let mut slow = MockProvider::new("slow-first", Ok(good.clone()));
    slow.delay = Duration::from_secs(6);
    let slow = Arc::new(slow);
    let failing = Arc::new(MockProvider::new("failing", Err(AppError::Network("HTTP 500 from x".into()))));
    let fast = Arc::new(MockProvider::new("fast-last", Ok(good)));
    let manager = manager_of(&[slow.clone(), failing.clone(), fast.clone()]);

    let started = Instant::now();
    let result = sources(&manager, 2.0, "sub", None).await.expect("a source");
    assert!(started.elapsed() < Duration::from_secs(4), "the slow provider held the result back");
    assert_eq!(result.provider.as_deref(), Some("fast-last"));
    assert_eq!(result.streams.len(), 1);

    // "auto" and an empty preference mean the same as no preference.
    assert_eq!(sources(&manager, 2.0, "sub", Some("auto")).await.unwrap().provider.as_deref(), Some("fast-last"));
    assert_eq!(sources(&manager, 2.0, "sub", Some("")).await.unwrap().provider.as_deref(), Some("fast-last"));
}

#[tokio::test]
async fn an_automatic_lookup_skips_a_paused_provider_but_it_can_still_be_picked() {
    let host = host_with_good_stream().await;
    let good = vec![hls(host.url("/hls/master.m3u8"))];
    let mut broken = MockProvider::new("paused-first", Ok(good.clone()));
    broken.paused = true;
    let broken = Arc::new(broken);
    let mut working = MockProvider::new("working", Ok(good));
    working.delay = Duration::from_millis(300);
    let working = Arc::new(working);
    let manager = manager_of(&[broken.clone(), working.clone()]);

    let result = sources(&manager, 2.0, "sub", None).await.expect("a source");
    assert_eq!(result.provider.as_deref(), Some("working"));
    assert_eq!(broken.list_calls() + broken.source_calls(), 0, "the paused provider was asked");

    let picked = sources(&manager, 2.0, "sub", Some("paused-first")).await.expect("picked by name");
    assert_eq!(picked.provider.as_deref(), Some("paused-first"));
}

#[tokio::test]
async fn paused_providers_are_still_asked_when_nothing_else_is_installed() {
    let host = host_with_good_stream().await;
    let mut only = MockProvider::new("only-paused", Ok(vec![hls(host.url("/hls/master.m3u8"))]));
    only.paused = true;
    let manager = manager_of(&[Arc::new(only)]);
    let result = sources(&manager, 2.0, "sub", None).await.expect("a source");
    assert_eq!(result.provider.as_deref(), Some("only-paused"));
}

#[tokio::test]
async fn preferred_provider_is_the_only_one_tried() {
    english_ui();
    let host = host_with_good_stream().await;
    let good = vec![hls(host.url("/hls/master.m3u8"))];
    let first = Arc::new(MockProvider::new("first", Ok(good.clone())));
    let second = Arc::new(MockProvider::new("second", Ok(good)));
    let manager = manager_of(&[first.clone(), second.clone()]);

    let result = sources(&manager, 1.0, "sub", Some("SECOND")).await.expect("a source");
    assert_eq!(result.provider.as_deref(), Some("second"));
    assert_eq!(first.list_calls() + first.source_calls(), 0, "the other provider must stay untouched");

    // A server that is gone: a plain first line the player can translate, the raw reason under it.
    let message = failure_message(sources(&manager, 1.0, "sub", Some("nope")).await);
    assert_eq!(headline(&message), "The server “nope” is no longer available. Choose another server.");
    assert!(details(&message).contains("Unknown provider 'nope'"), "{}", message);
}

#[tokio::test]
async fn every_failure_is_reported_with_its_reason() {
    english_ui();
    let host = host_with_good_stream().await;
    let unplayable = Arc::new(MockProvider::new("unplayable", Ok(vec![hls(host.url("/gone.m3u8"))])));
    let blocked = Arc::new(MockProvider::new("blocked", Err(AppError::CaptchaRequired)));
    let waiting = Arc::new(MockProvider::new(
        "waiting",
        Err(AppError::VerificationRequired {
            site: "site".into(),
            origin: "https://www.site.example".into(),
        }),
    ));
    let erroring = Arc::new(MockProvider::new("erroring", Err(AppError::Network("HTTP 403 from cdn.example".into()))));
    let erroring_too = Arc::new(MockProvider::new("erroring-too", Err(AppError::Network("HTTP 403 from cdn.example".into()))));
    let mut missing = MockProvider::new("missing", Ok(Vec::new()));
    missing.listing = Listing::Episodes(Vec::new());
    let missing = Arc::new(missing);
    let manager = manager_of(&[unplayable, blocked, waiting, erroring, erroring_too, missing]);

    let message = failure_message(sources(&manager, 2.0, "sub", None).await);
    // A site waiting for Verify is what the user can act on first.
    assert_eq!(headline(&message), explain_failure(&FailureKind::Verification, &Category::Sub));
    let message = details(&message).to_string();
    assert!(message.starts_with("No source found. "), "{}", message);
    assert!(message.contains("unplayable: stream check failed: HTTP 404"), "{}", message);
    assert!(message.contains("blocked: blocked by anti-bot check"), "{}", message);
    assert!(message.contains("waiting: needs verification"), "{}", message);
    assert!(message.contains("erroring, erroring-too: HTTP 403 from cdn.example"), "{}", message);
    assert!(message.contains("missing: anime not found"), "{}", message);

    let message = failure_message(sources(&manager, 99.0, "sub", Some("erroring")).await);
    assert_eq!(details(&message), "No source found. erroring: episode 99 not listed");
    assert_eq!(headline(&message), "No installed extension has this episode.");
}

#[tokio::test]
async fn dub_requests_only_reach_providers_with_a_dub() {
    english_ui();
    let host = host_with_good_stream().await;
    let good = vec![hls(host.url("/hls/master.m3u8"))];
    let sub_only = Arc::new(MockProvider::new("sub-only", Ok(good.clone())));
    let mut dubbed = MockProvider::new("dubbed", Ok(good));
    dubbed.dub = true;
    let dubbed = Arc::new(dubbed);

    let manager = manager_of(&[sub_only.clone(), dubbed.clone()]);
    let result = sources(&manager, 1.0, "dub", None).await.expect("a dub source");
    assert_eq!(result.provider.as_deref(), Some("dubbed"));
    assert_eq!(sub_only.list_calls() + sub_only.source_calls(), 0);

    let only_sub = manager_of(std::slice::from_ref(&sub_only));
    let message = failure_message(sources(&only_sub, 1.0, "dub", None).await);
    assert_eq!(details(&message), "No source found. sub-only: no dub");
    assert_eq!(headline(&message), "No installed extension has this episode in dub.");
}

#[test]
fn an_episode_listing_has_room_for_an_extensions_search_and_episode_list() {
    use anix_lib::plugins::provider::{EPISODES_TIMEOUT, SEARCH_TIMEOUT};
    // The listing runs one search and one findEpisodes call in a row, each up to its own limit.
    assert!(anix_lib::providers::manager::EPISODES_TIMEOUT >= SEARCH_TIMEOUT + EPISODES_TIMEOUT);
}

#[tokio::test]
async fn episode_lists_are_cached_per_provider_and_anime() {
    let host = host_with_good_stream().await;
    let provider = Arc::new(MockProvider::new("cached", Ok(vec![hls(host.url("/hls/master.m3u8"))])));
    let manager = manager_of(std::slice::from_ref(&provider));

    let listed = manager.get_all_episodes(21, Some(21), Some("One Piece".to_string())).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].sub.len(), 3);

    sources(&manager, 1.0, "sub", None).await.expect("first play");
    sources(&manager, 2.0, "sub", None).await.expect("second play");
    assert_eq!(provider.list_calls(), 1, "a play request must reuse the cached episode list");
    assert_eq!(provider.source_calls(), 2);

    // Another anime is a different cache entry.
    manager.get_all_episodes(22, None, Some("Other".to_string())).await.unwrap();
    assert_eq!(provider.list_calls(), 2);
}

#[tokio::test]
async fn number_addressed_providers_skip_the_episode_list() {
    let host = host_with_good_stream().await;
    let mut by_number = MockProvider::new("by-number", Ok(vec![hls(host.url("/hls/master.m3u8"))]));
    by_number.by_number = true;
    let by_number = Arc::new(by_number);
    let manager = manager_of(std::slice::from_ref(&by_number));

    assert!(manager.is_number_addressed("by-number"));
    let result = sources(&manager, 1234.0, "sub", None).await.expect("a source");
    assert_eq!(result.provider.as_deref(), Some("by-number"));

    let listed = manager.get_all_episodes(21, None, None).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].sub.is_empty() && listed[0].dub.is_empty());
    assert_eq!(by_number.list_calls(), 0);
}

#[tokio::test]
async fn an_unreachable_site_is_deprioritised_but_never_locked_out() {
    let host = host_with_good_stream().await;
    let mut down = MockProvider::new("down", Ok(Vec::new()));
    down.listing = Listing::Fail(AppError::Unreachable("down.example: connection refused".into()));
    let down = Arc::new(down);
    let manager = manager_of(std::slice::from_ref(&down));

    let first = failure_message(sources(&manager, 1.0, "sub", None).await);
    assert!(first.contains("down: connection failed (down.example: connection refused)"), "{}", first);
    assert_eq!(down.list_calls(), 1);

    // Still cooling down, but it is the only provider, so the retry must try it again.
    let second = failure_message(sources(&manager, 1.0, "sub", None).await);
    assert!(second.contains("down: connection failed"), "{}", second);
    assert_eq!(down.list_calls(), 2);

    // The episode list leaves a cooling-down provider out instead of waiting on it.
    let up = Arc::new(MockProvider::new("up", Ok(vec![hls(host.url("/hls/master.m3u8"))])));
    let mixed = manager_of(&[down.clone(), up.clone()]);
    failure_message(sources(&mixed, 99.0, "sub", None).await);
    let calls_before = down.list_calls();
    let listed = mixed.get_all_episodes(21, None, Some("One Piece".to_string())).await.unwrap();
    assert_eq!(listed.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), vec!["up"]);
    assert_eq!(down.list_calls(), calls_before);

    // A failure that is not connection-level never triggers the cooldown.
    let mut flaky = MockProvider::new("flaky", Ok(Vec::new()));
    flaky.listing = Listing::Fail(AppError::Network("HTTP 503 from flaky.example".into()));
    let flaky = Arc::new(flaky);
    let flaky_manager = manager_of(&[flaky.clone(), up.clone()]);
    for _ in 0..2 {
        let listed = flaky_manager.get_all_episodes(21, None, Some("One Piece".to_string())).await.unwrap();
        assert_eq!(listed.len(), 1);
    }
    assert_eq!(flaky.list_calls(), 2);
}

#[tokio::test]
async fn trying_all_servers_again_asks_a_cooling_down_site_at_once_and_skips_the_excluded_one() {
    // Arrange: "back" fails to connect once (its site cools down), then answers; "up" always answers.
    let host = host_with_good_stream().await;
    let back = MockProvider::new("back", Ok(vec![hls(host.url("/hls/master.m3u8"))]));
    *back.first_listing_error.lock().unwrap() = Some(AppError::Unreachable("back.example: connection refused".into()));
    let back = Arc::new(back);
    let up = Arc::new(MockProvider::new("up", Ok(vec![hls(host.url("/hls/master.m3u8"))])));
    let manager = manager_of(&[back.clone(), up.clone()]);
    let first = sources(&manager, 1.0, "sub", None).await.expect("a source");
    assert_eq!(first.provider.as_deref(), Some("up"));
    assert_eq!(back.list_calls(), 1);

    // A plain lookup leaves the cooling-down site for after the race, which "up" wins.
    let plain = sources(&manager, 1.0, "sub", None).await.expect("a source");
    assert_eq!(plain.provider.as_deref(), Some("up"));
    assert_eq!(back.list_calls(), 1);

    // Act: try all servers again, nothing excluded.
    let retried = manager
        .retry_sources_for_episode(21, Some(21), 1.0, "sub", Some("One Piece".to_string()), &[])
        .await
        .expect("a source");

    // Assert: the cooling-down site was asked in the same race and, first in order, won it.
    assert_eq!(retried.provider.as_deref(), Some("back"));
    assert_eq!(back.list_calls(), 2);

    // The server playing now is left out; with every server left out there is nobody to ask.
    let other = manager
        .retry_sources_for_episode(21, Some(21), 1.0, "sub", Some("One Piece".to_string()), &["back".to_string()])
        .await
        .expect("a source");
    assert_eq!(other.provider.as_deref(), Some("up"));
    let none = manager
        .retry_sources_for_episode(21, Some(21), 1.0, "sub", None, &["back".to_string(), "up".to_string()])
        .await;
    assert!(matches!(none, Err(AppError::SourcesUnavailable(ref m)) if m == anix_lib::providers::manager::NO_OTHER_PROVIDER_MESSAGE), "{:?}", none.err());
}

#[tokio::test(start_paused = true)]
async fn a_listing_that_runs_out_of_time_is_skipped_by_the_next_page_opened() {
    let mut hung = MockProvider::new("hung", Ok(Vec::new()));
    hung.listing = Listing::Hang;
    let hung = Arc::new(hung);
    let up = Arc::new(MockProvider::new("up", Ok(Vec::new())));
    let manager = manager_of(&[hung.clone(), up.clone()]);

    let listed = manager.get_all_episodes(21, None, Some("One Piece".to_string())).await.unwrap();
    assert_eq!(listed.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), vec!["up"]);
    assert_eq!(hung.list_calls(), 1);

    // Another page right after does not wait on the same site again.
    let listed = manager.get_all_episodes(22, None, Some("Other".to_string())).await.unwrap();
    assert_eq!(listed.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), vec!["up"]);
    assert_eq!(hung.list_calls(), 1);
}

// ---------------------------------------------------------------- in-app browser sessions

static GUARDED_SITE: SiteSpec = SiteSpec {
    key: "guarded",
    label: "Guarded",
    origins: &["https://guarded.example"],
};

/// A provider whose site refuses the plain client: it lists and delivers only when it may
/// start an in-app browser session, and records how far each call was allowed to go.
struct GuardedProvider {
    streams: Vec<StreamItem>,
    /// What it answers once a session may be started.
    with_session: Result<(), AppError>,
    calls: Mutex<Vec<(&'static str, SessionUse)>>,
}

impl GuardedProvider {
    fn new(streams: Vec<StreamItem>, with_session: Result<(), AppError>) -> Arc<GuardedProvider> {
        Arc::new(GuardedProvider { streams, with_session, calls: Mutex::new(Vec::new()) })
    }

    fn calls(&self) -> Vec<(&'static str, SessionUse)> {
        self.calls.lock().unwrap().clone()
    }

    fn answer(&self, call: &'static str, access: SessionUse) -> Result<(), AppError> {
        self.calls.lock().unwrap().push((call, access));
        match access {
            SessionUse::Existing => Err(AppError::CaptchaRequired),
            SessionUse::Create => self.with_session.clone(),
        }
    }
}

#[async_trait]
impl AnimeProvider for GuardedProvider {
    fn allows_private_network(&self) -> bool {
        true // its test streams are served on loopback
    }

    fn name(&self) -> &'static str {
        "guarded"
    }

    fn session_site(&self) -> Option<&'static SiteSpec> {
        Some(&GUARDED_SITE)
    }

    async fn get_episodes(&self, query: &AnimeQuery) -> Result<ProviderData, AppError> {
        self.get_episodes_with(query, SessionUse::Existing).await
    }

    async fn get_sources(&self, episode: &EpisodeItem, category: Category) -> Result<SourcesResult, AppError> {
        self.get_sources_with(episode, category, SessionUse::Existing).await
    }

    async fn get_episodes_with(&self, _query: &AnimeQuery, access: SessionUse) -> Result<ProviderData, AppError> {
        self.answer("episodes", access)?;
        Ok(ProviderData {
            name: "guarded".to_string(),
            sub: vec![EpisodeItem::new("guarded|1".to_string(), 1.0, None, None, false)],
            dub: Vec::new(),
        })
    }

    async fn get_sources_with(
        &self,
        _episode: &EpisodeItem,
        _category: Category,
        access: SessionUse,
    ) -> Result<SourcesResult, AppError> {
        self.answer("sources", access)?;
        Ok(SourcesResult::new(self.streams.clone()))
    }
}

fn with_guarded(guarded: &Arc<GuardedProvider>, others: &[Arc<MockProvider>]) -> ProviderManager {
    let mut providers: Vec<Arc<dyn AnimeProvider>> = vec![guarded.clone()];
    providers.extend(others.iter().map(|p| p.clone() as Arc<dyn AnimeProvider>));
    ProviderManager::with_providers(providers)
}

#[tokio::test]
async fn a_provider_picked_by_name_may_start_its_session() {
    let host = host_with_good_stream().await;
    let guarded = GuardedProvider::new(vec![hls(host.url("/hls/master.m3u8"))], Ok(()));
    let manager = with_guarded(&guarded, &[]);

    let result = sources(&manager, 1.0, "sub", Some("guarded")).await.expect("a source");
    assert_eq!(result.provider.as_deref(), Some("guarded"));
    assert_eq!(
        guarded.calls(),
        vec![("episodes", SessionUse::Create), ("sources", SessionUse::Create)]
    );
}

#[tokio::test]
async fn a_background_lookup_that_finds_a_source_starts_no_session() {
    let host = host_with_good_stream().await;
    let stream = vec![hls(host.url("/hls/master.m3u8"))];
    let guarded = GuardedProvider::new(stream.clone(), Ok(()));
    let open = Arc::new(MockProvider::new("open", Ok(stream)));
    let manager = with_guarded(&guarded, &[open]);

    let result = sources(&manager, 1.0, "sub", None).await.expect("a source");
    assert_eq!(result.provider.as_deref(), Some("open"));
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(guarded.calls().iter().all(|(_, access)| *access == SessionUse::Existing), "{:?}", guarded.calls());
}

#[tokio::test]
async fn a_session_is_started_as_the_last_resort_when_nothing_else_delivered() {
    let host = host_with_good_stream().await;
    let guarded = GuardedProvider::new(vec![hls(host.url("/hls/master.m3u8"))], Ok(()));
    // Refused as well, but with no session to fall back on: asked once and not again.
    let blocked = Arc::new(MockProvider::new("blocked", Err(AppError::CaptchaRequired)));
    let erroring = Arc::new(MockProvider::new("erroring", Err(AppError::Network("HTTP 500 from x".into()))));
    let manager = with_guarded(&guarded, &[blocked.clone(), erroring.clone()]);

    let result = sources(&manager, 1.0, "sub", None).await.expect("a source from the last resort");
    assert_eq!(result.provider.as_deref(), Some("guarded"));
    assert_eq!(
        guarded.calls(),
        vec![
            ("episodes", SessionUse::Existing),
            ("episodes", SessionUse::Create),
            ("sources", SessionUse::Create)
        ]
    );
    assert_eq!((blocked.source_calls(), erroring.source_calls()), (1, 1));
}

#[tokio::test]
async fn a_failed_last_resort_reports_what_the_session_found() {
    let waiting = AppError::VerificationRequired {
        site: "guarded".into(),
        origin: "https://guarded.example".into(),
    };
    let guarded = GuardedProvider::new(Vec::new(), Err(waiting));
    let blocked = Arc::new(MockProvider::new("blocked", Err(AppError::CaptchaRequired)));
    let manager = with_guarded(&guarded, &[blocked]);

    let message = failure_message(sources(&manager, 1.0, "sub", None).await);
    assert_eq!(
        details(&message),
        "No source found. guarded: needs verification; blocked: blocked by anti-bot check"
    );
    // The last resort ran once; it is not repeated for an answer that is itself a refusal.
    assert_eq!(
        guarded.calls(),
        vec![("episodes", SessionUse::Existing), ("episodes", SessionUse::Create)]
    );
}

#[tokio::test]
async fn listing_episodes_never_starts_a_session() {
    let guarded = GuardedProvider::new(Vec::new(), Ok(()));
    let open = Arc::new(MockProvider::new("open", Ok(Vec::new())));
    let manager = with_guarded(&guarded, &[open]);

    let listed = manager.get_all_episodes(21, Some(21), Some("One Piece".to_string())).await.unwrap();
    let names: Vec<&str> = listed.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["open"]);
    assert_eq!(guarded.calls(), vec![("episodes", SessionUse::Existing)]);
}

// ---------------------------------------------------------------- failures in plain words

#[test]
fn failure_reasons_are_classified() {
    use FailureKind::*;
    let cases: [(&str, FailureKind); 13] = [
        ("needs verification", Verification),
        ("blocked by anti-bot check", Verification),
        ("stream check failed: HTTP 404 from cdn.example", Removed),
        ("StreamWish: the server 'StreamWish' has no copy of this episode", Removed),
        ("Vidmoly: not found on vidmoly.biz; Rumble: no Rumble player for this episode", Removed),
        ("the video was removed from Voe", Removed),
        (
            "no supported player for this episode; this extension can't read the video hosts host-a.example, fs.host-b.example",
            UnreadableHost("host-a.example, fs.host-b.example".to_string()),
        ),
        ("search timed out", TooSlow),
        ("connection failed (host-c.example: Connection reset by peer (os error 104))", Unreachable),
        ("anime not found", NotListed),
        ("episode 99 not listed", NotListed),
        ("findEpisodeServer returned something odd", Other),
        ("refused by the site (HTTP 403, automated access not allowed)", Refused),
    ];
    for (reason, kind) in cases {
        assert_eq!(classify_reason(reason), kind, "{}", reason);
    }
}

#[test]
fn a_refusal_has_its_own_headline_and_code() {
    let text = "Network error: refused by the site (HTTP 403, automated access not allowed)";
    assert_eq!(classify_reason(text), FailureKind::Refused);
    assert_eq!(anix_lib::error::code_for_message(text), "NET-403");
    let failures = vec![("p".to_string(), text.to_string()), ("q".to_string(), "needs verification".to_string())];
    assert_eq!(main_failure(&failures), FailureKind::Verification);
    assert_eq!(main_failure(&failures[..1]), FailureKind::Refused);
}

#[test]
fn the_reason_shown_is_the_one_the_user_can_act_on() {
    let failures = |reasons: &[&str]| -> Vec<(String, String)> {
        reasons.iter().enumerate().map(|(i, r)| (format!("p{}", i), r.to_string())).collect()
    };
    assert_eq!(main_failure(&failures(&["episode 2 not listed", "timed out"])), FailureKind::TooSlow);
    assert_eq!(main_failure(&failures(&["anime not found", "no dub"])), FailureKind::NotListed);
    assert_eq!(
        main_failure(&failures(&["timed out", "HTTP 410 from host.example", "needs verification"])),
        FailureKind::Verification
    );
    assert_eq!(main_failure(&[]), FailureKind::Other);
    assert!(explain_failure(&FailureKind::UnreadableHost("host-a.example".into()), &Category::Sub).contains("host-a.example"));
}

#[tokio::test]
async fn a_removed_video_is_named_in_the_first_line() {
    english_ui();
    let gone = Arc::new(MockProvider::new("gone", Err(AppError::Network("HTTP 404 from cdn.example".into()))));
    let manager = manager_of(&[gone]);
    let message = failure_message(sources(&manager, 1.0, "sub", None).await);
    assert_eq!(headline(&message), "The site removed this video.");
    assert_eq!(details(&message), "No source found. gone: HTTP 404 from cdn.example");
}

// ---------------------------------------------------------------- the user's server order

#[test]
fn providers_follow_the_users_order_and_unnamed_ones_keep_theirs() {
    let named = |names: &[&'static str]| -> Vec<Arc<dyn AnimeProvider>> {
        names.iter().map(|n| Arc::new(MockProvider::new(n, Ok(Vec::new()))) as Arc<dyn AnimeProvider>).collect()
    };
    let order = vec!["c".to_string(), "A".to_string()];
    let ordered: Vec<&str> = apply_order(named(&["a", "b", "c", "d"]), &order).iter().map(|p| p.name()).collect();
    assert_eq!(ordered, vec!["c", "a", "b", "d"]);
    let untouched: Vec<&str> = apply_order(named(&["a", "b"]), &[]).iter().map(|p| p.name()).collect();
    assert_eq!(untouched, vec!["a", "b"]);
}

#[tokio::test]
async fn an_earlier_provider_wins_over_a_later_one_that_is_only_a_little_faster() {
    let host = host_with_good_stream().await;
    let good = vec![hls(host.url("/hls/master.m3u8"))];
    let mut first = MockProvider::new("first", Ok(good.clone()));
    first.delay = Duration::from_millis(250);
    let first = Arc::new(first);
    let second = Arc::new(MockProvider::new("second", Ok(good)));
    let manager = manager_of(&[first, second]);
    let result = sources(&manager, 1.0, "sub", None).await.expect("a source");
    assert_eq!(result.provider.as_deref(), Some("first"));
}

// ---------------------------------------------------------------- other names of a show

#[tokio::test]
async fn titles_from_the_catalogue_reach_the_extensions() {
    let provider = Arc::new(MockProvider::new("named", Ok(Vec::new())));
    let hints: HintSource = Arc::new(|_id| {
        Box::pin(async {
            // What the catalogue gives from MyAnimeList while AniList is down.
            Ok(MediaHint {
                id_mal: Some(40748),
                titles: vec!["Jujutsu Kaisen".into(), "Sorcery Fight".into(), "JJK".into()],
                english: Some("Jujutsu Kaisen".into()),
                year: Some(2020),
                episodes: Some(24),
                format: Some("TV".into()),
            })
        })
    });
    let manager = ProviderManager::with_providers_and_hints(vec![provider.clone() as Arc<dyn AnimeProvider>], hints);
    manager.get_all_episodes(113415, None, Some("Jujutsu Kaisen".to_string())).await.unwrap();
    let seen = provider.titles_seen.lock().unwrap().clone();
    assert_eq!(seen, vec!["Jujutsu Kaisen", "Sorcery Fight", "JJK"]);
}

#[tokio::test]
async fn a_lookup_reports_each_extension_while_it_runs() {
    use anix_lib::providers::manager::{set_progress_sink, LookupProgress};
    static SEEN: Mutex<Vec<LookupProgress>> = Mutex::new(Vec::new());
    set_progress_sink(Arc::new(|step| SEEN.lock().unwrap().push(step)));

    let host = host_with_good_stream().await;
    let failing = Arc::new(MockProvider::new("progress-failing", Err(AppError::Network("HTTP 500 from x".into()))));
    let mut working = MockProvider::new("progress-working", Ok(vec![hls(host.url("/hls/master.m3u8"))]));
    working.delay = Duration::from_millis(200);
    let manager = manager_of(&[failing, Arc::new(working)]);
    let result = sources(&manager, 2.0, "sub", None).await.expect("a source");
    assert_eq!(result.provider.as_deref(), Some("progress-working"));

    // Other tests of this file may report at the same time; only this lookup's steps count.
    let steps: Vec<(String, &str)> = SEEN
        .lock()
        .unwrap()
        .iter()
        .filter(|s| s.episode == 2.0 && s.provider.starts_with("progress-"))
        .map(|s| {
            assert_eq!((s.anilist_id, s.category), (21, "sub"));
            (s.provider.clone(), s.state)
        })
        .collect();
    let of = |name: &str| steps.iter().filter(|(p, _)| p == name).map(|(_, s)| *s).collect::<Vec<_>>();
    assert_eq!(of("progress-failing"), ["asking", "failed"]);
    assert_eq!(of("progress-working"), ["asking", "found"]);
}

#[tokio::test]
async fn the_resolution_order_never_puts_an_unchecked_stream_before_the_verified_one() {
    english_ui();
    let host = host_with_good_stream().await;
    let mut dead = hls(host.url("/dead/master.m3u8"));
    dead.quality = Some("720p".to_string());
    let mut good = hls(host.url("/hls/master.m3u8"));
    good.quality = Some("1080p".to_string());
    // 720p is wanted and listed first, but it fails its check: the working 1080p must lead.
    let provider = Arc::new(MockProvider::new("one", Ok(vec![dead, good.clone()])));
    let manager = manager_of(&[provider]).with_streaming_resolution("720");
    let found = sources(&manager, 1.0, "sub", None).await.expect("a source");
    assert_eq!(found.streams[0].url, good.url);
}
