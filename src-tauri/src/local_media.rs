//! "Your files": video files on disk that the user linked to one AniList title, played by the
//! built-in player through the loopback stream proxy.
//!
//! The proxy never takes a path from a request. A file can only be served after
//! `register_playable` put it on the allow-list, and the commands only register files that
//! the database links to the title (linked files and the app's finished downloads). Requests
//! name the file by the random key it was registered under.

use crate::commands::local_scanner::{parse_episode_and_title, LocalAnimeFile};
use crate::db::{current_unix_millis, STATUS_COMPLETED};
use crate::error::AppError;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Provider key of local files in watch history and in `/watch?prov=`.
pub const LOCAL_PROVIDER: &str = "local";

/// The one list of video containers: what folder scans find, what the file picker offers, what
/// the built-in player serves and what a finished download may be saved as (downloads keep the
/// original container, such as `.ts`, when ffmpeg cannot remux it).
pub const VIDEO_EXTENSIONS: [&str; 8] = ["mkv", "mp4", "m4v", "webm", "avi", "mov", "ts", "flv"];
pub const SUBTITLE_EXTENSIONS: [&str; 4] = ["srt", "ass", "ssa", "vtt"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LocalMediaFile {
    pub id: i64,
    pub file_path: String,
    pub file_name: String,
    pub file_size: i64,
    /// None: the file is linked but not used for any episode.
    pub episode_number: Option<f64>,
    /// The number was set by the user and survives a re-scan.
    pub manual: bool,
    pub from_folder: bool,
    pub exists: bool,
}

/// A finished download of the app for this title.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LocalDownloadFile {
    pub episode_number: f64,
    pub file_path: String,
    pub file_name: String,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LocalMediaLink {
    pub anilist_id: i32,
    /// False when nothing is linked; downloads may still be listed.
    pub linked: bool,
    pub folder_path: Option<String>,
    pub files: Vec<LocalMediaFile>,
    pub downloads: Vec<LocalDownloadFile>,
    /// Episode numbers that have a file on disk right now, ascending.
    pub episodes: Vec<f64>,
}

fn file_name_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string())
}

fn has_extension(path: &Path, allowed: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| allowed.iter().any(|a| e.eq_ignore_ascii_case(a)))
        .unwrap_or(false)
}

pub fn is_video_file(path: &Path) -> bool {
    has_extension(path, &VIDEO_EXTENSIONS)
}

fn is_regular_file(path: &Path) -> bool {
    std::fs::metadata(path).map(|m| m.is_file()).unwrap_or(false)
}

fn same_episode(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

/// Sorted, without repeats.
fn distinct_episodes(numbers: impl IntoIterator<Item = f64>) -> Vec<f64> {
    let mut list: Vec<f64> = numbers.into_iter().filter(|n| n.is_finite()).collect();
    list.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    list.dedup_by(|a, b| same_episode(*a, *b));
    list
}

/// The episode a file is used for when the user has not chosen one.
pub fn episode_for_file_name(file_name: &str) -> Option<f64> {
    parse_episode_and_title(file_name)
        .1
        .filter(|n| n.is_finite() && *n >= 0.0)
}

// ---------------------------------------------------------------------------------------
// Database

async fn ensure_link(pool: &SqlitePool, anilist_id: i32) -> Result<(), AppError> {
    sqlx::query(
        r#"
        INSERT INTO local_media_links (anilist_id, folder_path, updated_at)
        VALUES (?1, NULL, ?2)
        ON CONFLICT(anilist_id) DO UPDATE SET updated_at = excluded.updated_at
        "#,
    )
    .bind(anilist_id)
    .bind(current_unix_millis())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_folder(pool: &SqlitePool, anilist_id: i32) -> Result<Option<Option<String>>, AppError> {
    let row = sqlx::query("SELECT folder_path FROM local_media_links WHERE anilist_id = ?1")
        .bind(anilist_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| r.get::<Option<String>, _>("folder_path")))
}

pub async fn list_files(pool: &SqlitePool, anilist_id: i32) -> Result<Vec<LocalMediaFile>, AppError> {
    let rows = sqlx::query(
        r#"
        SELECT id, file_path, file_size, episode_number, manual, from_folder
        FROM local_media_files
        WHERE anilist_id = ?1
        ORDER BY episode_number IS NULL, episode_number ASC, file_path ASC
        "#,
    )
    .bind(anilist_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let file_path: String = r.get("file_path");
            LocalMediaFile {
                id: r.get("id"),
                file_name: file_name_of(&file_path),
                exists: is_regular_file(Path::new(&file_path)),
                file_path,
                file_size: r.get("file_size"),
                episode_number: r.get("episode_number"),
                manual: r.get::<i64, _>("manual") != 0,
                from_folder: r.get::<i64, _>("from_folder") != 0,
            }
        })
        .collect())
}

