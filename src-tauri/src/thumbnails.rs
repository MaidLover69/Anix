//! Seek-bar preview pictures for "Your files": one background ffmpeg run per local video makes
//! sprite sheets (10x10 JPEG tiles, one frame every `max(5 s, duration / 200)`) and a small
//! index, kept under the app's cache folder (`thumbs/`, 300 MB in total, oldest set evicted).
//!
//! A set is built in a temporary folder and renamed when complete, so a half-made set is never
//! served. The command answers with the sheets as `data:image/jpeg;base64,...` strings, not
//! proxy URLs: the page's CSP (`img-src`) does not allow `http://127.0.0.1` and must not be
//! loosened. At most 200 frames means at most two sheets, each well under 400 KB.

use crate::local_media::{playable_path, PlayableKind};
use base64::Engine;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const TILE_WIDTH: u32 = 160;
pub const COLUMNS: u32 = 10;
pub const ROWS: u32 = 10;
const MIN_INTERVAL_S: f64 = 5.0;
const TARGET_FRAMES: f64 = 200.0;
/// Total size of the folder before the oldest sets are removed.
pub const CAP_BYTES: u64 = 300 * 1024 * 1024;
const INDEX_FILE: &str = "index.json";
const TEMP_PREFIX: &str = ".tmp-";

/// What `seek_thumbnails` returns; the page reads these names.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SeekThumbs {
    pub interval_s: f64,
    pub tile_width: u32,
    pub tile_height: u32,
    pub columns: u32,
    pub rows: u32,
    pub count: u32,
    pub sheets: Vec<String>,
}

/// The index file of a finished set.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThumbIndex {
    pub interval_s: f64,
    pub tile_width: u32,
    pub tile_height: u32,
    pub columns: u32,
    pub rows: u32,
    pub count: u32,
    pub sheet_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Probe {
    pub duration_s: f64,
    pub width: u32,
    pub height: u32,
}

pub fn interval_for(duration_s: f64) -> f64 {
    let wanted = (duration_s / TARGET_FRAMES).max(MIN_INTERVAL_S);
    (wanted * 1000.0).round() / 1000.0
}

pub fn frame_count(duration_s: f64, interval_s: f64) -> u32 {
    if !(duration_s.is_finite() && duration_s > 0.0 && interval_s > 0.0) {
        return 0;
    }
    (duration_s / interval_s).ceil() as u32
}

pub fn sheet_count(count: u32) -> u32 {
    count.div_ceil(COLUMNS * ROWS)
}

/// (sheet, column, row) of frame `i`; the frame shows time `i * interval`.
pub fn frame_position(i: u32, columns: u32, rows: u32) -> (u32, u32, u32) {
    let per_sheet = columns * rows;
    let within = i % per_sheet;
    (i / per_sheet, within % columns, within / columns)
}

/// Height of a tile for a video of `width` x `height`, even; 16:9 when unknown.
pub fn tile_height(width: u32, height: u32) -> u32 {
    let raw = if width == 0 || height == 0 { TILE_WIDTH * 9 / 16 } else { TILE_WIDTH * height / width };
    ((raw.max(2) + 1) / 2) * 2
}

/// Duration and picture size from the text `ffmpeg -i file` prints on stderr.
pub fn parse_probe(text: &str) -> Option<Probe> {
    let after = &text[text.find("Duration:")? + "Duration:".len()..];
    let clock = after.trim_start().split(|c: char| c == ',' || c.is_whitespace()).next()?;
    let mut parts = clock.split(':');
    let (h, m, s) = (parts.next()?, parts.next()?, parts.next()?);
    let duration_s = h.parse::<f64>().ok()? * 3600.0 + m.parse::<f64>().ok()? * 60.0 + s.parse::<f64>().ok()?;
    let video = text.lines().find(|l| l.contains("Video:"))?;
    let (width, height) = video
        .split(|c: char| !(c.is_ascii_digit() || c == 'x'))
        .filter_map(|t| t.split_once('x'))
        .filter_map(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
        .find(|(w, h)| *w >= 16 && *h >= 16)?;
    (duration_s.is_finite() && duration_s > 0.0).then_some(Probe { duration_s, width, height })
}

/// ffmpeg's arguments for one set: sheets `0.jpg`, `1.jpg`, ... in `out_dir`. No shell is
/// involved; the input follows `-i` as an absolute path, so it can never read as an option.
pub fn ffmpeg_args(input: &Path, interval_s: f64, tile_h: u32, out_dir: &Path) -> Vec<OsString> {
    let input = if input.is_absolute() { input.to_path_buf() } else { Path::new("/").join(input) };
    let filter = format!(
        "fps=1000/{}:round=up,scale={}:{},format=yuvj420p,tile={}x{}",
        (interval_s * 1000.0).round() as u64,
        TILE_WIDTH,
        tile_h,
        COLUMNS,
        ROWS
    );
    let mut args: Vec<OsString> = ["-hide_banner", "-v", "error", "-nostdin", "-y", "-i"].iter().map(OsString::from).collect();
    args.push(input.into_os_string());
    args.extend(["-an", "-sn", "-dn", "-vf"].iter().map(OsString::from));
    args.push(filter.into());
    args.extend(["-q:v", "6", "-start_number", "0", "-f", "image2"].iter().map(OsString::from));
    args.push(out_dir.join("%d.jpg").into_os_string());
    args
}

/// Hash of the file's identity: a changed file gets a new set.
pub fn cache_key(path: &Path, size: u64, mtime_nanos: u128) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(path.as_os_str().as_encoded_bytes());
    hash.update([0]);
    hash.update(size.to_le_bytes());
    hash.update(mtime_nanos.to_le_bytes());
    hash.finalize().iter().take(16).map(|b| format!("{:02x}", b)).collect()
}

