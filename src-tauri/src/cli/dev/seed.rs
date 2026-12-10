//! `dev seed`: sample data in a scratch profile, written through the app's own database
//! functions so it looks like what the app writes. No network. Running it twice adds nothing.

use super::fail;
use crate::cli::args::SeedKind;
use crate::cli::out::{Out, EXIT_OK};
use crate::models::{DownloadRecord, HistoryEntry};
use crate::profile;
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};

const HOUR_MS: i64 = 3_600_000;
/// The clip the fallback copies: the hardware-decoding self-test's, about 1.6 KB.
const FALLBACK_CLIP: &[u8] = include_bytes!("../../../resources/hwdec-selftest.mp4");
/// `(AniList id, title, episodes seeded)`.
const SHOWS: [(i32, &str, i32); 3] = [(154587, "Sousou no Frieren", 3), (21, "ONE PIECE", 2), (16498, "Shingeki no Kyojin", 1)];

/// The active profile, when it is a scratch one: the only place `dev seed` and `dev app` act.
pub(super) fn scratch_profile() -> Result<PathBuf, String> {
    let dir = profile::active().ok_or("this needs a scratch profile: pass --profile <dir> (made with `anix --cli dev profile new <dir>`)")?;
    if !profile::is_scratch(&dir) {
        return Err(format!("{} is not a scratch profile (no {} inside); nothing was written", dir.display(), profile::MARKER));
    }
    Ok(dir)
}

pub async fn run(kind: SeedKind, out: Out) -> i32 {
    let dir = match scratch_profile() {
        Ok(dir) => dir,
        Err(e) => return fail(&e),
    };
    let kinds: Vec<SeedKind> = match kind {
        SeedKind::All => vec![
            SeedKind::History,
            SeedKind::Watchlist,
            SeedKind::Notices,
            SeedKind::Bookmarks,
            SeedKind::Downloads,
            SeedKind::Library,
            SeedKind::Rollback,
        ],
        one => vec![one],
    };
    let mut done = Vec::new();
    for kind in kinds {
        match seed_one(kind, &dir).await {
            Ok(note) => done.push(note),
            Err(e) => return fail(&format!("{:?}: {}", kind, e)),
        }
    }
    out.emit(&json!({ "profile": dir, "seeded": done }));
    EXIT_OK
}

async fn seed_one(kind: SeedKind, dir: &Path) -> Result<Value, String> {
    let app_dir = crate::db::get_app_dir().map_err(|e| e.to_string())?;
    if !app_dir.starts_with(dir) {
        return Err(format!("the data folder {} is outside the profile", app_dir.display()));
    }
    match kind {
        SeedKind::Crash1 => marker(&app_dir, "1 1", "the next start is a safe-mode start"),
        SeedKind::Crash2 => marker(&app_dir, "1 2", "the next start is a safe-mode start with compositing off"),
        SeedKind::Rollback => rollback(dir, &app_dir),
        SeedKind::Library => library(dir),
        SeedKind::All => unreachable!("expanded by run"),
        needs_database => {
            let pool = crate::db::init_db().await.map_err(|e| e.to_string())?;
            let result = with_database(needs_database, &pool, dir, &app_dir).await;
            pool.close().await;
            result
        }
    }
}

async fn with_database(kind: SeedKind, pool: &SqlitePool, dir: &Path, app_dir: &Path) -> Result<Value, String> {
    let e = |e: crate::error::AppError| e.to_string();
    match kind {
        SeedKind::History => {
            let now = crate::db::current_unix_millis();
            for (n, (id, title, episodes)) in SHOWS.iter().enumerate() {
                for episode in 1..=*episodes {
                    // The last episode of each show is half watched; the rest are finished.
                    let (position, duration) = if episode == *episodes { (600_000, 1_440_000) } else { (1_420_000, 1_440_000) };
                    let when = now - (n as i64 * 24 + (*episodes - episode) as i64) * HOUR_MS;
                    let entry = HistoryEntry::new(*id, title.to_string(), None, f64::from(episode), None, "seed".into(), "sub".into(), position, duration, when, false);
                    crate::db::update_watch_progress(pool, &entry).await.map_err(e)?;
                }
            }
            Ok(json!({ "history": SHOWS.iter().map(|s| s.2).sum::<i32>() }))
        }
        SeedKind::Watchlist => {
            for ((id, title, _), status) in SHOWS.iter().zip(["CURRENT", "PLANNING", "COMPLETED"]) {
                crate::db::add_to_watchlist(pool, *id, title, None, Some("TV"), Some(80)).await.map_err(e)?;
                crate::db::set_watchlist_status(pool, *id, title, None, Some("TV"), Some(80), status, true).await.map_err(e)?;
            }
            Ok(json!({ "watchlist": SHOWS.len() }))
        }
        SeedKind::Notices => {
            let samples = [
                (crate::notices::AIRING, "Sousou no Frieren", "Episode 4 is out", Some("anix://anime/154587")),
                (crate::notices::DOWNLOAD, "Download finished", "Sousou no Frieren - 1", None),
                (crate::notices::SYSTEM, "Anix", "Seeded notice", None),
            ];
            let have = crate::notices::list(pool, None).await.map_err(e)?;
            for (kind, title, body, link) in samples {
                if !have.iter().any(|n| n.title == title && n.body == body) {
                    crate::notices::push(pool, kind, title, body, link).await.map_err(e)?;
                }
            }
            Ok(json!({ "notices": samples.len() }))
        }
        SeedKind::Bookmarks => {
            let have = crate::bookmarks::list(pool, 154587, 1.0).await.map_err(e)?;
            for (seconds, label) in [(65.0, "Seed: the opening"), (610.5, "Seed: good scene")] {
                if !have.iter().any(|b| b.label == label) {
                    crate::bookmarks::add(pool, 154587, 1.0, seconds, label).await.map_err(e)?;
                }
            }
            Ok(json!({ "bookmarks": 2 }))
        }
        SeedKind::Downloads => downloads(pool, app_dir, dir).await,
        _ => unreachable!("handled before the database is opened"),
    }
}

