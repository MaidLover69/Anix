//! `anix --cli d` and `downloads`: episodes queued in the app's downloads table and run in this
//! process with the app's own queue code (same folder, names, checks and tries). Every row this
//! process runs carries its owner mark, so the app leaves it alone while the process lives and
//! takes it over when the process is gone; rows owned by anyone else are never touched here.

use super::args::{DownloadsCmd, Target, WatchOpts};
use super::episodes::Episodes;
use super::out::{self, Out, EXIT_FAILED, EXIT_NOT_FOUND, EXIT_OK, EXIT_USAGE};
use super::session::{failure_exit, require_extension, resolve_title, Ui};
use super::watch::{Deps, Title};
use crate::db;
use crate::downloads;
use crate::i18n;
use crate::models::DownloadRecord;
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::signal::unix::Signal;
use tokio::sync::watch;

/// Episodes downloaded at the same time from the command line.
const PARALLEL: usize = 2;
/// How often the progress is looked at, and how often an unchanged-status line may repeat.
const TICK: Duration = Duration::from_secs(1);
const PROGRESS_EVERY: Duration = Duration::from_secs(5);

/// What `queue_episodes` did.
#[derive(Debug, Default, PartialEq)]
pub struct Queued {
    pub ids: Vec<String>,
    /// Episodes left out because the app already has a download for them.
    pub skipped: Vec<u32>,
}

/// Adds `QUEUED` rows owned by `owner` for `numbers` of `title`, as the app's own dialog does
/// (provider `auto` or the one extension, the saved quality). An episode that already has a
/// download that did not fail is left out; a failed one is taken over and tried again.
pub async fn queue_episodes(pool: &SqlitePool, title: &Title, numbers: &[u32], dub: bool, ext: Option<&str>, quality: &str, owner: &str) -> Result<Queued, String> {
    let category = if dub { "dub" } else { "sub" };
    let existing = db::get_all_downloads(pool).await.map_err(|e| e.to_string())?;
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    let mut queued = Queued::default();
    // Rows this run added; the rest of `queued.ids` are failed rows it took over.
    let mut created: Vec<String> = Vec::new();
    for (index, &number) in numbers.iter().enumerate() {
        let have = existing.iter().any(|r| {
            r.anilist_id == title.id && (r.episode_num - f64::from(number)).abs() < 0.01 && r.category == category && r.status != db::STATUS_FAILED
        });
        if have {
            queued.skipped.push(number);
            continue;
        }
        // A failed row is tried again (like `downloads retry`), not duplicated.
        let failed = existing.iter().find(|r| {
            r.anilist_id == title.id && (r.episode_num - f64::from(number)).abs() < 0.01 && r.category == category && r.status == db::STATUS_FAILED
        });
        if let Some(row) = failed {
            match db::take_download(pool, &row.id, owner).await {
                Ok(true) => {
                    // This run's choices, as a new row would carry them.
                    let _ = sqlx::query("UPDATE downloads SET provider = ?1, quality = ?2 WHERE id = ?3")
                        .bind(ext.unwrap_or("auto"))
                        .bind(quality)
                        .bind(&row.id)
                        .execute(pool)
                        .await;
                    queued.ids.push(row.id.clone());
                }
                Ok(false) => queued.skipped.push(number),
                Err(e) => return Err(undo(pool, &created, owner, e.to_string()).await),
            }
            continue;
        }
        let record = DownloadRecord {
            id: format!("cli-{:x}-{:x}-{}", nanos, std::process::id(), index),
            anilist_id: title.id,
            episode_num: f64::from(number),
            series_title: title.title.clone(),
            provider: ext.unwrap_or("auto").to_string(),
            category: category.to_string(),
            quality: quality.to_string(),
            status: db::STATUS_QUEUED.to_string(),
            ..Default::default()
        };
        match db::create_download_owned(pool, &record, Some(owner)).await {
            Ok(id) => {
                created.push(id.clone());
                queued.ids.push(id);
            }
            Err(e) => return Err(undo(pool, &created, owner, e.to_string()).await),
        }
    }
    Ok(queued)
}

/// The run reports an error, so the app must not pick up what it queued: the rows it added go,
/// and the failed rows it took over go back to `FAILED` with this error (never deleted).
async fn undo(pool: &SqlitePool, created: &[String], owner: &str, error: String) -> String {
    let _ = db::remove_queued_owned_downloads(pool, created, owner).await;
    let _ = db::release_owner_failing_open(pool, owner, &error).await;
    error
}

/// The queue in a stable order, numbered from 1: oldest first.
pub async fn numbered(pool: &SqlitePool) -> Result<Vec<(usize, DownloadRecord, Option<String>)>, String> {
    let mut rows = db::get_all_downloads(pool).await.map_err(|e| e.to_string())?;
    rows.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));
    let owners: HashMap<String, String> = db::list_download_owners(pool).await.map_err(|e| e.to_string())?.into_iter().collect();
    Ok(rows.into_iter().enumerate().map(|(i, r)| (i + 1, r.clone(), owners.get(&r.id).cloned())).collect())
}

