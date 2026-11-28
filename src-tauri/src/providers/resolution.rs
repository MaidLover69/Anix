//! The preferred streaming resolution: it orders the streams of the chosen source and never
//! overrides the language choice. The subtitle kind (soft or hard) is a second, weaker
//! wish that only reorders.

use crate::downloads::quality_height;
use crate::models::StreamItem;

const HEIGHTS: [u32; 4] = [1080, 720, 480, 360];

/// A setting ("720", "720p") as a height; "auto", "best" and anything unknown mean no wish.
pub fn wanted_height(setting: &str) -> Option<u32> {
    let height = quality_height(setting.trim())?;
    HEIGHTS.contains(&height).then_some(height)
}

/// Exact height first, then the closest lower ones, then the closest higher ones, then streams
/// without a stated height. The sort is stable, so equal heights keep the provider's order.
pub fn order_streams(streams: &mut [StreamItem], wanted: Option<u32>) {
    let Some(wanted) = wanted else { return };
    streams.sort_by_key(|s| match quality_height(s.quality.as_deref().unwrap_or("")) {
        Some(h) if h <= wanted => (0, wanted - h),
        Some(h) => (1, h - wanted),
        None => (2, 0),
    });
}

/// Which kind of subtitles to try first for Japanese audio: Settings › Sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VariantPref {
    /// Keep the order as it is.
    #[default]
    None,
    /// Switchable (soft) subtitles first.
    Soft,
    /// Burnt-in (hard) subtitles first.
    Hard,
}

impl VariantPref {
    /// Reads `subtitle_variant_preference`: "soft", "hard"; anything else is no preference.
    pub fn from_setting(setting: &str) -> Self {
        match setting {
            "soft" => Self::Soft,
            "hard" => Self::Hard,
            _ => Self::None,
        }
    }
}

/// Puts the streams of the preferred subtitle kind first. Only a reorder: nothing is dropped,
/// the order inside each group is kept (so a height order made before stays), and a stream
/// whose kind is unknown goes after the preferred ones but before the other kind. A stream
/// with no stated kind counts as soft when `has_tracks` says it has subtitle tracks.
pub fn prefer_variant(streams: &mut [StreamItem], pref: VariantPref, has_tracks: impl Fn(&StreamItem) -> bool) {
    if pref == VariantPref::None {
        return;
    }
    streams.sort_by_key(|s| match variant_of(s, has_tracks(s)) {
        kind if kind == pref => 0,
        VariantPref::None => 1,
        _ => 2,
    });
}

/// The subtitle kind of one stream: its stated kind, else soft when it has subtitle tracks,
/// else unknown (`None`).
pub fn variant_of(stream: &StreamItem, has_tracks: bool) -> VariantPref {
    match stream.subtitle_variant.as_deref() {
        Some("s-sub") => VariantPref::Soft,
        Some("h-sub") => VariantPref::Hard,
        None if has_tracks => VariantPref::Soft,
        _ => VariantPref::None,
    }
}

tokio::task_local! {
    /// The subtitle kind the current lookup prefers; `None` for a dub.
    pub static VARIANT: VariantPref;
    /// The height the current lookup wants, for a source that verifies its own streams and must
    /// order them before it does. Set around `get_sources_with`; read once before spawning.
    pub static WANTED: Option<u32>;
    /// The latest moment the current attempt may hold a verified stream back while waiting
    /// for the preferred subtitle kind: its time limit, less a moment to hand the stream over.
    pub static HOLD_UNTIL: tokio::time::Instant;
}

pub fn current_variant() -> VariantPref {
    VARIANT.try_with(|v| *v).unwrap_or_default()
}

pub fn current_hold_until() -> Option<tokio::time::Instant> {
    HOLD_UNTIL.try_with(|at| *at).ok()
}

pub fn current_wanted() -> Option<u32> {
    WANTED.try_with(|h| *h).ok().flatten()
}
