use anix_lib::commands::{picked_subtitle_item, read_subtitle_file, start_arg};
use anix_lib::local_media::{playable_path, PlayableKind};

fn temp_file(name: &str, body: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("anix_drop_{}_{}", std::process::id(), name));
    std::fs::write(&path, body).unwrap();
    path
}

#[test]
fn mpv_starts_only_at_a_real_resume_position() {
    assert_eq!(start_arg(Some(754.25)).as_deref(), Some("--start=754.250"));
    assert_eq!(start_arg(Some(0.4)), None);
    assert_eq!(start_arg(Some(f64::NAN)), None);
    assert_eq!(start_arg(Some(-30.0)), None);
    assert_eq!(start_arg(None), None);
}

#[tokio::test]
async fn a_dropped_srt_file_becomes_webvtt() {
    let path = temp_file("a.srt", b"1\r\n00:00:01,000 --> 00:00:02,500\r\nHello\r\n");
    let vtt = read_subtitle_file(path.display().to_string()).await.unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(vtt.starts_with("WEBVTT"));
    assert!(vtt.contains("00:00:01.000 --> 00:00:02.500"));
}

#[tokio::test]
async fn a_dropped_ass_file_in_a_legacy_encoding_is_read() {
    let ass = b"[Script Info]\nTitle: x\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,Caf\xe9\n";
    let path = temp_file("b.ASS", ass);
    let vtt = read_subtitle_file(path.display().to_string()).await.unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(vtt.contains("00:00:03.000 --> 00:00:04.000\nCafé"));
}

#[tokio::test]
async fn other_files_are_refused() {
    let text = temp_file("c.txt", b"00:00:01,000 --> 00:00:02,000\nx\n");
    assert!(read_subtitle_file(text.display().to_string()).await.is_err());
    std::fs::remove_file(&text).unwrap();

    let empty = temp_file("d.srt", b"not a subtitle");
    assert!(read_subtitle_file(empty.display().to_string()).await.is_err());
    std::fs::remove_file(&empty).unwrap();

    assert!(read_subtitle_file("relative.srt".to_string()).await.is_err());
}

const BASE: &str = "http://127.0.0.1:9/token";

#[tokio::test]
async fn a_picked_subtitle_file_is_registered_with_the_proxy_under_a_key() {
    let path = temp_file("Show - 01.en.srt", b"1\n00:00:01,000 --> 00:00:02,000\nHello\n");
    let item = picked_subtitle_item(&path, BASE).await.unwrap();
    assert_eq!(item.format, "srt");
    assert!(item.language.ends_with("Show - 01.en"), "{}", item.language);
    let key = item.url.strip_prefix(&format!("{BASE}/localsub/")).expect("a proxy link, never a path");
    assert_eq!(playable_path(PlayableKind::Subtitle, key).as_deref(), Some(path.as_path()));
    assert!(!item.url.contains(&std::env::temp_dir().display().to_string()));
    std::fs::remove_file(&path).unwrap();
}

#[tokio::test]
async fn a_picked_file_that_is_not_text_subtitles_is_refused() {
    let wrong_type = temp_file("p1.txt", b"1\n00:00:01,000 --> 00:00:02,000\nx\n");
    assert!(picked_subtitle_item(&wrong_type, BASE).await.is_err());

    // Binary content under a subtitle name, even with a timing arrow inside.
    let binary = temp_file("p2.srt", b"\x00\x01\x02 00:00:01,000 --> 00:00:02,000 \x00");
    assert!(picked_subtitle_item(&binary, BASE).await.is_err());

    let big = temp_file("p3.srt", b"");
    std::fs::OpenOptions::new().write(true).open(&big).unwrap().set_len(8 * 1024 * 1024 + 1).unwrap();
    assert!(picked_subtitle_item(&big, BASE).await.is_err(), "over the size limit");

    let dir = std::env::temp_dir().join(format!("anix_pick_{}.srt", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert!(picked_subtitle_item(&dir, BASE).await.is_err(), "a folder named like a subtitle");
    assert!(picked_subtitle_item(std::path::Path::new("relative.srt"), BASE).await.is_err());

    for path in [wrong_type, binary, big] {
        std::fs::remove_file(path).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}

/// mpv loads a subtitle through `/proxy`, the web player through `/subtitle`: both reach a
/// registered local file and nothing else.
#[tokio::test(flavor = "multi_thread")]
async fn both_proxy_routes_serve_a_registered_subtitle_but_not_an_unregistered_one() {
    let base = anix_lib::stream_proxy::start().expect("proxy starts");
    let srt = "1\n00:00:01,000 --> 00:00:02,000\nHello\n";
    let path = temp_file("q.srt", srt.as_bytes());
    let item = picked_subtitle_item(&path, &base).await.unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let via = |route: &str, target: &str| format!("{base}/{route}?url={}", encode(target));
    for route in ["proxy", "subtitle"] {
        let ok = client.get(via(route, &item.url)).send().await.unwrap();
        assert_eq!(ok.status(), 200, "{route}");
        let body = ok.text().await.unwrap();
        // mpv reads the file itself; the web player gets WebVTT.
        if route == "proxy" {
            assert_eq!(body, srt);
        } else {
            assert!(body.starts_with("WEBVTT"), "{route}");
        }
        let missing = format!("{base}/localsub/{}", "0".repeat(32));
        assert_eq!(client.get(via(route, &missing)).send().await.unwrap().status(), 404, "{route}");
        let not_a_key = format!("{base}/localsub/{}", path.display());
        assert_eq!(client.get(via(route, &not_a_key)).send().await.unwrap().status(), 404, "{route}: a path is no key");
    }
    std::fs::remove_file(&path).unwrap();
}

/// A picked file is served with the decoding the picker checked it with (UTF-8, else
/// Windows-1252), and mpv gets the ASS file itself so its styling stays.
#[tokio::test(flavor = "multi_thread")]
async fn a_picked_legacy_encoded_ass_file_keeps_its_letters_and_its_styling() {
    let base = anix_lib::stream_proxy::start().expect("proxy starts");
    let ass = b"[Script Info]\nTitle: x\n\n[V4+ Styles]\nStyle: Default,Arial,20\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:03.00,0:00:04.00,Default,,0,0,0,,{\\i1}Caf\xe9\n";
    let path = temp_file("r.ass", ass);
    let item = picked_subtitle_item(&path, &base).await.unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let get = |url: String| {
        let client = client.clone();
        async move { client.get(url).send().await.unwrap().text().await.unwrap() }
    };
    let raw = get(format!("{base}/proxy?url={}", encode(&item.url))).await;
    assert!(raw.starts_with("[Script Info]"), "{raw}");
    assert!(raw.contains("[V4+ Styles]") && raw.contains("{\\i1}Café"), "{raw}");
    for url in [format!("{base}/subtitle?url={}", encode(&item.url)), item.url.clone()] {
        let vtt = get(url).await;
        assert!(vtt.starts_with("WEBVTT") && vtt.contains("Café") && !vtt.contains('\u{FFFD}'), "{vtt}");
    }
    std::fs::remove_file(&path).unwrap();
}

fn encode(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}