pub fn key_for(video: &Path) -> Option<String> {
    let canonical = std::fs::canonicalize(video).ok()?;
    let meta = std::fs::metadata(&canonical).ok()?;
    let nanos = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some(cache_key(&canonical, meta.len(), nanos))
}

/// The cache folder (follows `--profile`, which sets the XDG folders).
pub fn cache_root() -> Option<PathBuf> {
    dirs::cache_dir().map(|dir| dir.join(crate::db::APP_DIR_NAME).join("thumbs"))
}

pub fn find_in_path(name: &str, path_var: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path_var).map(|dir| dir.join(name)).find(|candidate| candidate.is_file())
}

fn read_index(dir: &Path) -> Option<ThumbIndex> {
    let index: ThumbIndex = serde_json::from_slice(&std::fs::read(dir.join(INDEX_FILE)).ok()?).ok()?;
    let complete = index.sheet_count > 0 && (0..index.sheet_count).all(|n| dir.join(format!("{}.jpg", n)).is_file());
    complete.then_some(index)
}

/// The finished set of `video`, if there is one.
pub fn ready_set(root: &Path, video: &Path) -> Option<ThumbIndex> {
    read_index(&root.join(key_for(video)?))
}

fn dir_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .map(|entries| entries.flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum())
        .unwrap_or(0)
}

fn sets(root: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
    let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !e.file_name().to_string_lossy().starts_with(TEMP_PREFIX))
        .map(|e| {
            let path = e.path();
            let made = std::fs::metadata(path.join(INDEX_FILE)).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            (path.clone(), dir_size(&path), made)
        })
        .collect()
}

/// Removes the oldest sets until the folder fits `cap`; the set named `keep` always stays.
pub fn evict(root: &Path, cap: u64, keep: &str) {
    let mut all = sets(root);
    let mut total: u64 = all.iter().map(|s| s.1).sum();
    all.sort_by_key(|s| s.2);
    for (path, size, _) in all {
        if total <= cap {
            break;
        }
        if path.file_name().is_some_and(|n| n == keep) {
            continue;
        }
        if std::fs::remove_dir_all(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

/// Deletes every set (Settings, "Clear cache"); returns the bytes freed.
pub fn clear(root: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(root) else { return 0 };
    let mut freed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        // Only folders of this cache; a link is removed, never followed.
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            let size = dir_size(&path);
            if std::fs::remove_dir_all(&path).is_ok() {
                freed += size;
            }
        }
    }
    freed
}

/// Makes the set for `video` (blocking). `ffmpeg` is the program to run.
pub fn generate(root: &Path, video: &Path, ffmpeg: &str) -> Result<(), String> {
    let video = std::fs::canonicalize(video).map_err(|e| format!("{}: {}", video.display(), e))?;
    let key = key_for(&video).ok_or("the file could not be read")?;
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let output = crate::commands::player::sanitized_command(ffmpeg)
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(&video)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("ffmpeg could not be started: {}", e))?;
    let probe = parse_probe(&String::from_utf8_lossy(&output.stderr)).ok_or("the duration could not be read")?;
    let interval = interval_for(probe.duration_s);
    let count = frame_count(probe.duration_s, interval);
    let tile_h = tile_height(probe.width, probe.height);

    let temp = root.join(format!("{}{}", TEMP_PREFIX, key));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
    let made = run_ffmpeg(ffmpeg, &video, interval, tile_h, &temp).and_then(|()| {
        let index = ThumbIndex { interval_s: interval, tile_width: TILE_WIDTH, tile_height: tile_h, columns: COLUMNS, rows: ROWS, count, sheet_count: sheet_count(count) };
        let complete = (0..index.sheet_count).all(|n| temp.join(format!("{}.jpg", n)).metadata().is_ok_and(|m| m.len() > 0));
        if !complete || count == 0 {
            return Err("ffmpeg made fewer sheets than expected".to_string());
        }
        std::fs::write(temp.join(INDEX_FILE), serde_json::to_vec(&index).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let dest = root.join(&key);
        let _ = std::fs::remove_dir_all(&dest);
        std::fs::rename(&temp, &dest).map_err(|e| e.to_string())
    });
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&temp);
    } else {
        evict(root, CAP_BYTES, &key);
    }
    made
}