pub async fn list_completed_downloads(
    pool: &SqlitePool,
    anilist_id: i32,
) -> Result<Vec<LocalDownloadFile>, AppError> {
    let rows = sqlx::query(
        r#"
        SELECT episode_num, file_path
        FROM downloads
        WHERE anilist_id = ?1 AND status = ?2 AND file_path IS NOT NULL AND file_path <> ''
        ORDER BY episode_num ASC, updated_at DESC
        "#,
    )
    .bind(anilist_id)
    .bind(STATUS_COMPLETED)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let file_path: String = r.get("file_path");
            LocalDownloadFile {
                episode_number: r.get("episode_num"),
                file_name: file_name_of(&file_path),
                exists: is_regular_file(Path::new(&file_path)) && is_video_file(Path::new(&file_path)),
                file_path,
            }
        })
        .collect())
}

pub async fn get_link(pool: &SqlitePool, anilist_id: i32) -> Result<LocalMediaLink, AppError> {
    let folder = get_folder(pool, anilist_id).await?;
    let files = list_files(pool, anilist_id).await?;
    let downloads = list_completed_downloads(pool, anilist_id).await?;
    let episodes = distinct_episodes(
        files
            .iter()
            .filter(|f| f.exists)
            .filter_map(|f| f.episode_number)
            .chain(downloads.iter().filter(|d| d.exists).map(|d| d.episode_number)),
    );
    Ok(LocalMediaLink {
        anilist_id,
        linked: folder.is_some(),
        folder_path: folder.flatten(),
        files,
        downloads,
        episodes,
    })
}

