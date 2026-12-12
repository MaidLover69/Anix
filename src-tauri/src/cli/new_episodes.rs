//! `anix --cli ne`: the new episodes of the titles the user has the bell on for. Reads the
//! bells, the watch history and the release checks; writes nothing (the notifier's own
//! tables are never touched).

use super::args::WatchOpts;
use super::episodes;
use super::out::{self, Out, EXIT_FAILED, EXIT_NOT_FOUND, EXIT_OK, EXIT_USAGE};
use super::pick;
use super::session::{ask_line, require_extension, Session, Ui};
use super::watch::{Deps, Title};
use crate::i18n;
use serde_json::{json, Value};
use sqlx::{Row, SqlitePool};
use std::collections::{HashMap, HashSet};

/// The newest aired episodes listed per title, so a bell on a long show does not print hundreds.
pub const LIST_CAP: u32 = 24;

/// One aired episode the user has not watched yet.
#[derive(Debug, Clone, PartialEq)]
pub struct NewEpisode {
    pub title: Title,
    pub episode: u32,
    /// The release check found a stream for it (either track).
    pub source_found: bool,
}

/// Per belled title (in the order given): the whole episodes after the last watched one, up to
/// `aired`, newest [`LIST_CAP`] at most. A title without an aired count has none.
pub fn build(bells: &[Title], aired: &HashMap<i64, u32>, watched: &HashMap<i64, Vec<f64>>, found: &HashSet<(i64, u32)>) -> Vec<NewEpisode> {
    let mut list = Vec::new();
    for title in bells {
        let Some(&last) = aired.get(&title.id) else { continue };
        let seen = watched
            .get(&title.id)
            .and_then(|w| w.iter().copied().filter(|n| n.is_finite() && *n >= 1.0).map(|n| n.floor() as u32).max())
            .unwrap_or(0);
        let first = (seen + 1).max((last + 1).saturating_sub(LIST_CAP));
        list.extend((first..=last).map(|episode| NewEpisode { title: title.clone(), episode, source_found: found.contains(&(title.id, episode)) }));
    }
    list
}

/// What a line typed at the picker means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Quit,
    /// Zero-based indexes into the list, each once, in the order typed.
    Picked(Vec<usize>),
    Invalid,
}

/// `1,3,5-7`, `a` or `all` for everything, `q` to quit.
pub fn parse_selection(line: &str, count: usize) -> Selection {
    let line = line.trim();
    if line.eq_ignore_ascii_case("q") {
        return Selection::Quit;
    }
    let spec = if line.eq_ignore_ascii_case("a") { "all" } else { line };
    match episodes::parse(spec) {
        Ok(episodes::Episodes::All) => Selection::Picked((0..count).collect()),
        Ok(list) => {
            let numbers = list.resolve(None);
            if numbers.iter().all(|n| (1..=count as u32).contains(n)) {
                Selection::Picked(numbers.iter().map(|n| *n as usize - 1).collect())
            } else {
                Selection::Invalid
            }
        }
        Err(_) => Selection::Invalid,
    }
}

/// The picked items grouped by title (titles in the order first picked), lowest episode first.
pub fn queues(list: &[NewEpisode], picked: &[usize]) -> Vec<(Title, Vec<u32>)> {
    let mut groups: Vec<(Title, Vec<u32>)> = Vec::new();
    for item in picked.iter().filter_map(|i| list.get(*i)) {
        match groups.iter_mut().find(|(t, _)| t.id == item.title.id) {
            Some((_, episodes)) => episodes.push(item.episode),
            None => groups.push((item.title.clone(), vec![item.episode])),
        }
    }
    for (_, episodes) in &mut groups {
        episodes.sort_unstable();
        episodes.dedup();
    }
    groups
}

