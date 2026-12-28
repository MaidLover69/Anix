//! A download's quality counts more than the preferred subtitle kind; watching is unchanged.
//! Loopback hosts and in-process providers only.

mod english_ui;
mod plugin_support;

use anix_lib::db;
use anix_lib::downloads::{self, pick_stream};
use anix_lib::error::AppError;
use anix_lib::models::{AnimeQuery, Category, DownloadRecord, EpisodeItem, ProviderData, SourcesResult, StreamItem};
use anix_lib::plugins::registry::{PluginRegistry, RegistryOptions};
use anix_lib::providers::manager::ProviderManager;
use anix_lib::providers::AnimeProvider;
use async_trait::async_trait;
use english_ui::english_ui;
use plugin_support::{NoSession, Req, Resp, Site};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("anix-quality-test-{}-{}-{}", name, std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}


/// Serves every path: a master playlist for `.m3u8`, otherwise the path itself as the file.
async fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().unwrap());
    downloads::allow_private_origin_for_tests(&base);
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let path = String::from_utf8_lossy(&buf[..n]).split(' ').nth(1).unwrap_or("/").to_string();
                let body = match path.ends_with(".m3u8") {
                    true => "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=5,RESOLUTION=1920x1080\nv.m3u8\n".to_string(),
                    false => path,
                };
                let header = format!("HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = socket.write_all(header.as_bytes()).await;
                let _ = socket.write_all(body.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    base
}

// A site with fixed streams: (path on the loopback host, quality, subtitle kind).
struct Fake {
    name: &'static str,
    base: String,
    streams: Vec<(&'static str, &'static str, &'static str)>,
    delay: Duration,
    calls: AtomicUsize,
}

fn fake(name: &'static str, base: &str, streams: &[(&'static str, &'static str, &'static str)], delay_ms: u64) -> Arc<Fake> {
    let delay = Duration::from_millis(delay_ms);
    Arc::new(Fake { name, base: base.to_string(), streams: streams.to_vec(), delay, calls: AtomicUsize::new(0) })
}

#[async_trait]
impl AnimeProvider for Fake {
    fn name(&self) -> &'static str {
        self.name
    }
    fn supports_dub(&self) -> bool {
        false
    }
    fn allows_private_network(&self) -> bool {
        true
    }
    fn verifies_streams(&self) -> bool {
        true
    }
    fn episode_by_number(&self, query: &AnimeQuery, number: f64) -> Option<EpisodeItem> {
        Some(EpisodeItem::new(format!("{}-{}", query.anilist_id, number), number, None, None, false))
    }
    async fn get_episodes(&self, _query: &AnimeQuery) -> Result<ProviderData, AppError> {
        Ok(ProviderData { name: self.name.to_string(), sub: Vec::new(), dub: Vec::new() })
    }
    async fn get_sources(&self, _episode: &EpisodeItem, _category: Category) -> Result<SourcesResult, AppError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(self.delay).await;
        let streams = self
            .streams
            .iter()
            .map(|(path, quality, kind)| {
                let kind_of_file = if path.ends_with(".m3u8") { "hls" } else { "mp4" };
                let mut s = StreamItem::new(format!("{}/{}", self.base, path), kind_of_file.to_string(), Some(quality.to_string()), Some("sub".to_string()), None, true);
                s.subtitle_variant = Some(kind.to_string());
                s
            })
            .collect();
        Ok(SourcesResult::new(streams))
    }
}

const HARD: &str = "h-sub";
const SOFT: &str = "s-sub";

fn manager(sites: &[Arc<Fake>], pref: &'static str) -> ProviderManager {
    ProviderManager::with_providers(sites.iter().map(|s| s.clone() as Arc<dyn AnimeProvider>).collect())
        .with_variant_preference_source(Arc::new(move || pref.to_string()))
}

fn record(id: &str, quality: &str, provider: &str) -> DownloadRecord {
    DownloadRecord {
        id: id.to_string(),
        anilist_id: 1,
        episode_num: 3.0,
        episode_title: None,
        series_title: "Test Show".to_string(),
        series_cover: None,
        provider: provider.to_string(),
        category: "sub".to_string(),
        quality: quality.to_string(),
        status: db::STATUS_QUEUED.to_string(),
        progress: 0.0,
        file_path: None,
        file_size: None,
        duration_s: Some(4.0),
        error_msg: None,
        created_at: 0,
        updated_at: 0,
        audio_lang: None,
        sub_lang: None,
    }
}

