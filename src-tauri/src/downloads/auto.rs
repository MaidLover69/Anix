//! Download ahead: the rows Anix queues by itself (they carry an `auto-` id, so no column is
//! needed), and the hold that makes every download of the app wait for a loading stream.

use super::{cancel_download, disk_space, estimated_bytes, lock, notify_queue, ACTIVE};
use crate::db;
use crate::error::AppError;
use crate::models::DownloadRecord;
use once_cell::sync::Lazy;
use sqlx::SqlitePool;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

pub const AUTO_ID_PREFIX: &str = "auto-";

pub fn is_auto(id: &str) -> bool {
    id.starts_with(AUTO_ID_PREFIX)
}

// --- streaming comes first ------------------------------------------------------------------

static STREAM_LOADING: AtomicBool = AtomicBool::new(false);
/// Counts the reports, so a release that a newer report overtook does nothing. The flag is only
/// written while this is locked.
static REPORTS: Mutex<u64> = Mutex::new(0);
/// Autoplay opens the next episode right after one is loaded: no short burst in between.
const SETTLE: Duration = Duration::from_secs(5);
static SETTLE_FOR_TESTS: Mutex<Option<Duration>> = Mutex::new(None);
/// Rows being stopped to wait, so their job keeps the partial files.
static PAUSING: Lazy<Mutex<HashSet<String>>> = Lazy::new(Default::default);

pub fn stream_loading() -> bool {
    STREAM_LOADING.load(Ordering::SeqCst)
}

#[doc(hidden)]
pub fn set_settle_delay_for_tests(delay: Duration) {
    *lock(&SETTLE_FOR_TESTS) = Some(delay);
}

pub(super) fn pausing(id: &str) -> bool {
    lock(&PAUSING).contains(id)
}

/// Whether an online episode is playing and not yet entirely loaded. While it is, running
/// running downloads stop (keeping what they fetched) and none start. "Pause all" is separate.
pub async fn set_stream_loading(pool: &SqlitePool, loading: bool) {
    let report = {
        let mut reports = lock(&REPORTS);
        *reports += 1;
        if loading {
            STREAM_LOADING.store(true, Ordering::SeqCst);
        }
        *reports
    };
    if loading {
        let running: Vec<String> = lock(&ACTIVE).keys().cloned().collect();
        for id in running {
            pause(pool, &id).await;
        }
        return;
    }
    let delay = lock(&SETTLE_FOR_TESTS).unwrap_or(SETTLE);
    tokio::spawn(async move {
        tokio::time::sleep(delay).await;
        {
            let reports = lock(&REPORTS);
            if *reports != report {
                return;
            }
            STREAM_LOADING.store(false, Ordering::SeqCst);
        }
        notify_queue();
    });
}

/// Stops the job of `id` and puts its row back in the queue.
pub(super) async fn pause(pool: &SqlitePool, id: &str) {
    lock(&PAUSING).insert(id.to_string());
    let was_running = cancel_download(id).await;
    lock(&PAUSING).remove(id);
    if was_running {
        if let Err(e) = db::pause_download(pool, id).await {
            tracing::warn!("Could not put download {} back in the queue: {}", id, e);
        }
    }
}

// --- room on the disk -----------------------------------------------------------------------

const DEFAULT_KEEP_FREE_GB: u64 = 10;
static KEEP_FREE_FOR_TESTS: Mutex<Option<i64>> = Mutex::new(None);
type Warn = Box<dyn Fn() + Send>;
static LOW_SPACE: Mutex<Option<Warn>> = Mutex::new(None);

#[doc(hidden)]
pub fn set_keep_free_for_tests(bytes: Option<i64>) {
    *lock(&KEEP_FREE_FOR_TESTS) = bytes;
}

/// `warn` is called the first time, and only the first time, the disk stops an automatic download.
pub fn on_low_space(warn: impl Fn() + Send + 'static) {
    *lock(&LOW_SPACE) = Some(Box::new(warn));
}

fn keep_free_bytes() -> i64 {
    lock(&KEEP_FREE_FOR_TESTS).unwrap_or_else(|| {
        let gb = super::read_settings()
            .and_then(|s| s.get("download_ahead_keep_free_gb").and_then(serde_json::Value::as_u64))
            .unwrap_or(DEFAULT_KEEP_FREE_GB);
        (gb.min(100_000) as i64) << 30
    })
}