/// Records `scanned` for the title: new files get the number their name suggests, files whose
/// number the user did not set get it again, and with `folder` given, rows from an earlier scan
/// that are no longer in `scanned` are removed. A different folder than before drops every row
/// of the old one.
pub async fn save_scan(
    pool: &SqlitePool,
    anilist_id: i32,
    folder: Option<&str>,
    scanned: &[LocalAnimeFile],
) -> Result<(), AppError> {
    ensure_link(pool, anilist_id).await?;
    let mut tx = pool.begin().await?;

    let mut rescan_of_same_folder = false;
    if let Some(folder) = folder {
        let previous: Option<String> =
            sqlx::query("SELECT folder_path FROM local_media_links WHERE anilist_id = ?1")
                .bind(anilist_id)
                .fetch_one(&mut *tx)
                .await?
                .get("folder_path");
        rescan_of_same_folder = previous.as_deref() == Some(folder);
        if !rescan_of_same_folder {
            sqlx::query("DELETE FROM local_media_files WHERE anilist_id = ?1 AND from_folder = 1")
                .bind(anilist_id)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("UPDATE local_media_links SET folder_path = ?2, updated_at = ?3 WHERE anilist_id = ?1")
            .bind(anilist_id)
            .bind(folder)
            .bind(current_unix_millis())
            .execute(&mut *tx)
            .await?;
    }

    let from_folder = if folder.is_some() { 1 } else { 0 };
    let now = current_unix_millis();
    for file in scanned {
        let episode = episode_for_file_name(&file.file_name);
        sqlx::query(
            r#"
            INSERT INTO local_media_files
                (anilist_id, file_path, file_size, episode_number, manual, from_folder, added_at)
            VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6)
            ON CONFLICT(anilist_id, file_path) DO UPDATE SET
                file_size = excluded.file_size,
                episode_number = CASE WHEN local_media_files.manual = 1
                                      THEN local_media_files.episode_number
                                      ELSE excluded.episode_number END,
                from_folder = MAX(local_media_files.from_folder, excluded.from_folder)
            "#,
        )
        .bind(anilist_id)
        .bind(&file.file_path)
        .bind(file.file_size as i64)
        .bind(episode)
        .bind(from_folder)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    }

    if folder.is_some() {
        let keep: HashSet<&str> = scanned.iter().map(|f| f.file_path.as_str()).collect();
        // A folder that reads as empty may be an unmounted drive: the numbers the user set by
        // hand survive such a rescan.
        let keep_manual = i64::from(scanned.is_empty() && rescan_of_same_folder);
        let rows = sqlx::query(
            "SELECT id, file_path FROM local_media_files WHERE anilist_id = ?1 AND from_folder = 1 AND manual <= 1 - ?2",
        )
        .bind(anilist_id)
        .bind(keep_manual)
        .fetch_all(&mut *tx)
        .await?;
        for row in rows {
            let path: String = row.get("file_path");
            if !keep.contains(path.as_str()) {
                sqlx::query("DELETE FROM local_media_files WHERE id = ?1")
                    .bind(row.get::<i64, _>("id"))
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }

    tx.commit().await?;
    Ok(())
}

/// Sets the episode a linked file plays as (None: not used). Returns false for an unknown file.
pub async fn set_file_episode(
    pool: &SqlitePool,
    anilist_id: i32,
    file_id: i64,
    episode_number: Option<f64>,
) -> Result<bool, AppError> {
    if let Some(n) = episode_number {
        if !n.is_finite() || n < 0.0 {
            return Err(AppError::Other("Invalid episode number".to_string()));
        }
    }
    let result = sqlx::query(
        "UPDATE local_media_files SET episode_number = ?3, manual = 1 WHERE anilist_id = ?1 AND id = ?2",
    )
    .bind(anilist_id)
    .bind(file_id)
    .bind(episode_number)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn remove_file(pool: &SqlitePool, anilist_id: i32, file_id: i64) -> Result<bool, AppError> {
    let result = sqlx::query("DELETE FROM local_media_files WHERE anilist_id = ?1 AND id = ?2")
        .bind(anilist_id)
        .bind(file_id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Forgets the folder and every linked file of the title. Files on disk are not touched.
pub async fn unlink(pool: &SqlitePool, anilist_id: i32) -> Result<(), AppError> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM local_media_files WHERE anilist_id = ?1")
        .bind(anilist_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM local_media_links WHERE anilist_id = ?1")
        .bind(anilist_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// The file that plays `episode_number` of the title: a linked file (one the user numbered
/// first, then the largest), otherwise the newest finished download. Only files that exist
/// on disk and are videos count.
pub async fn episode_file(
    pool: &SqlitePool,
    anilist_id: i32,
    episode_number: f64,
) -> Result<Option<PathBuf>, AppError> {
    let rows = sqlx::query(
        r#"
        SELECT file_path FROM local_media_files
        WHERE anilist_id = ?1 AND episode_number IS NOT NULL AND ABS(episode_number - ?2) < 0.01
        ORDER BY manual DESC, file_size DESC, id ASC
        "#,
    )
    .bind(anilist_id)
    .bind(episode_number)
    .fetch_all(pool)
    .await?;
    let linked = rows.into_iter().map(|r| r.get::<String, _>("file_path"));

    let downloads = list_completed_downloads(pool, anilist_id)
        .await?
        .into_iter()
        .filter(|d| same_episode(d.episode_number, episode_number))
        .map(|d| d.file_path);

    Ok(linked
        .chain(downloads)
        .map(PathBuf::from)
        .find(|p| p.is_absolute() && is_video_file(p) && is_regular_file(p)))
}

// ---------------------------------------------------------------------------------------
// Sidecar subtitles

/// A subtitle file next to `video` that belongs to it: same folder, a name that is the
/// video's name without extension, optionally followed by `.<tag>` (`Show - 01.en.srt`).
pub fn is_sidecar_of(video: &Path, candidate: &Path) -> bool {
    if video.parent() != candidate.parent() || !has_extension(candidate, &SUBTITLE_EXTENSIONS) {
        return false;
    }
    let (Some(video_stem), Some(candidate_stem)) = (
        video.file_stem().and_then(|s| s.to_str()),
        candidate.file_stem().and_then(|s| s.to_str()),
    ) else {
        return false;
    };
    candidate_stem == video_stem
        || candidate_stem
            .strip_prefix(video_stem)
            .is_some_and(|rest| rest.starts_with('.') && rest.len() > 1)
}

/// The label of a sidecar: its tag (`en`, `English`) or the format.
pub fn sidecar_label(video: &Path, subtitle: &Path) -> String {
    let format = subtitle
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_uppercase();
    let tag = match (
        video.file_stem().and_then(|s| s.to_str()),
        subtitle.file_stem().and_then(|s| s.to_str()),
    ) {
        (Some(v), Some(s)) => s.strip_prefix(v).map(|r| r.trim_start_matches('.').to_string()),
        _ => None,
    };
    match tag.filter(|t| !t.is_empty()) {
        Some(tag) => tag,
        None => format!("Subtitles ({})", format),
    }
}

/// Subtitle files next to `video`, sorted by name.
pub fn find_sidecars(video: &Path) -> Vec<PathBuf> {
    let Some(dir) = video.parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_sidecar_of(video, p) && is_regular_file(p))
        .collect();
    found.sort();
    found
}

// ---------------------------------------------------------------------------------------
// Allow-list for the stream proxy

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayableKind {
    Video,
    Subtitle,
    /// A text subtitle stream (by stream index) inside a registered video file.
    EmbeddedSubtitle(u32),
}

static PLAYABLE: Lazy<Mutex<HashMap<String, (PlayableKind, PathBuf)>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

/// Allows the proxy to serve `path` and returns the key it is served under. The same file
/// keeps its key for the session.
pub fn register_playable(kind: PlayableKind, path: &Path) -> std::io::Result<String> {
    let mut map = PLAYABLE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((key, _)) = map.iter().find(|(_, (k, p))| *k == kind && p == path) {
        return Ok(key.clone());
    }
    let key = crate::system::random::hex(16)?;
    map.insert(key.clone(), (kind, path.to_path_buf()));
    Ok(key)
}

/// The file registered under `key` for `kind`, if it is still a regular file of that kind.
/// Anything that is not a registered key (a path, `..`, another kind's key) is refused.
pub fn playable_path(kind: PlayableKind, key: &str) -> Option<PathBuf> {
    if key.len() != 32 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let path = {
        let map = PLAYABLE.lock().unwrap_or_else(|e| e.into_inner());
        match map.get(key) {
            Some((k, p)) if *k == kind => p.clone(),
            _ => return None,
        }
    };
    let allowed = match kind {
        PlayableKind::Video => is_video_file(&path),
        PlayableKind::Subtitle => has_extension(&path, &SUBTITLE_EXTENSIONS),
        PlayableKind::EmbeddedSubtitle(_) => is_video_file(&path),
    };
    (allowed && is_regular_file(&path)).then_some(path)
}

/// The Content-Type a video file is served with.
pub fn video_content_type(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        "ts" => "video/mp2t",
        "flv" => "video/x-flv",
        _ => "application/octet-stream",
    }
}

/// A parsed `Range: bytes=…` header for a file of `size` bytes: the inclusive byte range to
/// send, `Ok(None)` for the whole file (no header, or one this does not handle), and `Err(())`
/// when the range cannot be satisfied.
#[allow(clippy::result_unit_err)] // Err(()) only means "answer 416"
pub fn parse_byte_range(header: Option<&str>, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(spec) = header.map(str::trim).and_then(|h| h.strip_prefix("bytes=")) else {
        return Ok(None);
    };
    // Several ranges are answered with the whole file, which is allowed.
    if spec.contains(',') {
        return Ok(None);
    }
    let Some((start, end)) = spec.trim().split_once('-') else {
        return Ok(None);
    };
    let (start, end) = (start.trim(), end.trim());
    if size == 0 {
        return Err(());
    }
    if start.is_empty() {
        let suffix: u64 = end.parse().map_err(|_| ())?;
        if suffix == 0 {
            return Err(());
        }
        return Ok(Some((size.saturating_sub(suffix), size - 1)));
    }
    let start: u64 = start.parse().map_err(|_| ())?;
    if start >= size {
        return Err(());
    }
    let end = if end.is_empty() {
        size - 1
    } else {
        let end: u64 = end.parse().map_err(|_| ())?;
        if end < start {
            return Err(());
        }
        end.min(size - 1)
    };
    Ok(Some((start, end)))
}

// ---------------------------------------------------------------------------------------
// Subtitles stored inside a video file (the web engine cannot read them itself)

const EMBEDDED_VIDEO_EXTENSIONS: [&str; 2] = ["mkv", "webm"];
/// Converted track text is capped; a real subtitle track is far smaller.
const MAX_EMBEDDED_VTT_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddedTrack {
    pub index: u32,
    pub label: String,
}

/// Only text codecs ffmpeg can turn into WebVTT; PGS, dvdsub and the like are images.
pub fn is_text_subtitle_codec(codec: &str) -> bool {
    matches!(codec, "subrip" | "srt" | "ass" | "ssa" | "webvtt")
}

/// "eng [Full Subtitles]": the language comes first, where the player's language matching
/// reads it, and the title stays in brackets so two tracks with the same title differ.
pub fn embedded_label(index: u32, language: Option<String>, title: Option<String>) -> String {
    match (language, title) {
        (Some(l), Some(t)) => format!("{} [{}]", l, t),
        (Some(l), None) => format!("{} [in file]", l),
        (None, Some(t)) => format!("{} [in file]", t),
        (None, None) => format!("Track {} [in file]", index),
    }
}

/// The text tracks in `ffprobe -of json` output, in file order.
pub fn parse_embedded_tracks(json: &str) -> Vec<EmbeddedTrack> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let streams = value.get("streams").and_then(|s| s.as_array()).cloned().unwrap_or_default();
    streams
        .iter()
        .filter_map(|stream| {
            let index = u32::try_from(stream.get("index")?.as_u64()?).ok()?;
            if !is_text_subtitle_codec(stream.get("codec_name")?.as_str()?) {
                return None;
            }
            let tag = |name: &str| {
                stream
                    .get("tags")
                    .and_then(|t| t.get(name))
                    .and_then(|v| v.as_str())
                    .map(|v| v.chars().filter(|c| !c.is_control()).collect::<String>())
                    .filter(|v| !v.trim().is_empty())
            };
            Some(EmbeddedTrack { index, label: embedded_label(index, tag("language"), tag("title")) })
        })
        .collect()
}

fn tool_missing_logged() -> bool {
    static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed)
}

/// The text subtitle tracks stored inside `video` (MKV/WebM only). Without ffprobe, or on any
/// failure, this is empty and playback uses sidecars only.
pub fn embedded_subtitle_tracks(video: &Path) -> Vec<EmbeddedTrack> {
    if !has_extension(video, &EMBEDDED_VIDEO_EXTENSIONS) {
        return Vec::new();
    }
    let Ok(path) = std::fs::canonicalize(video) else {
        return Vec::new();
    };
    let mut cmd = crate::commands::player::sanitized_command("ffprobe");
    cmd.args(["-v", "error", "-select_streams", "s", "-show_entries"])
        .args(["stream=index,codec_name:stream_tags=language,title", "-of", "json", "-i"])
        .arg(&path);
    match run_capped(cmd, PROBE_DEADLINE, 1024 * 1024) {
        Ok(out) => parse_embedded_tracks(&String::from_utf8_lossy(&out)),
        Err(e) => {
            if !tool_missing_logged() {
                tracing::info!("ffprobe failed, embedded subtitles are not offered: {}", e);
            }
            Vec::new()
        }
    }
}

const PROBE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);
const CONVERT_DEADLINE: std::time::Duration = std::time::Duration::from_secs(60);

/// Runs `cmd` and returns its stdout. The child is killed and reaped when it runs past
/// `deadline` or writes more than `limit` bytes, and on every error path.
pub fn run_capped(mut cmd: std::process::Command, deadline: std::time::Duration, limit: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    use std::sync::atomic::{AtomicBool, Ordering};
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("no output pipe".to_string());
    };
    let exceeded = std::sync::Arc::new(AtomicBool::new(false));
    let flag = exceeded.clone();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.take(limit + 1).read_to_end(&mut bytes);
        if bytes.len() as u64 > limit {
            flag.store(true, Ordering::Relaxed);
        }
        bytes
    });
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
        if exceeded.load(Ordering::Relaxed) || started.elapsed() > deadline {
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let bytes = reader.join().map_err(|_| "reader failed".to_string())?;
    if exceeded.load(Ordering::Relaxed) {
        return Err("the tool wrote too much".to_string());
    }
    match status {
        Some(s) if s.success() && !bytes.is_empty() => Ok(bytes),
        Some(_) => Err("the tool failed".to_string()),
        None => Err("the tool timed out or wrote too much".to_string()),
    }
}

