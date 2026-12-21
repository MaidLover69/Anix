//! Text subtitle streams inside MKV files are listed and served as WebVTT for the web player.

use anix_lib::local_media::{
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
    assert!(tracks[0].label.starts_with("English"));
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