/// Whether `downloads` more episodes of `quality` leave the wanted space free in `dir`. A disk
/// that cannot be read does not stop anything.
fn has_room(dir: &Path, quality: &str, downloads: usize) -> bool {
    let Some((free, _)) = disk_space(dir) else { return true };
    let needed = estimated_bytes(quality).saturating_mul(downloads as i64);
    let room = free.saturating_sub(needed) >= keep_free_bytes();
    if !room {
        if let Some(warn) = lock(&LOW_SPACE).take() {
            warn();
        }
    }
    room
}

/// The check right before a start: whether the queue may claim an automatic row now.
pub(super) async fn may_start(pool: &SqlitePool, dir: impl FnOnce() -> Option<std::path::PathBuf> + Send + 'static) -> bool {
    let Ok(rows) = db::get_all_downloads(pool).await else { return false };
    // What runs now needs its room too.
    let running = rows.iter().filter(|r| r.status == db::STATUS_DOWNLOADING).count();
    let Some(next) = rows.into_iter().find(|r| is_auto(&r.id) && r.status == db::STATUS_QUEUED) else { return true };
    tokio::task::spawn_blocking(move || dir().is_none_or(|dir| has_room(&dir, &next.quality, running + 1)))
        .await
        .unwrap_or(false)
}

// --- queueing -------------------------------------------------------------------------------

type Episode = (i64, i64, String);

fn episode_of(anilist_id: i64, episode_num: f64, category: &str) -> Episode {
    (anilist_id, (episode_num * 100.0).round() as i64, category.to_ascii_lowercase())
}

fn episode_key(r: &DownloadRecord) -> Episode {
    episode_of(r.anilist_id, r.episode_num, &r.category)
}

/// Episodes the user deleted (or watched while queued) in this run: not downloaded again.
static DELETED: Lazy<Mutex<HashSet<Episode>>> = Lazy::new(Default::default);

pub fn remember_deleted(record: &DownloadRecord) {
    lock(&DELETED).insert(episode_key(record));
}

/// Queues those of `records` that are not saved, queued or deleted this run, while there is room
/// in `dir`. An automatic row that failed before gets another try, from what it already fetched.
/// Returns how many rows were queued.
pub async fn queue_auto(pool: &SqlitePool, dir: &Path, records: Vec<DownloadRecord>) -> Result<usize, AppError> {
    // Both triggers may ask at once.
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let rows = db::get_all_downloads(pool).await?;
    let failed_auto = |r: &&DownloadRecord| is_auto(&r.id) && r.status == db::STATUS_FAILED;
    let mut known: HashSet<Episode> = rows.iter().filter(|r| !failed_auto(r)).map(episode_key).collect();
    let mut open = rows.iter().filter(|r| r.status == db::STATUS_QUEUED || r.status == db::STATUS_DOWNLOADING).count();
    let mut added = 0;
    for mut record in records {
        let key = episode_key(&record);
        if lock(&DELETED).contains(&key) || !known.insert(key.clone()) {
            continue;
        }
        if !has_room(dir, &record.quality, open + 1) {
            break;
        }
        if let Some(row) = rows.iter().filter(failed_auto).find(|r| episode_key(r) == key) {
            if super::retry_download(pool, &row.id).await.map_err(AppError::Other)? {
                open += 1;
                added += 1;
            }
            continue;
        }
        if !is_auto(&record.id) {
            record.id = format!("{AUTO_ID_PREFIX}{}", record.id);
        }
        record.status = db::STATUS_QUEUED.to_string();
        record.progress = 0.0;
        record.file_path = None;
        record.file_size = None;
        record.error_msg = None;
        db::create_download(pool, &record).await?;
        open += 1;
        added += 1;
    }
    if added > 0 {
        notify_queue();
    }
    Ok(added)
}

/// The user watched an episode Anix was still going to download: the unfinished automatic row
/// and its partial files go.
pub async fn drop_auto(pool: &SqlitePool, dir: &Path, anilist_id: i64, episode_num: f64, category: &str) -> Result<(), AppError> {
    let wanted = episode_of(anilist_id, episode_num, category);
    let rows = db::get_all_downloads(pool).await?;
    for row in rows.into_iter().filter(|r| is_auto(&r.id) && r.status != db::STATUS_COMPLETED && episode_key(r) == wanted) {
        remember_deleted(&row);
        cancel_download(&row.id).await;
        // It may have finished since the list was read; a saved episode stays.
        if !db::delete_unfinished_download(pool, &row.id).await? {
            continue;
        }
        let dir = dir.to_path_buf();
        let _ = tokio::task::spawn_blocking(move || super::remove_resume_files(&dir, &row)).await;
    }
    Ok(())
}