/// The newest aired episode the database itself knows of (release checks, notifications).
pub async fn local_aired(pool: &SqlitePool, id: i64) -> Option<u32> {
    let row = sqlx::query(
        "SELECT MAX(episode) AS n FROM (SELECT episode FROM release_checks WHERE media_id = ?1 \
         UNION ALL SELECT episode FROM notified_episodes WHERE media_id = ?1)",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .ok()?;
    row.get::<Option<i64>, _>("n").filter(|n| *n > 0).map(|n| n as u32)
}

async fn found_sources(pool: &SqlitePool) -> Result<HashSet<(i64, u32)>, sqlx::Error> {
    let rows = sqlx::query("SELECT media_id, episode FROM release_checks WHERE outcome = 'found'").fetch_all(pool).await?;
    Ok(rows.into_iter().map(|r| (r.get::<i64, _>("media_id"), r.get::<i64, _>("episode") as u32)).collect())
}

/// The list for the bells in the database: aired counts from the catalogue (its cached copy
/// answers when the sites are down), else from what the release checks recorded.
pub async fn collect(deps: &Deps) -> Result<Vec<NewEpisode>, crate::error::AppError> {
    let bells = crate::db::list_notification_bells(&deps.pool).await?;
    let (mut titles, mut aired, mut watched) = (Vec::new(), HashMap::new(), HashMap::new());
    for bell in &bells {
        let looked = deps.lookup.title_and_finished(bell.media_id).await.ok();
        let confirmed = local_aired(&deps.pool, bell.media_id).await;
        // The total is no proof of what has aired for a running (or unknown) title: only the
        // aired count, the release checks, or a finished status count.
        let known = match looked.as_ref() {
            Some((t, _)) if t.released.is_some() => t.released.filter(|n| *n > 0).map(|n| n as u32),
            Some((t, true)) => t.last_episode(),
            _ => None,
        };
        let count = known.max(confirmed);
        let title = looked.map(|(t, _)| t).unwrap_or(Title { id: bell.media_id, title: bell.media_title.clone(), year: None, format: None, episodes: None, mal_id: None, released: None });
        if let Some(count) = count {
            aired.insert(bell.media_id, count);
        }
        watched.insert(bell.media_id, crate::db::get_watched_episodes(&deps.pool, bell.media_id as i32).await.unwrap_or_default());
        titles.push(title);
    }
    let found = found_sources(&deps.pool).await.unwrap_or_default();
    Ok(build(&titles, &aired, &watched, &found))
}

fn state_text(lang: &str, item: &NewEpisode) -> &'static str {
    i18n::text(lang, if item.source_found { "cli_new_found" } else { "cli_new_aired" })
}

fn line(lang: &str, item: &NewEpisode) -> String {
    crate::cli::out::fill(lang, "cli_new_line", &[("title", &item.title.title), ("episode", &item.episode.to_string()), ("state", state_text(lang, item))])
}

fn json_list(list: &[NewEpisode]) -> Value {
    Value::Array(
        list.iter()
            .map(|i| json!({ "id": i.title.id, "title": i.title.title, "episode": i.episode, "state": if i.source_found { "source found" } else { "aired" } }))
            .collect(),
    )
}

/// Asks which of `list` to play: fzf multi-select, else numbers. `None` when the user quits.
fn choose(ui: &Ui, lang: &str, list: &[NewEpisode]) -> Option<Vec<usize>> {
    let items: Vec<String> = list.iter().map(|i| line(lang, i)).collect();
    if ui.fzf {
        if let Some(chosen) = pick::run_fzf(i18n::text(lang, "cli_new_word"), &items, None, true) {
            return Some(chosen).filter(|c| !c.is_empty());
        }
    }
    for (n, item) in items.iter().enumerate() {
        println!("{:>3}) {}", n + 1, item);
    }
    let prompt = i18n::text(lang, "cli_prompt_new");
    loop {
        match parse_selection(&ask_line(prompt)?, list.len()) {
            Selection::Quit => return None,
            Selection::Picked(p) if !p.is_empty() => return Some(p),
            _ => {}
        }
    }
}

pub(super) async fn run(deps: &Deps, ui: &Ui, out: Out, opts: &WatchOpts) -> i32 {
    let lang = i18n::current();
    let list = match collect(deps).await {
        Ok(list) => list,
        Err(e) => {
            out::error(&e.to_string());
            return EXIT_FAILED;
        }
    };
    if list.is_empty() {
        if out.json {
            out.emit(&json_list(&list));
        } else {
            println!("{}", i18n::text(lang, "cli_new_none"));
        }
        return EXIT_NOT_FOUND;
    }
    if out.json {
        out.emit(&json_list(&list));
        return EXIT_OK;
    }
    if !ui.tty {
        out::error(i18n::text(lang, "cli_no_tty"));
        return EXIT_USAGE;
    }
    if let Some(code) = require_extension(deps) {
        return code;
    }
    let Some(picked) = choose(ui, lang, &list) else { return EXIT_OK };
    let mut groups = queues(&list, &picked);
    let (title, mut episodes) = groups.remove(0);
    let first = episodes.remove(0);
    Session { deps, ui, out, opts, title, dub: opts.dub, queue: episodes, explicit: true, then: groups }.run(first).await
}