fn episode_text(record: &DownloadRecord) -> String {
    crate::providers::common::fmt_ep(record.episode_num)
}

/// The progress line of a row in the user's language; nothing for a row that has not started.
pub fn row_line(lang: &str, record: &DownloadRecord) -> Option<String> {
    let episode = episode_text(record);
    let vars = [("title", record.series_title.as_str()), ("episode", episode.as_str())];
    match record.status.as_str() {
        db::STATUS_DOWNLOADING => {
            let percent = ((record.progress * 100.0) as i64).clamp(0, 100).to_string();
            Some(crate::cli::out::fill(lang, "cli_dl_progress", &[vars[0], vars[1], ("percent", &percent)]))
        }
        db::STATUS_COMPLETED => Some(crate::cli::out::fill(lang, "cli_dl_done", &[vars[0], vars[1], ("path", record.file_path.as_deref().unwrap_or(""))])),
        db::STATUS_FAILED => Some(crate::cli::out::fill(lang, "cli_dl_failed", &[vars[0], vars[1], ("reason", record.error_msg.as_deref().unwrap_or(""))])),
        _ => None,
    }
}

fn status_text(lang: &str, status: &str) -> String {
    let key = match status {
        db::STATUS_DOWNLOADING => "cli_dl_st_downloading",
        db::STATUS_COMPLETED => "cli_dl_st_completed",
        db::STATUS_FAILED => "cli_dl_st_failed",
        _ => "cli_dl_st_queued",
    };
    i18n::text(lang, key).to_string()
}

/// Prints a line for every row of `ids` whose status changed, and every [`PROGRESS_EVERY`] for
/// the ones still downloading.
async fn report(pool: &SqlitePool, ids: &[String], seen: &mut HashMap<String, (String, Instant)>, lang: &str) {
    let Ok(rows) = db::get_all_downloads(pool).await else { return };
    for record in rows.iter().filter(|r| ids.contains(&r.id)) {
        let due = match seen.get(&record.id) {
            None => record.status != db::STATUS_QUEUED,
            Some((status, at)) => *status != record.status || (record.status == db::STATUS_DOWNLOADING && at.elapsed() >= PROGRESS_EVERY),
        };
        if due {
            if let Some(line) = row_line(lang, record) {
                println!("{}", line);
            }
            seen.insert(record.id.clone(), (record.status.clone(), Instant::now()));
        }
    }
}

/// The owner lock and the Ctrl+C handler of a run, both in place before any row is queued or
/// claimed, so an interrupt can never leave rows owned by a process that is gone.
pub fn start_run() -> Option<(downloads::OwnerLock, Signal)> {
    let interrupt = match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt()) {
        Ok(signal) => signal,
        Err(e) => {
            out::error(&e.to_string());
            return None;
        }
    };
    match downloads::OwnerLock::acquire() {
        Ok(lock) => Some((lock, interrupt)),
        Err(e) => {
            out::error(&e.to_string());
            None
        }
    }
}

/// Runs the rows `owner` owns until they are done or Ctrl+C. Whatever is not done is left
/// `FAILED` (Try again works) and everything is released. The exit code is 0 when all of `ids`
/// finished.
async fn run_owned(deps: &Deps, out: Out, ids: &[String], owner: &str, interrupt: &mut Signal) -> i32 {
    let lang = i18n::current();
    let (stop_tx, stop_rx) = watch::channel(false);
    let lookup = downloads::lookup_from_state(deps.state.clone());
    let mut queue = tokio::spawn(downloads::run_owned_queue(deps.pool.clone(), lookup, None, owner.to_string(), PARALLEL, stop_rx));
    let mut seen = HashMap::new();
    let mut ticker = tokio::time::interval(TICK);
    let mut stopped = false;
    loop {
        tokio::select! {
            _ = &mut queue => break,
            _ = interrupt.recv() => {
                eprintln!("{}", i18n::text(lang, "cli_dl_stopping"));
                stopped = true;
                let _ = stop_tx.send(true);
                let _ = (&mut queue).await;
                break;
            }
            _ = ticker.tick(), if !out.json => report(&deps.pool, ids, &mut seen, lang).await,
        }
    }
    if !out.json {
        report(&deps.pool, ids, &mut seen, lang).await;
    }
    let rows = db::get_all_downloads(&deps.pool).await.unwrap_or_default();
    let mine: Vec<&DownloadRecord> = rows.iter().filter(|r| ids.contains(&r.id)).collect();
    let all_done = mine.iter().all(|r| r.status == db::STATUS_COMPLETED);
    if out.json {
        out.emit(&Value::Array(mine.iter().map(|r| row_json(0, r, None)).collect()));
    }
    if let Err(e) = db::release_owner_failing_open(&deps.pool, owner, i18n::text(lang, "cli_dl_stopped")).await {
        out::error(&e.to_string());
    }
    if stopped && !out.json {
        let kept = mine.iter().filter(|r| r.status != db::STATUS_COMPLETED).count().to_string();
        eprintln!("{}", crate::cli::out::fill(lang, "cli_dl_stopped_kept", &[("count", &kept)]));
    }
    if all_done && !stopped { EXIT_OK } else { EXIT_FAILED }
}