/// A tiny playable clip: made with ffmpeg when it is installed, else the bundled one.
fn write_clip(path: &Path) -> Result<u64, String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {}", parent.display(), e))?;
    }
    if !path.is_file() {
        let made = crate::commands::player::sanitized_command("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=160x90:rate=10:duration=2", "-pix_fmt", "yuv420p"])
            .arg(path)
            .stdin(std::process::Stdio::null())
            .output()
            .is_ok_and(|o| o.status.success())
            && path.metadata().is_ok_and(|m| m.len() > 0);
        if !made {
            std::fs::write(path, FALLBACK_CLIP).map_err(|e| format!("{}: {}", path.display(), e))?;
        }
    }
    path.metadata().map(|m| m.len()).map_err(|e| e.to_string())
}

async fn downloads(pool: &SqlitePool, app_dir: &Path, dir: &Path) -> Result<Value, String> {
    let folder = app_dir.join("downloads").join("seed");
    // Finished downloads and one failed one: a queued row would start a real download.
    let rows = [("seed-dl-1", 1.0, "COMPLETED"), ("seed-dl-2", 2.0, "COMPLETED"), ("seed-dl-3", 3.0, "FAILED")];
    for (id, episode, status) in rows {
        if crate::db::get_download_by_id(pool, id).await.map_err(|e| e.to_string())?.is_some() {
            continue;
        }
        let (path, size) = if status == "COMPLETED" {
            let path = folder.join(format!("Sousou no Frieren - {:02}.mp4", episode as i32));
            let size = write_clip(&path)?;
            (Some(path.to_string_lossy().into_owned()), Some(size as i64))
        } else {
            (None, None)
        };
        let progress = if status == "COMPLETED" { 1.0 } else { 0.4 };
        let error = (status == "FAILED").then(|| "Seeded failure".to_string());
        let record = DownloadRecord::new(
            id.to_string(), 154587, episode, "Sousou no Frieren".into(), "seed".into(), "sub".into(), "720p".into(),
            None, None, status.into(), progress, path, size, Some(2.0), error, 0, 0,
        );
        crate::db::create_download(pool, &record).await.map_err(|e| e.to_string())?;
    }
    debug_assert!(folder.starts_with(dir));
    Ok(json!({ "downloads": rows.len(), "folder": folder }))
}

/// Files named the way releases are, for the local-files library. The library folder is chosen
/// in the app, so its path is printed.
fn library(dir: &Path) -> Result<Value, String> {
    let root = dir.join("library");
    for show in ["Sousou no Frieren", "Cowboy Bebop"] {
        for episode in 1..=3 {
            write_clip(&root.join(show).join(format!("[Seed] {} - {:02} [720p].mp4", show, episode)))?;
        }
    }
    Ok(json!({ "library": root, "files": 6 }))
}

fn marker(app_dir: &Path, text: &str, effect: &str) -> Result<Value, String> {
    let file = app_dir.join(crate::system::session_marker::FILE_NAME);
    std::fs::write(&file, text).map_err(|e| format!("{}: {}", file.display(), e))?;
    Ok(json!({ "marker": file, "content": text, "effect": effect }))
}

/// An update record and a fake backup inside the profile. Run the app with `APPIMAGE` set to
/// the printed file for Settings to offer "go back".
fn rollback(dir: &Path, app_dir: &Path) -> Result<Value, String> {
    let appimage = dir.join("fake-appimage").join("Anix.AppImage");
    let backup = crate::clients::update::backup_path(&appimage);
    for file in [&appimage, &backup] {
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if !file.is_file() {
            std::fs::write(file, b"not a real AppImage\n").map_err(|e| format!("{}: {}", file.display(), e))?;
        }
    }
    crate::clients::update::record_update(app_dir, "1.4.3", env!("CARGO_PKG_VERSION"), &backup);
    Ok(json!({ "appimage": appimage, "backup": backup, "record": app_dir.join(crate::clients::update::ROLLBACK_FILE), "hint": "start the app with APPIMAGE set to the appimage path" }))
}
