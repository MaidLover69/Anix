//! With a proxy in the environment the proxy resolves host names itself, so every first request
//! to an address an extension supplied resolves the name here first. A name that points at this
//! machine must never reach the proxy. Own file: the proxy variables are read once per process.

mod plugin_support;

use anix_lib::commands::player::{fetch_subtitle_files, ExternalSubtitle};
use anix_lib::db;
use anix_lib::downloads::{self, DownloadOutcome, DownloadSource};
use anix_lib::models::{DownloadRecord, StreamItem};
use anix_lib::providers::manager::{verify_stream_segment, verify_streams};
use plugin_support::{Resp, Site};

fn loopback_alias() -> Option<String> {
    let hosts = std::fs::read_to_string("/etc/hosts").ok()?;
    hosts.lines().find_map(|line| {
        let mut fields = line.split('#').next()?.split_whitespace();
        let ip: std::net::IpAddr = fields.next()?.parse().ok()?;
        ip.is_loopback().then_some(())?;
        fields.find(|name| !name.contains('.') && *name != "localhost").map(String::from)
    })
}

fn stream(url: String, kind: &str) -> StreamItem {
    StreamItem::new(url, kind.to_string(), Some("auto".to_string()), Some("sub".to_string()), None, true)
}

fn record() -> DownloadRecord {
    DownloadRecord {
        id: "proxied".to_string(),
        anilist_id: 1,
        episode_num: 1.0,
        episode_title: None,
        series_title: "Test Show".to_string(),
        series_cover: None,
        provider: "auto".to_string(),
        category: "sub".to_string(),
        quality: "720p".to_string(),
        status: "DOWNLOADING".to_string(),
        progress: 0.0,
        file_path: None,
        file_size: None,
        duration_s: None,
        error_msg: None,
        created_at: 0,
        updated_at: 0,
        audio_lang: None,
        sub_lang: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn names_that_point_at_this_machine_never_reach_the_proxy() {
    let Some(name) = loopback_alias() else {
        eprintln!("no loopback alias in /etc/hosts; skipped");
        return;
    };
    let proxy = Site::start(|_| Resp::text("#EXTM3U")).await;
    // Set before any HTTP client exists in this process (the only test of this file).
    std::env::set_var("HTTP_PROXY", proxy.base());
    let target = |path: &str| format!("http://{}:9{}", name, path);
    let private = |reason: &str| reason.contains("private network access denied");

    // The checks that decide whether a stream is offered.
    assert!(!verify_stream_segment(&stream(target("/index.m3u8"), "hls"), false).await);
    assert!(!verify_stream_segment(&stream(target("/video.mp4"), "mp4"), false).await);
    let reason = verify_streams(vec![stream(target("/index.m3u8"), "hls")], false).await.unwrap_err();
    assert!(private(&reason), "{}", reason);
    assert_eq!(proxy.count(&name), 0, "a stream check reached the proxy");

    // The stream proxy's upstream.
    let base = anix_lib::stream_proxy::start().expect("proxy starts");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for endpoint in ["proxy", "subtitle"] {
        let mut url = url::Url::parse(&format!("{}/{}", base, endpoint)).unwrap();
        url.query_pairs_mut().append_pair("url", &target("/video.mp4"));
        let answer = client.get(url).send().await.unwrap();
        assert_eq!(answer.status().as_u16(), 502, "{}", endpoint);
        assert!(private(&answer.text().await.unwrap()), "{}", endpoint);
    }
    assert_eq!(proxy.count(&name), 0, "the stream proxy reached the proxy");

    // Subtitles for an external player.
    let files = fetch_subtitle_files(&[ExternalSubtitle { url: target("/x.srt"), language: None }], None).await;
    assert!(files.is_empty());
    assert_eq!(proxy.count(&name), 0, "a subtitle fetch reached the proxy");

    // Pictures.
    let reason = anix_lib::image_cache::fetch_public(&target("/cover.jpg"), 1 << 20).await.unwrap_err();
    assert!(private(&reason), "{}", reason);
    assert_eq!(proxy.count(&name), 0, "the image cache reached the proxy");

    // The downloader: a plain file and a playlist.
    let dir = std::env::temp_dir().join(format!("anix-proxied-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rec = record();
    let pool = db::init_db_in_memory().await.expect("in-memory database");
    db::create_download(&pool, &rec).await.expect("insert row");
    for (path, kind) in [("/v.mp4", None), ("/index.m3u8", Some("hls".to_string()))] {
        let source = DownloadSource { url: target(path), stream_type: kind, ..DownloadSource::default() };
        let outcome = downloads::download_into(&pool, &rec, source, &dir).await;
        assert!(matches!(outcome, DownloadOutcome::Failed(_)), "{:?}", outcome);
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(proxy.count(&name), 0, "the downloader reached the proxy");
}
