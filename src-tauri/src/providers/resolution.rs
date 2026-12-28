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

/// Where a stream stands for a download, smaller is better: the height first (the wanted one,
/// then the closest lower, then the closest higher, then unknown), and only among equal heights
/// the subtitle kind. No wanted height ("best") means the highest.
pub fn download_rank(height: Option<u32>, kind: VariantPref, wanted: Option<u32>, pref: VariantPref) -> (u8, u32, u8) {
    let wanted = wanted.unwrap_or(u32::MAX);
    let (tier, gap) = match height {
        Some(h) if h <= wanted => (0, wanted - h),
        Some(h) => (1, h - wanted),
        None => (2, 0),
    };
    let kind = match kind {
        _ if pref == VariantPref::None || kind == pref => 0,
        VariantPref::None => 1,
        _ => 2,
    };
    (tier, gap, kind)
}

/// Whether nothing better is worth waiting for: not the other subtitle kind, and the wanted
/// height (or no height to compare).
pub fn settles(rank: (u8, u32, u8), wanted: Option<u32>) -> bool {
    let (tier, gap, kind) = rank;
    kind < 2 && (wanted.is_none() || tier == 2 || (tier, gap) == (0, 0))
}

/// The rank of one stream of an answer, see [`download_rank`].
pub fn stream_rank(stream: &StreamItem, has_tracks: bool, wanted: Option<u32>, pref: VariantPref) -> (u8, u32, u8) {
    let height = quality_height(stream.quality.as_deref().unwrap_or(""));
    download_rank(height, variant_of(stream, has_tracks), wanted, pref)
}

/// The order a lookup tries streams in. Watching: the subtitle kind, then the height. A
/// download: the height, then the kind.
pub fn order_for_lookup(
    streams: &mut [StreamItem],
    wanted: Option<u32>,
    pref: VariantPref,
    has_tracks: impl Fn(&StreamItem) -> bool,
    download: bool,
) {
    if download {
        streams.sort_by_key(|s| stream_rank(s, has_tracks(s), wanted, pref));
    } else {
        order_streams(streams, wanted);
        prefer_variant(streams, pref, has_tracks);
    }
}

tokio::task_local! {
    /// Set for a download's lookup, where the height counts before the subtitle kind.
    pub static DOWNLOADING: bool;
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

pub fn current_downloading() -> bool {
    DOWNLOADING.try_with(|d| *d).unwrap_or(false)
}