fn row_json(number: usize, r: &DownloadRecord, owner: Option<&String>) -> Value {
    json!({
        "number": number,
        "title": r.series_title,
        "id": r.anilist_id,
        "episode": r.episode_num,
        "category": r.category,
        "status": r.status.to_lowercase(),
        "progress": r.progress,
        "file": r.file_path,
        "error": r.error_msg,
        "owner_pid": owner.and_then(|o| downloads::owner_pid(o)),
    })
}

/// `anix --cli d`.
pub(super) async fn run(deps: &Deps, ui: &Ui, out: Out, target: Target, episodes: Episodes, opts: &WatchOpts) -> i32 {
    let lang = i18n::current();
    if let Some(code) = require_extension(deps) {
        return code;
    }
    let title = match resolve_title(deps, ui, opts, &target).await {
        Ok(t) => t,
        Err(f) if f.code == EXIT_OK => return EXIT_OK,
        Err(f) => return failure_exit(&f),
    };
    let numbers = episodes.resolve(title.last_episode());
    if numbers.is_empty() {
        out::error(i18n::text(lang, "cli_all_unknown"));
        return EXIT_USAGE;
    }
    if let Some(latest) = title.released {
        if let Some(over) = numbers.iter().find(|n| i64::from(**n) > i64::from(latest)) {
            out::error(&crate::cli::out::fill(lang, "cli_not_aired", &[("episode", &over.to_string()), ("last", &latest.to_string())]));
            return EXIT_NOT_FOUND;
        }
    }
    let quality = crate::commands::settings::saved_settings()["download_quality"].as_str().unwrap_or("best").to_string();
    match downloads::check_storage(&quality) {
        Ok(storage) if storage.ok => {}
        Ok(storage) => {
            out::error(&crate::cli::out::fill(lang, "cli_dl_low_disk", &[("dir", &storage.dir)]));
            return EXIT_FAILED;
        }
        Err(e) => {
            out::error(&e.to_string());
            return EXIT_FAILED;
        }
    }
    let Some((lock, mut interrupt)) = start_run() else { return EXIT_FAILED };
    let owner = lock.token().to_string();
    let queued = match queue_episodes(&deps.pool, &title, &numbers, opts.dub, opts.ext.as_deref(), &quality, &owner).await {
        Ok(q) => q,
        Err(e) => {
            out::error(&e);
            return EXIT_FAILED;
        }
    };
    for skipped in &queued.skipped {
        eprintln!("{}", crate::cli::out::fill(lang, "cli_dl_skip", &[("title", &title.title), ("episode", &skipped.to_string())]));
    }
    if queued.ids.is_empty() {
        return EXIT_OK;
    }
    if !out.json {
        println!("{}", crate::cli::out::fill(lang, "cli_dl_queued", &[("count", &queued.ids.len().to_string()), ("title", &title.title)]));
    }
    run_owned(deps, out, &queued.ids, &owner, &mut interrupt).await
}

/// What `downloads retry|cancel <n>` found out about row `n`.
#[derive(Debug, PartialEq)]
pub enum Standing {
    Free,
    /// A live command-line process runs it.
    OwnedBy(u32),
    /// The app's own queue is running it.
    RunningInApp,
}

/// Whether this process may act on `record`: nobody (or a dead process) owns it, and it is not
/// running in the app (a `DOWNLOADING` row without an owner is the app's).
pub fn standing(record: &DownloadRecord, owner: Option<&str>) -> Standing {
    match owner {
        Some(o) if downloads::owner_is_alive(o) => Standing::OwnedBy(downloads::owner_pid(o).unwrap_or(0)),
        Some(_) => Standing::Free,
        None if record.status == db::STATUS_DOWNLOADING => Standing::RunningInApp,
        None => Standing::Free,
    }
}