/// Downloads one row and returns the path of the served file that was saved.
async fn download(rec: DownloadRecord, sites: &[Arc<Fake>], pref: &'static str) -> String {
    english_ui();
    downloads::set_retry_wait_for_tests(Duration::from_millis(200));
    let tmp = TempDir::new(&rec.id);
    let pool = db::init_db_in_memory().await.expect("database");
    db::create_download(&pool, &rec).await.expect("row");
    downloads::spawn_queue_under(pool.clone(), downloads::lookup_with(Arc::new(manager(sites, pref))), tmp.path().to_path_buf());
    let start = Instant::now();
    loop {
        let row = db::get_download_by_id(&pool, &rec.id).await.unwrap().expect("row");
        if row.status == db::STATUS_COMPLETED {
            let bytes = std::fs::read(row.file_path.expect("path")).expect("file");
            return String::from_utf8_lossy(&bytes).into_owned();
        }
        assert!(row.status != db::STATUS_FAILED && start.elapsed() < Duration::from_secs(60), "{:?}", row.error_msg);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn the_wanted_height_beats_the_preferred_kind_in_both_directions() {
    let base = serve().await;
    for (id, pref, kind, other) in [("hard-pref", "hard", HARD, SOFT), ("soft-pref", "soft", SOFT, HARD)] {
        let a = fake("a", &base, &[("low.mp4", "720p", kind), ("high.mp4", "1080p", other)], 0);
        assert_eq!(download(record(id, "1080p", "auto"), &[a], pref).await, "/high.mp4", "{pref}");
    }
}

#[tokio::test]
async fn at_the_wanted_height_the_preferred_kind_wins() {
    let base = serve().await;
    for (id, pref, kind, other) in [("same-hard", "hard", HARD, SOFT), ("same-soft", "soft", SOFT, HARD)] {
        let a = fake("a", &base, &[("other.mp4", "1080p", other), ("mine.mp4", "1080p", kind)], 0);
        assert_eq!(download(record(id, "1080p", "auto"), &[a], pref).await, "/mine.mp4", "{pref}");
    }
}

#[tokio::test]
async fn another_provider_with_the_wanted_height_is_used_even_when_it_is_slow() {
    let base = serve().await;
    let a = fake("a", &base, &[("a.mp4", "720p", HARD)], 0);
    // Slower than the race waits, so only a second lookup finds it.
    let b = fake("b", &base, &[("b.mp4", "1080p", SOFT)], 6000);
    assert_eq!(download(record("second", "1080p", "auto"), &[a, b], "hard").await, "/b.mp4");
}

#[tokio::test]
async fn when_nobody_has_the_wanted_height_the_closest_wins_then_the_kind() {
    let base = serve().await;
    let a = fake("a", &base, &[("a.mp4", "480p", HARD)], 0);
    let b = fake("b", &base, &[("b.mp4", "720p", SOFT)], 0);
    assert_eq!(download(record("closest", "1080p", "auto"), &[a, b], "hard").await, "/b.mp4");
    let a = fake("a", &base, &[("soft.mp4", "720p", SOFT)], 0);
    let b = fake("b", &base, &[("hard.mp4", "720p", HARD)], 0);
    assert_eq!(download(record("tie", "1080p", "auto"), &[a, b], "hard").await, "/hard.mp4");
}

#[tokio::test]
async fn a_match_asks_nothing_more_and_a_picked_provider_is_not_left() {
    let base = serve().await;
    let a = fake("a", &base, &[("a.mp4", "1080p", HARD)], 0);
    let b = fake("b", &base, &[("b.mp4", "1080p", HARD)], 0);
    download(record("match", "1080p", "auto"), &[a.clone(), b.clone()], "hard").await;
    assert_eq!((a.calls.load(Ordering::SeqCst), b.calls.load(Ordering::SeqCst)), (1, 1), "one race");

    let a = fake("a", &base, &[("a.mp4", "720p", HARD)], 0);
    let b = fake("b", &base, &[("b.mp4", "1080p", SOFT)], 0);
    assert_eq!(download(record("picked", "1080p", "a"), &[a, b.clone()], "hard").await, "/a.mp4");
    assert_eq!(b.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn an_unstated_hls_height_is_read_from_its_master_playlist() {
    english_ui();
    let base = serve().await;
    let a = fake("a", &base, &[("hard.mp4", "720p", HARD), ("master.m3u8", "auto", SOFT)], 0);
    let found = manager(&[a], "hard")
        .get_sources_for_download(&AnimeQuery::new(1, None, None), 3.0, "sub", None, &[], "1080p")
        .await
        .expect("a source");
    assert!(found.streams[0].url.ends_with("/master.m3u8"));
    assert_eq!(found.streams[0].quality.as_deref(), Some("1080p"));
}

#[tokio::test]
async fn watching_still_puts_the_preferred_kind_first_and_best_means_highest() {
    english_ui();
    let base = serve().await;
    let streams = [("soft.mp4", "1080p", SOFT), ("hard.mp4", "720p", HARD), ("hard1080.mp4", "1080p", HARD)];
    let a = fake("a", &base, &streams[..2], 0);
    let watching = manager(std::slice::from_ref(&a), "hard").with_streaming_resolution("1080");
    let found = watching.get_sources_for_episode(1, None, 3.0, "sub", None, None).await.expect("a source");
    assert!(found.streams[0].url.ends_with("/hard.mp4"));

    let b = fake("b", &base, &streams, 0);
    let found = manager(&[b], "hard").get_sources_for_download(&AnimeQuery::new(1, None, None), 3.0, "sub", None, &[], "best").await.expect("a source");
    assert!(found.streams[0].url.ends_with("/hard1080.mp4"));
}

#[test]
fn of_equal_heights_the_first_stream_is_picked() {
    let s = |url: &str| StreamItem::new(url.to_string(), "mp4".to_string(), Some("720p".to_string()), None, None, true);
    let streams = [s("first"), s("second")];
    for wanted in ["720p", "1080p", "best"] {
        assert_eq!(pick_stream(&streams, wanted).map(|s| s.url.as_str()), Some("first"), "{wanted}");
    }
}

// The same rule between the servers of one plugin: the hard-subbed 720p server answers first.
const PLUGIN: &str = r#"
class Provider {
  getSettings() { return { episodeServers: ['hard', 'soft'], supportsDub: false }; }
  async search(opts) { return [{ id: 'show', title: opts.query, url: '', subOrDub: 'sub' }]; }
  async findEpisodes(id) { return [{ id: 'ep', number: 1, url: '' }]; }
  async findEpisodeServer(episode, server) {
    const media = $getUserPreference('media');
    if (server === 'hard') return { server, headers: {}, videoSources: [
      { url: media + '/720.mp4', type: 'mp4', quality: '720p', label: 'Hardsub', subtitles: [] },
    ] };
    await new Promise((done) => setTimeout(done, 4000));
    return { server, headers: {}, videoSources: [
      { url: media + '/1080.mp4', type: 'mp4', quality: '1080p', subtitles: [{ url: media + '/en.vtt', language: 'English' }] },
    ] };
  }
}
"#;

#[tokio::test]
async fn a_plugin_waits_for_the_server_with_the_wanted_height_only_for_downloads() {
    english_ui();
    let media = Site::start(|_: &Req| Resp::new(206, "video/mp4", b"\0\0\0\x20ftypisom".to_vec()).with_header("Content-Range", "bytes 0-11/1000")).await;
    let media_base = media.base();
    let index = Site::start(move |request: &Req| match request.route() {
        "/index.json" => Resp::json(json!([{
            "id": "two", "name": "Two Servers", "version": "1", "type": "onlinestream-provider",
            "language": "javascript", "payload": PLUGIN,
            "userConfig": { "version": 1, "fields": [{ "type": "text", "name": "media", "label": "Streams", "default": media_base }] }
        }])),
        _ => Resp::status(404),
    })
    .await;
    let dir = TempDir::new("plugin");
    let registry = PluginRegistry::open(
        dir.path().to_path_buf(),
        RegistryOptions { allow_insecure: true, allow_private_network: true, session: Arc::new(NoSession), ..RegistryOptions::default() },
    );
    registry.add_repo(&index.url("/index.json")).await.unwrap();
    let reg = registry.clone();
    let manager = ProviderManager::with_source_offline(Arc::new(move || reg.providers()))
        .with_variant_preference_source(Arc::new(|| "hard".to_string()));

    let found = manager.get_sources_for_download(&AnimeQuery::new(9, None, Some("Show")), 1.0, "sub", None, &[], "1080p").await.expect("a source");
    assert!(found.streams[0].url.ends_with("/1080.mp4"), "{:?}", found.streams);
    let found = manager.get_sources_for_episode(9, None, 1.0, "sub", Some("Show".into()), None).await.expect("a source");
    assert!(found.streams[0].url.ends_with("/720.mp4"), "{:?}", found.streams);
}
