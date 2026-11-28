//! Read-only views of the player for the page: a fixed list of statistics and the chapter list.
//! The page never names a property; what is read is decided here.

use serde::Serialize;

/// Every property [`stats_from`] reads.
pub const STATS_PROPERTIES: [&str; 14] = [
    "video-params/w",
    "video-params/h",
    "video-codec",
    "video-format",
    "container-fps",
    "estimated-vf-fps",
    "video-bitrate",
    "audio-bitrate",
    "audio-codec-name",
    "demuxer-cache-duration",
    "frame-drop-count",
    "decoder-frame-drop-count",
    "hwdec-current",
    "audio-params/samplerate",
];

#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Stats {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub video_codec: Option<String>,
    pub fps: Option<f64>,
    /// Bits per second, as mpv measures it.
    pub video_bitrate: Option<f64>,
    pub audio_codec: Option<String>,
    pub audio_bitrate: Option<f64>,
    /// How many seconds ahead of the playhead are loaded.
    pub cache_seconds: Option<f64>,
    pub dropped_frames: Option<u64>,
    pub hwdec: Option<String>,
}

pub fn stats_from(get: impl Fn(&str) -> Option<String>) -> Stats {
    let number = |name: &str| get(name).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
    let text = |name: &str| get(name).filter(|v| !v.is_empty());
    let drops: Vec<u64> = ["frame-drop-count", "decoder-frame-drop-count"]
        .iter()
        .filter_map(|name| get(name).and_then(|v| v.parse().ok()))
        .collect();
    Stats {
        width: get("video-params/w").and_then(|v| v.parse().ok()),
        height: get("video-params/h").and_then(|v| v.parse().ok()),
        video_codec: text("video-codec").or_else(|| text("video-format")),
        fps: number("container-fps").or_else(|| number("estimated-vf-fps")),
        video_bitrate: number("video-bitrate"),
        audio_codec: text("audio-codec-name"),
        audio_bitrate: number("audio-bitrate"),
        cache_seconds: number("demuxer-cache-duration"),
        dropped_frames: (!drops.is_empty()).then(|| drops.iter().sum()),
        hwdec: text("hwdec-current"),
    }
}

/// The most chapters read (a file with more is cut).
pub const MAX_CHAPTERS: usize = 200;

#[derive(Debug, PartialEq, Serialize)]
pub struct Chapter {
    pub title: String,
    pub time: f64,
}

pub fn chapters_from(get: impl Fn(&str) -> Option<String>) -> Vec<Chapter> {
    let count: usize = get("chapter-list/count").and_then(|c| c.parse().ok()).unwrap_or(0);
    (0..count.min(MAX_CHAPTERS))
        .filter_map(|i| {
            let time = get(&format!("chapter-list/{i}/time")).and_then(|t| t.parse::<f64>().ok())?;
            let title = get(&format!("chapter-list/{i}/title")).unwrap_or_default();
            (time.is_finite() && time >= 0.0).then_some(Chapter { title, time })
        })
        .collect()
}