/// `anix --cli downloads [retry|cancel <n>]`.
pub async fn manage(deps: &Deps, out: Out, command: DownloadsCmd) -> i32 {
    let lang = i18n::current();
    let rows = match numbered(&deps.pool).await {
        Ok(rows) => rows,
        Err(e) => {
            out::error(&e);
            return EXIT_FAILED;
        }
    };
    let number = match command {
        DownloadsCmd::List => return list(out, lang, &rows),
        DownloadsCmd::Retry(n) | DownloadsCmd::Cancel(n) => n,
    };
    let Some((_, record, owner)) = rows.iter().find(|(n, _, _)| *n == number) else {
        out::error(&crate::cli::out::fill(lang, "cli_dl_none_n", &[("n", &number.to_string())]));
        return EXIT_NOT_FOUND;
    };
    match standing(record, owner.as_deref()) {
        Standing::OwnedBy(pid) => {
            out::error(&crate::cli::out::fill(lang, "cli_dl_owned", &[("n", &number.to_string()), ("pid", &pid.to_string())]));
            return EXIT_FAILED;
        }
        Standing::RunningInApp => {
            out::error(&crate::cli::out::fill(lang, "cli_dl_in_app", &[("n", &number.to_string())]));
            return EXIT_FAILED;
        }
        Standing::Free => {}
    }
    // Rows of a process that is gone are the app's to take over; do it before changing one.
    if let Err(e) = downloads::release_dead_owners(&deps.pool).await {
        out::error(&e.to_string());
        return EXIT_FAILED;
    }
    match command {
        DownloadsCmd::Retry(_) => retry(deps, out, lang, number, record).await,
        _ => cancel(deps, out, lang, number, record).await,
    }
}

fn list(out: Out, lang: &str, rows: &[(usize, DownloadRecord, Option<String>)]) -> i32 {
    if out.json {
        out.emit(&Value::Array(rows.iter().map(|(n, r, o)| row_json(*n, r, o.as_ref())).collect()));
    } else if rows.is_empty() {
        println!("{}", i18n::text(lang, "cli_dl_empty"));
    } else {
        for (n, r, _) in rows {
            let episode = episode_text(r);
            println!("{}", crate::cli::out::fill(lang, "cli_dl_row", &[("n", &n.to_string()), ("title", &r.series_title), ("episode", &episode), ("status", &status_text(lang, &r.status))]));
        }
    }
    EXIT_OK
}

async fn retry(deps: &Deps, out: Out, lang: &str, number: usize, record: &DownloadRecord) -> i32 {
    if record.status != db::STATUS_FAILED {
        out::error(&crate::cli::out::fill(lang, "cli_dl_not_failed", &[("n", &number.to_string())]));
        return EXIT_FAILED;
    }
    if require_extension(deps).is_some() {
        return super::out::EXIT_NO_EXTENSION;
    }
    let Some((lock, mut interrupt)) = start_run() else { return EXIT_FAILED };
    let owner = lock.token().to_string();
    match db::take_download(&deps.pool, &record.id, &owner).await {
        Ok(true) => {}
        Ok(false) => {
            out::error(&crate::cli::out::fill(lang, "cli_dl_not_failed", &[("n", &number.to_string())]));
            return EXIT_FAILED;
        }
        Err(e) => {
            out::error(&e.to_string());
            return EXIT_FAILED;
        }
    }
    run_owned(deps, out, std::slice::from_ref(&record.id), &owner, &mut interrupt).await
}

async fn cancel(deps: &Deps, out: Out, lang: &str, number: usize, listed: &DownloadRecord) -> i32 {
    let n = number.to_string();
    // The clean-up before this may have put a dead run's row back in the queue: judge the row as it is now.
    let record = &match db::get_download_by_id(&deps.pool, &listed.id).await {
        Ok(Some(row)) => row,
        Ok(None) => {
            out::error(&crate::cli::out::fill(lang, "cli_dl_changed", &[("n", &n)]));
            return EXIT_FAILED;
        }
        Err(e) => {
            out::error(&e.to_string());
            return EXIT_FAILED;
        }
    };
    if record.status != db::STATUS_QUEUED && record.status != db::STATUS_FAILED {
        out::error(&crate::cli::out::fill(lang, "cli_dl_not_open", &[("n", &n)]));
        return EXIT_FAILED;
    }
    match db::remove_open_unowned_download(&deps.pool, &record.id).await {
        Ok(true) => {}
        Ok(false) => {
            out::error(&crate::cli::out::fill(lang, "cli_dl_changed", &[("n", &n)]));
            return EXIT_FAILED;
        }
        Err(e) => {
            out::error(&e.to_string());
            return EXIT_FAILED;
        }
    }
    downloads::forget_queued_source(&record.id);
    // What a failed try kept for Try again is not wanted any more.
    let record = record.clone();
    let _ = tokio::task::spawn_blocking(move || downloads::get_download_dir().map(|dir| downloads::remove_resume_files(&dir, &record))).await;
    if out.json {
        out.emit(&json!({ "number": number, "removed": true }));
    } else {
        println!("{}", crate::cli::out::fill(lang, "cli_dl_cancelled", &[("n", &number.to_string())]));
    }
    EXIT_OK
}