/// ffmpeg at the lowest priority (`nice`), so playback is not slowed down.
fn run_ffmpeg(ffmpeg: &str, video: &Path, interval: f64, tile_h: u32, temp: &Path) -> Result<(), String> {
    let args = ffmpeg_args(video, interval, tile_h, temp);
    let mut command = crate::commands::player::sanitized_command("nice");
    command.args(["-n", "19", ffmpeg]).args(args).stdin(std::process::Stdio::null());
    let output = command.output().map_err(|e| format!("ffmpeg could not be started: {}", e))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("ffmpeg failed: {}", String::from_utf8_lossy(&output.stderr).lines().last().unwrap_or("")))
    }
}

enum Job {
    Running,
    Failed,
}

static JOBS: Lazy<Mutex<HashMap<String, Job>>> = Lazy::new(|| Mutex::new(HashMap::new()));
/// One ffmpeg thumbnail run at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn jobs() -> std::sync::MutexGuard<'static, HashMap<String, Job>> {
    JOBS.lock().unwrap_or_else(|e| e.into_inner())
}

/// True when generation for `video` failed in this run (it is not tried again).
pub fn failed(video: &Path) -> bool {
    key_for(video).is_some_and(|key| matches!(jobs().get(&key), Some(Job::Failed)))
}

/// The finished set, or `None`; the first call also starts the background run. Without
/// `ffmpeg` nothing happens and nothing is reported.
pub fn ensure(root: &Path, video: &Path, ffmpeg: Option<&str>) -> Option<ThumbIndex> {
    let key = key_for(video)?;
    if let Some(index) = read_index(&root.join(&key)) {
        return Some(index);
    }
    let ffmpeg = ffmpeg?.to_string();
    if jobs().insert(key.clone(), Job::Running).is_some() {
        // Running or failed already: put it back as it was.
        return None;
    }
    let (root, video) = (root.to_path_buf(), video.to_path_buf());
    let spawned = std::thread::Builder::new().name("seek-thumbnails".into()).spawn(move || {
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        match generate(&root, &video, &ffmpeg) {
            Ok(()) => {
                jobs().remove(&key);
            }
            Err(e) => {
                tracing::warn!("seek thumbnails could not be made: {}", e);
                jobs().insert(key, Job::Failed);
            }
        }
    });
    if let Err(e) = spawned {
        tracing::warn!("seek thumbnails could not be started: {}", e);
    }
    None
}

/// The registered video behind one of this proxy's own `<base>/local/<key>` links.
fn video_of_url(url: &str, proxy_base: &str) -> Option<(String, PathBuf)> {
    let rest = url.strip_prefix(proxy_base)?.strip_prefix("/local/")?;
    let key = rest.split(['?', '#']).next()?;
    Some((key.to_string(), playable_path(PlayableKind::Video, key)?))
}

/// What the command answers: the sheets of a finished set, else `None` (and a run is started).
pub fn lookup(url: &str, proxy_base: &str, root: &Path, ffmpeg: Option<&str>) -> Option<SeekThumbs> {
    let (_, video) = video_of_url(url, proxy_base)?;
    let index = ensure(root, &video, ffmpeg)?;
    let dir = root.join(key_for(&video)?);
    let sheets = (0..index.sheet_count)
        .map(|n| {
            let bytes = std::fs::read(dir.join(format!("{}.jpg", n))).ok()?;
            Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(SeekThumbs {
        interval_s: index.interval_s,
        tile_width: index.tile_width,
        tile_height: index.tile_height,
        columns: index.columns,
        rows: index.rows,
        count: index.count,
        sheets,
    })
}

/// Settings, "Clear cache".
pub fn clear_cache() -> u64 {
    cache_root().map_or(0, |root| clear(&root))
}

/// Pictures for the seek bar of a local episode, from the stream URL the player got.
#[tauri::command]
pub async fn seek_thumbnails(url: String) -> Result<Option<SeekThumbs>, String> {
    let base = crate::stream_proxy::start()?;
    let Some(root) = cache_root() else { return Ok(None) };
    let ffmpeg = find_in_path("ffmpeg", &std::env::var_os("PATH").unwrap_or_default());
    Ok(lookup(&url, &base, &root, ffmpeg.as_deref().and_then(Path::to_str)))
}
