//! Text subtitle streams inside MKV files are listed and served as WebVTT for the web player.

use anix_lib::local_media::{
    embedded_label, run_capped, playable_path, register_playable, PlayableKind,
    embedded_subtitle_source, embedded_subtitle_tracks, embedded_subtitle_vtt, is_text_subtitle_codec,
    parse_embedded_tracks, register_embedded_subtitle,
};
use std::process::{Command, Stdio};

fn tool_exists(name: &str) -> bool {
    Command::new(name).arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok()
}

#[test]
fn image_and_unknown_codecs_are_skipped() {
    let json = r#"{"streams":[
        {"index":2,"codec_name":"subrip","tags":{"language":"eng","title":"English"}},
        {"index":3,"codec_name":"hdmv_pgs_subtitle","tags":{"language":"jpn"}},
        {"index":4,"codec_name":"dvd_subtitle"},
        {"index":5,"codec_name":"ass"},
        {"index":6,"codec_name":"mystery"}]}"#;
    let tracks = parse_embedded_tracks(json);
    assert_eq!(tracks.iter().map(|t| t.index).collect::<Vec<_>>(), vec![2, 5]);
    assert!(tracks[0].label.starts_with("eng [English]"));
    assert!(tracks[1].label.contains("Track 5"));
    assert!(is_text_subtitle_codec("webvtt") && !is_text_subtitle_codec("hdmv_pgs_subtitle"));
    assert!(parse_embedded_tracks("not json").is_empty());
}

