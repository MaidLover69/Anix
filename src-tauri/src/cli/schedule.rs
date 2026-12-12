//! `anix --cli schedule`: what airs for the titles with the bell on and the Watching list. The
//! window is fetched the way the app's Schedule screen does (cached copy, catalogue with its
//! fallbacks, saved offline copy), and nothing is written except the same caches the app writes.

use super::args::Range;
use super::out::{self, Out, EXIT_FAILED, EXIT_OK};
use super::watch;
use crate::error::AppError;
use crate::i18n;
use crate::models::AiringEntry;
use crate::state::AppState;
use serde_json::json;
use std::collections::HashSet;
use std::sync::Arc;

/// How far `--week` looks.
const WEEK_SECONDS: i64 = 7 * 24 * 3600;
const DAY_SECONDS: i64 = 24 * 3600;

/// The end of the window for `range` starting at `now`: the end of the local day, or a week on.
pub fn window_end(range: Range, now: i64) -> i64 {
    match range {
        Range::Week => now + WEEK_SECONDS,
        Range::Today => match crate::system::tray::local_tm(now) {
            Some(tm) => now + DAY_SECONDS - i64::from(tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec),
            None => now + DAY_SECONDS,
        },
    }
}

/// The entries of `ids` that air inside `from..to`, earliest first.
pub fn wanted(entries: Vec<AiringEntry>, ids: &HashSet<i64>, from: i64, to: i64) -> Vec<AiringEntry> {
    let mut kept: Vec<AiringEntry> = entries.into_iter().filter(|e| ids.contains(&e.media_id) && e.airing_at >= from && e.airing_at < to).collect();
    kept.sort_by_key(|e| (e.airing_at, e.media_id));
    kept
}

/// An entry with a negative id comes from a catalogue that has only estimated times.
pub fn is_estimated(entry: &AiringEntry) -> bool {
    entry.id < 0
}

/// One line: when, title, episode, and a mark for an estimated time.
pub fn schedule_line(lang: &str, entry: &AiringEntry, now: i64) -> String {
    let episode = crate::cli::out::fill(lang, "tray_episode", &[("episode", &entry.episode.to_string())]);
    let mark = if is_estimated(entry) { i18n::text(lang, "cli_schedule_estimated") } else { "" };
    format!("{}  {} · {}{}", crate::system::tray::when_label(entry.airing_at, now), crate::cli::out::clean(&entry.media_title), episode, mark)
}

/// The airing window, from the cached copy, a catalogue or the saved offline copy.
pub async fn fetch_window(state: &AppState, from: i64, to: i64, hide_adult: bool) -> Result<Vec<AiringEntry>, AppError> {
    use crate::commands::schedule::{keep_schedule, saved_for_setting};
    use crate::offline;
    if let Ok(Some(cached)) = crate::db::get_cached_schedule(&state.pool, from, to, hide_adult).await {
        return Ok(cached);
    }
    match state.catalogue.schedule(from, to, hide_adult).await {
        Ok(served) => {
            keep_schedule(&state.pool, from, to, &served, hide_adult).await;
            Ok(served.value)
        }
        Err(e) if offline::is_offline_error(&e) => {
            let saved = offline::load_all(&state.pool, offline::Kind::Schedule).await.unwrap_or_default();
            match offline::saved_schedule(saved_for_setting(saved, hide_adult), from, to) {
                (entries, Some(_)) => Ok(entries),
                _ => Err(e),
            }
        }
        Err(e) => Err(e),
    }
}

/// The ids of the titles with the bell on and on the Watching list.
pub async fn followed_ids(pool: &sqlx::SqlitePool) -> Result<HashSet<i64>, AppError> {
    let mut ids: HashSet<i64> = crate::db::list_notification_preferences(pool).await?.into_iter().map(|p| p.media_id).collect();
    ids.extend(watch::watching_rows(pool).await?.iter().filter_map(|r| r["id"].as_i64()));
    Ok(ids)
}

pub async fn run(range: Range, out: Out) -> i32 {
    let lang = i18n::current();
    let state = match crate::headless::state().await {
        Ok(state) => Arc::new(state),
        Err(e) => {
            out::error(&e.to_string());
            return EXIT_FAILED;
        }
    };
    let now = crate::db::current_unix_timestamp();
    let to = window_end(range, now);
    let hide_adult = crate::clients::app_settings::current().hide_adult_content;
    let result = async {
        let ids = followed_ids(&state.pool).await?;
        Ok::<_, AppError>(wanted(fetch_window(&state, now, to, hide_adult).await?, &ids, now, to))
    }
    .await;
    match result {
        Ok(entries) if out.json => {
            let rows: Vec<_> = entries
                .iter()
                .map(|e| json!({ "airing_at": e.airing_at, "media_id": e.media_id, "title": e.media_title, "episode": e.episode, "estimated": is_estimated(e) }))
                .collect();
            out.emit(&json!(rows));
            EXIT_OK
        }
        Ok(entries) if entries.is_empty() => {
            println!("{}", i18n::text(lang, "cli_schedule_empty"));
            EXIT_OK
        }
        Ok(entries) => {
            entries.iter().for_each(|e| println!("{}", schedule_line(lang, e, now)));
            EXIT_OK
        }
        Err(e) if crate::catalogue::is_all_down(&e) => {
            out::error(i18n::text(lang, "cli_offline"));
            EXIT_FAILED
        }
        Err(e) => {
            out::error(&e.to_string());
            EXIT_FAILED
        }
    }
}