/// The proxy key for stream `index` of `video`.
pub fn register_embedded_subtitle(video: &Path, index: u32) -> std::io::Result<String> {
    register_playable(PlayableKind::EmbeddedSubtitle(index), &std::fs::canonicalize(video)?)
}

/// The video and stream index behind an embedded-subtitle key.
pub fn embedded_subtitle_source(key: &str) -> Option<(PathBuf, u32)> {
    let index = {
        let map = PLAYABLE.lock().unwrap_or_else(|e| e.into_inner());
        match map.get(key) {
            Some((PlayableKind::EmbeddedSubtitle(i), _)) => *i,
            _ => return None,
        }
    };
    playable_path(PlayableKind::EmbeddedSubtitle(index), key).map(|p| (p, index))
}

static EMBEDDED_VTT_CACHE: Lazy<Mutex<HashMap<String, String>>> = Lazy::new(|| Mutex::new(HashMap::new()));
/// One lock per key, so two requests for the same track run one ffmpeg.
static EMBEDDED_VTT_LOCKS: Lazy<Mutex<HashMap<String, std::sync::Arc<Mutex<()>>>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

fn cached_vtt(key: &str) -> Option<String> {
    EMBEDDED_VTT_CACHE.lock().unwrap_or_else(|e| e.into_inner()).get(key).cloned()
}

/// Stream `index` of `video` as WebVTT, converted once per session.
// shortcut: one ffmpeg run per track, not one pass for all tracks; upgrade if files with many tracks feel slow.
pub fn embedded_subtitle_vtt(key: &str, video: &Path, index: u32) -> Result<String, String> {
    if let Some(text) = cached_vtt(key) {
        return Ok(text);
    }
    let lock = EMBEDDED_VTT_LOCKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(key.to_string())
        .or_default()
        .clone();
    let _running = lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(text) = cached_vtt(key) {
        return Ok(text);
    }
    let mut cmd = crate::commands::player::sanitized_command("ffmpeg");
    cmd.args(["-nostdin", "-v", "error", "-i"])
        .arg(video)
        .args(["-map", &format!("0:{}", index), "-f", "webvtt", "-"]);
    let bytes = run_capped(cmd, CONVERT_DEADLINE, MAX_EMBEDDED_VTT_BYTES)
        .map_err(|e| format!("Could not read the subtitle track: {}", e))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    EMBEDDED_VTT_CACHE.lock().unwrap_or_else(|e| e.into_inner()).insert(key.to_string(), text.clone());
    Ok(text)
}
