//! `anix --cli mark`: episodes watched or not watched without playing. Uses the app's own
//! database paths (the episode menu's "mark watched" and "unmark"); the tracker update is only
//! queued, and no other episode's progress is lowered.

use super::args::{Target, WatchOpts};
use super::episodes::Episodes;
use super::out::{self, Out, EXIT_FAILED, EXIT_NOT_FOUND, EXIT_OK, EXIT_USAGE};
use super::session::{failure_exit, resolve_title, Ui};
use super::watch::{Deps, Title};
use crate::i18n;
use serde_json::json;

/// Marks `numbers` of `title` and returns how many history rows changed. Watching also queues
/// the list update for the highest whole episode, as the app's menu does (without sending it).
pub async fn mark_episodes(deps: &Deps, title: &Title, numbers: &[u32], watched: bool) -> Result<u64, String> {
    let episodes: Vec<f64> = numbers.iter().map(|n| f64::from(*n)).collect();
    let written = crate::db::set_episodes_watched(&deps.pool, title.id as i32, &title.title, None, &episodes, watched)
        .await
        .map_err(|e| e.to_string())?;
    if watched {
        if let Some(highest) = crate::commands::library::highest_whole_episode(&episodes) {
            if let Err(e) = crate::accounts::sync::queue_watched_episode(&deps.pool, title.id as i32, highest).await {
                tracing::warn!("could not queue list progress for anime {}: {}", title.id, e);
            }
        }
    }
    Ok(written)
}

pub(super) async fn run(deps: &Deps, ui: &Ui, out: Out, target: Target, episodes: Episodes, watched: bool, opts: &WatchOpts) -> i32 {
    let lang = i18n::current();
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
    if let (true, Some(latest)) = (watched, title.released) {
        if let Some(over) = numbers.iter().find(|n| i64::from(**n) > i64::from(latest)) {
            out::error(&crate::cli::out::fill(lang, "cli_not_aired", &[("episode", &over.to_string()), ("last", &latest.to_string())]));
            return EXIT_NOT_FOUND;
        }
    }
    if let Err(e) = mark_episodes(deps, &title, &numbers, watched).await {
        out::error(&e);
        return EXIT_FAILED;
    }
    let key = if watched { "cli_marked_watched" } else { "cli_marked_unwatched" };
    if out.json {
        out.emit(&json!({ "id": title.id, "title": title.title, "episodes": numbers, "watched": watched }));
    } else {
        let list = numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
        println!("{}", crate::cli::out::fill(lang, key, &[("title", &title.title), ("episode", &list)]));
    }
    EXIT_OK
}