#[test]
fn an_mkv_with_an_srt_track_lists_it_and_converts_it_to_webvtt() {
    if !tool_exists("ffmpeg") || !tool_exists("ffprobe") {
        eprintln!("skipped: ffmpeg or ffprobe is not installed");
        return;
    }
    // Arrange: a 1-second video with an SRT muxed in
    let dir = std::env::temp_dir().join(format!("anix-mkvsubs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.srt"), "1\n00:00:00,000 --> 00:00:00,900\nHello embedded\n").unwrap();
    let video = dir.join("Show - 01.mkv");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", "color=c=blue:s=64x64:d=1", "-i"])
        .arg(dir.join("a.srt"))
        .args(["-map", "0:v", "-map", "1:0", "-c:v", "mpeg4", "-c:s", "srt", "-metadata:s:s:0", "language=eng", "-y"])
        .arg(&video)
        .status()
        .unwrap();
    assert!(made.success());
    // Act
    let tracks = embedded_subtitle_tracks(&video);
    assert_eq!(tracks.len(), 1);
    let key = register_embedded_subtitle(&video, tracks[0].index).unwrap();
    let (source, index) = embedded_subtitle_source(&key).unwrap();
    let vtt = embedded_subtitle_vtt(&key, &source, index).unwrap();
    // Assert
    assert_eq!(tracks.len(), 1);
    assert!(vtt.starts_with("WEBVTT"));
    assert!(vtt.contains("Hello embedded"));
    assert_eq!(embedded_subtitle_vtt(&key, &source, index).unwrap(), vtt);
    assert!(embedded_subtitle_source("../etc/passwd").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A 1-second MKV with one subtitle track of `codec` made from `subtitle_file`.
fn make_mkv(dir: &std::path::Path, subtitle_file: &str, codec: &str) -> std::path::PathBuf {
    let video = dir.join("Show - 01.mkv");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", "color=c=blue:s=64x64:d=1", "-i"])
        .arg(dir.join(subtitle_file))
        .args(["-map", "0:v", "-map", "1:0", "-c:v", "mpeg4", "-c:s", codec, "-metadata:s:s:0", "language=eng", "-y"])
        .arg(&video)
        .status()
        .unwrap();
    assert!(made.success());
    video
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("anix-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_label_keeps_the_language_first_even_when_two_tracks_share_a_title() {
    let por = embedded_label(2, Some("por".into()), Some("Full Subtitles".into()));
    let eng = embedded_label(3, Some("eng".into()), Some("Full Subtitles".into()));
    assert_eq!(por, "por [Full Subtitles]");
    assert_eq!(eng, "eng [Full Subtitles]");
    assert_eq!(embedded_label(4, None, None), "Track 4 [in file]");
    assert_eq!(embedded_label(5, None, Some("English".into())), "English [in file]");
}

#[test]
fn an_ass_track_converts_to_webvtt() {
    if !tool_exists("ffmpeg") || !tool_exists("ffprobe") {
        eprintln!("skipped: ffmpeg or ffprobe is not installed");
        return;
    }
    let dir = scratch("mkvass");
    std::fs::write(
        dir.join("a.ass"),
        "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize\nStyle: Default,Arial,20\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:00.90,Default,,0,0,0,,Hello styled\n",
    )
    .unwrap();
    let video = make_mkv(&dir, "a.ass", "ass");
    let tracks = embedded_subtitle_tracks(&video);
    assert_eq!(tracks.len(), 1);
    let key = register_embedded_subtitle(&video, tracks[0].index).unwrap();
    let (source, index) = embedded_subtitle_source(&key).unwrap();
    let vtt = embedded_subtitle_vtt(&key, &source, index).unwrap();
    assert!(vtt.starts_with("WEBVTT") && vtt.contains("Hello styled"), "{}", vtt);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_embedded_key_is_not_a_sidecar_or_a_video_key_and_the_reverse() {
    let dir = scratch("mkvkinds");
    let video = dir.join("Show - 01.mkv");
    let sidecar = dir.join("Show - 01.srt");
    std::fs::write(&video, b"x").unwrap();
    std::fs::write(&sidecar, b"1\n00:00:00,000 --> 00:00:01,000\nHi\n").unwrap();
    let embedded_key = register_embedded_subtitle(&video, 2).unwrap();
    let sidecar_key = register_playable(PlayableKind::Subtitle, &sidecar).unwrap();
    assert!(playable_path(PlayableKind::Subtitle, &embedded_key).is_none());
    assert!(playable_path(PlayableKind::Video, &embedded_key).is_none());
    assert!(embedded_subtitle_source(&sidecar_key).is_none());
    assert!(embedded_subtitle_source(&embedded_key).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn the_proxy_serves_an_embedded_track_as_webvtt_and_raw() {
    if !tool_exists("ffmpeg") || !tool_exists("ffprobe") {
        eprintln!("skipped: ffmpeg or ffprobe is not installed");
        return;
    }
    let dir = scratch("mkvproxy");
    std::fs::write(dir.join("a.srt"), "1\n00:00:00,000 --> 00:00:00,900\nHello proxy\n").unwrap();
    let video = make_mkv(&dir, "a.srt", "srt");
    let base = anix_lib::stream_proxy::start().unwrap();
    let source = anix_lib::commands::local_media::local_episode_source(&base, &video).unwrap();
    assert_eq!(source.sources.subtitles.len(), 1);
    let item = &source.sources.subtitles[0];
    assert!(item.embedded);
    let enc = |u: &str| url::form_urlencoded::byte_serialize(u.as_bytes()).collect::<String>();
    let client = reqwest::Client::new();
    for wrapper in ["subtitle", "proxy"] {
        let body = client
            .get(format!("{}/{}?url={}", base, wrapper, enc(&item.url)))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(body.starts_with("WEBVTT") && body.contains("Hello proxy"), "{}: {}", wrapper, body);
    }
    let head = client.head(&item.url).send().await.unwrap();
    assert_eq!(head.status().as_u16(), 200);
    let _ = std::fs::remove_dir_all(&dir);
}

fn alive(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{}", pid)).exists()
}

#[test]
fn a_tool_past_its_deadline_is_killed_and_reaped() {
    // `sleep` is replaced by a shell that records its pid, so a leftover can be seen
    let pid_file = std::env::temp_dir().join(format!("anix-slow-{}", std::process::id()));
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(format!("echo $$ > '{}'; exec sleep 5", pid_file.display()));
    let started = std::time::Instant::now();
    let result = run_capped(cmd, std::time::Duration::from_millis(300), 1024);
    assert!(result.is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(3));
    let pid: u32 = std::fs::read_to_string(&pid_file).unwrap().trim().parse().unwrap();
    assert!(!alive(pid), "the child was left behind");
    let _ = std::fs::remove_file(&pid_file);
}

#[test]
fn a_tool_that_floods_past_the_cap_is_an_error_and_is_stopped() {
    let pid_file = std::env::temp_dir().join(format!("anix-flood-{}", std::process::id()));
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(format!("echo $$ > '{}'; exec yes", pid_file.display()));
    let result = run_capped(cmd, std::time::Duration::from_secs(20), 4096);
    assert!(result.is_err());
    let pid: u32 = std::fs::read_to_string(&pid_file).unwrap().trim().parse().unwrap();
    assert!(!alive(pid), "the child was left behind");
    // A tool that exits at once with more than the cap is also an error, never a cut-off Ok.
    let mut quick = Command::new("head");
    quick.args(["-c", "10000", "/dev/zero"]);
    assert!(run_capped(quick, std::time::Duration::from_secs(20), 100).is_err());
    let _ = std::fs::remove_file(&pid_file);
}
