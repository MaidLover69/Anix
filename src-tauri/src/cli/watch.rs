//! Watching from the terminal: find a title, find a stream through the same provider manager
//! the app uses, and hand it to mpv or VLC (or print the command). Everything the commands
//! need that does not touch a terminal lives here as plain functions, so tests can drive it.

use super::args::{Mark, PlayerChoice};
use super::out::{EXIT_FAILED, EXIT_NEEDS_VERIFY, EXIT_NOT_FOUND, EXIT_NO_EXTENSION, EXIT_NO_PLAYER};
use crate::catalogue::{Catalogue, SearchQuery};
use crate::commands::player::{stream_player_args, subtitle_player_args, sanitized_command, start_arg, validate_media_url};
use crate::error::AppError;
use crate::i18n;
use crate::models::HistoryEntry;
use crate::providers::manager::{classify_reason, FailureKind, ProviderManager, NO_PLUGIN_MESSAGE};
use async_trait::async_trait;
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::sync::Arc;

/// Saved positions in the first seconds, or in the last 5 %, are not resumed (as in the app's player).
const RESUME_MIN_SECONDS: f64 = 5.0;
const RESUME_END_PERCENT: i64 = 95;
/// Search results the menu offers.
pub const SEARCH_RESULTS: i32 = 10;
/// Subtitle files handed to a printed command, like the app's limit for external players.
const PRINTED_SUBTITLES: usize = 8;

/// One anime, as the menus and the lookups need it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Title {
    /// AniList id; a negative stand-in id for a title only another catalogue knows.
    pub id: i64,
    pub title: String,
    pub year: Option<i32>,
    pub format: Option<String>,
    pub episodes: Option<i32>,
    pub mal_id: Option<i64>,
    /// How many episodes have aired, when that is known.
    pub released: Option<i32>,
}

impl Title {
    /// The newest episode that can be played: the aired count, else the total.
    pub fn last_episode(&self) -> Option<u32> {
        self.released.or(self.episodes).filter(|n| *n > 0).map(|n| n as u32)
    }
}

/// The catalogue as the CLI uses it (the live one, or a fake in tests).
#[async_trait]
pub trait Lookup: Send + Sync {
    async fn search(&self, query: &str) -> Result<Vec<Title>, AppError>;
    async fn title(&self, id: i64) -> Result<Title, AppError>;
    /// The title and whether the catalogue says it has finished airing (so its episode total
    /// counts as aired), from one lookup. Unknown means not finished.
    async fn title_and_finished(&self, id: i64) -> Result<(Title, bool), AppError> {
        Ok((self.title(id).await?, false))
    }
}

/// The app's catalogue with its fallbacks.
pub struct LiveLookup(pub Arc<Catalogue>);

#[async_trait]
impl Lookup for LiveLookup {
    async fn search(&self, query: &str) -> Result<Vec<Title>, AppError> {
        let request = SearchQuery {
            query: Some(query.to_string()),
            page: 1,
            per_page: SEARCH_RESULTS,
            hide_adult: crate::clients::app_settings::current().hide_adult_content,
            ..Default::default()
        };
        let served = self.0.search(&request).await?;
        Ok(served
            .value
            .into_iter()
            .map(|m| Title {
                id: m.id as i64,
                title: m.display_title(),
                year: m.season_year,
                format: m.format.clone(),
                episodes: m.episodes,
                mal_id: m.id_mal.map(i64::from),
                released: crate::commands::providers::released_episode_cap(
                    m.status.as_deref(),
                    m.next_airing_episode.as_ref().map(|n| n.episode),
                )
                .map(|n| n as i32),
            })
            .collect())
    }

    async fn title(&self, id: i64) -> Result<Title, AppError> {
        Ok(self.title_and_finished(id).await?.0)
    }

    async fn title_and_finished(&self, id: i64) -> Result<(Title, bool), AppError> {
        let details = self.0.details(id).await?.value;
        let hint = crate::clients::anilist::parse_media_hint(&details);
        let title = details["title"]["english"]
            .as_str()
            .filter(|t| !t.is_empty())
            .map(String::from)
            .or_else(|| hint.titles.first().cloned())
            .ok_or_else(|| AppError::Parse("the catalogue gave no title".to_string()))?;
        let next = details["nextAiringEpisode"]["episode"].as_i64().map(|n| n as i32);
        let finished = details["status"].as_str().is_some_and(|s| s.eq_ignore_ascii_case("FINISHED"));
        let title = Title {
            id,
            title,
            year: hint.year,
            format: hint.format,
            episodes: hint.episodes,
            mal_id: hint.id_mal,
            released: crate::commands::providers::released_episode_cap(details["status"].as_str(), next).map(|n| n as i32),
        };
        Ok((title, finished))
    }
}

/// What the commands work with.
pub struct Deps {
    pub pool: SqlitePool,
    /// Saves progress (and queues tracker updates) exactly like the app.
    pub state: Arc<crate::state::AppState>,
    pub lookup: Arc<dyn Lookup>,
    /// Providers to use instead of the app's own (tests).
    pub providers: Option<ProviderManager>,
}

impl Deps {
    pub fn manager(&self) -> &ProviderManager {
        self.providers.as_ref().unwrap_or(&self.state.provider_manager)
    }
}

/// Why a command stopped: the exit code and what to tell the user.
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub code: i32,
    pub message: String,
}

fn fail(code: i32, message: impl Into<String>) -> Failure {
    Failure { code, message: message.into() }
}

/// One episode to play.
#[derive(Debug, Clone)]
pub struct Plan {
    pub title: Title,
    pub episode: f64,
    pub dub: bool,
    /// Only this extension is asked.
    pub ext: Option<String>,
    pub player: PlayerChoice,
    /// The program whose command line is started or printed: `mpv` or `vlc`.
    pub program: &'static str,
    /// Where players are looked for; `None` is the `PATH` of this process.
    pub search_path: Option<OsString>,
}

/// What a play produced.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Played {
    pub provider: String,
    pub language: Option<String>,
    pub url: String,
    pub program: String,
    pub args: Vec<String>,
    /// False when the command was only printed.
    pub started: bool,
    /// mpv was followed over its socket: position and watched mark are already saved.
    pub followed: bool,
    pub start_seconds: Option<f64>,
}

/// `name` as an executable file in one of the folders of `path`.
pub fn find_in_path(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    std::env::split_paths(path?)
        .map(|dir| dir.join(name))
        .find(|file| std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}

/// `--player`, else the saved external player, else mpv; always printing inside a Flatpak, which
/// cannot start a player on the host.
pub fn choose_player(requested: Option<PlayerChoice>, setting: Option<&str>, flatpak: bool) -> PlayerChoice {
    if flatpak {
        return PlayerChoice::Print;
    }
    requested.unwrap_or(if setting == Some("vlc") { PlayerChoice::Vlc } else { PlayerChoice::Mpv })
}

/// The program a choice stands for; printing follows the saved player (mpv unless VLC is set).
pub fn choose_program(requested: Option<PlayerChoice>, setting: Option<&str>) -> &'static str {
    match requested {
        Some(PlayerChoice::Vlc) => "vlc",
        Some(_) => "mpv",
        None if setting == Some("vlc") => "vlc",
        None => "mpv",
    }
}

/// Where to resume, in seconds: not in the first seconds and not in the last 5 %.
pub fn resume_seconds(progress: Option<(i64, i64)>) -> Option<f64> {
    let (position_ms, duration_ms) = progress?;
    let seconds = position_ms as f64 / 1000.0;
    if seconds < RESUME_MIN_SECONDS {
        return None;
    }
    if duration_ms > 0 && position_ms * 100 >= duration_ms * RESUME_END_PERCENT {
        return None;
    }
    Some(seconds)
}

/// Whether to mark an episode watched without asking: the flag decides; with neither flag the
/// user is asked on a terminal (`None`) and nothing is marked without one.
pub fn mark_decision(mark: Mark, terminal: bool) -> Option<bool> {
    match (mark, terminal) {
        (Mark::Yes, _) => Some(true),
        (Mark::No, _) => Some(false),
        (Mark::Ask, true) => None,
        (Mark::Ask, false) => Some(false),
    }
}

/// The first episode up to `last` that is not marked watched.
pub fn next_unwatched(last: u32, watched: &[f64]) -> Option<u32> {
    (1..=last).find(|n| !watched.iter().any(|w| (w - f64::from(*n)).abs() < 0.01))
}

/// `program args` as a shell would read it: single quotes around anything that is not plainly safe.
pub fn shell_line(program: &str, args: &[String]) -> String {
    fn quote(word: &str) -> String {
        let plain = !word.is_empty()
            && word.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:,@%+".contains(c));
        if plain {
            word.to_string()
        } else {
            format!("'{}'", word.replace('\'', "'\\''"))
        }
    }
    super::out::clean(&std::iter::once(program).chain(args.iter().map(String::as_str)).map(quote).collect::<Vec<_>>().join(" "))
}

/// Searches the catalogue; no result is a failure with exit code 3.
pub async fn search_titles(deps: &Deps, query: &str) -> Result<Vec<Title>, Failure> {
    let lang = i18n::current();
    match deps.lookup.search(query).await {
        Ok(found) if !found.is_empty() => Ok(found),
        Ok(_) => Err(fail(EXIT_NOT_FOUND, crate::cli::out::fill(lang, "cli_no_results", &[("query", query)]))),
        Err(e) if crate::catalogue::is_all_down(&e) => Err(fail(EXIT_FAILED, i18n::text(lang, "cli_offline"))),
        Err(e) => Err(fail(EXIT_FAILED, e.to_string())),
    }
}

/// Exit code and message for a lookup that found no stream. A site that needs the user's check
/// is exit 4 (said in the user's language), a missing extension 5, sites that could not be
/// reached or that refused the request 1, and everything else ("not listed", removed, …) 3.
/// Exits 1 and 3 carry the manager's own words.
fn failure_from(error: AppError) -> Failure {
    let lang = i18n::current();
    let AppError::SourcesUnavailable(message) = &error else {
        return fail(EXIT_FAILED, error.to_string());
    };
    if message == NO_PLUGIN_MESSAGE {
        return fail(EXIT_NO_EXTENSION, i18n::text(lang, "cli_no_extension"));
    }
    match classify_reason(message) {
        FailureKind::Verification => {
            let sites = verification_sites(message);
            fail(EXIT_NEEDS_VERIFY, crate::cli::out::fill(lang, "cli_needs_check", &[("site", &sites)]))
        }
        FailureKind::TooSlow | FailureKind::Unreachable | FailureKind::Refused => fail(EXIT_FAILED, message.clone()),
        _ => fail(EXIT_NOT_FOUND, message.clone()),
    }
}

/// The extensions named as needing verification in the manager's `names: reason; …` details.
fn verification_sites(message: &str) -> String {
    let details = message.split_once("No source found. ").map(|(_, d)| d).unwrap_or(message);
    let names: Vec<&str> = details
        .split("; ")
        .filter_map(|group| group.split_once(": "))
        .filter(|(_, reason)| classify_reason(reason) == FailureKind::Verification)
        .map(|(names, _)| names)
        .collect();
    if names.is_empty() { "A site".to_string() } else { names.join(", ") }
}

/// A saved episode number as this season's number. Only a number past `last_episode` can be a
/// site's own number saved before continuous lists were renumbered, so only then are the
/// extensions' listings asked; anything else is returned as it is.
pub async fn season_number(manager: &ProviderManager, title: &Title, saved: f64, dub: bool) -> f64 {
    if title.last_episode().is_none_or(|last| saved <= f64::from(last)) {
        return saved;
    }
    let lists = manager.get_all_episodes(title.id, title.mal_id, Some(title.title.clone())).await.unwrap_or_default();
    lists
        .iter()
        .map(|data| crate::providers::matching::season_number_for(saved, if dub { &data.dub } else { &data.sub }, title.episodes.or(title.released)))
        .find(|n| (n - saved).abs() > 0.01)
        .unwrap_or(saved)
}

/// The site's own number of a season episode, when its listing was renumbered (what older
/// versions saved history under). Only asked for when nothing is saved under the season number.
pub async fn site_number(manager: &ProviderManager, title: &Title, season: f64, dub: bool) -> Option<f64> {
    let lists = manager.get_all_episodes(title.id, title.mal_id, Some(title.title.clone())).await.ok()?;
    lists.iter().find_map(|data| {
        let list = if dub { &data.dub } else { &data.sub };
        list.iter().find(|ep| (ep.number - season).abs() < 0.01).and_then(|ep| ep.raw_number)
    })
}

/// Finds the stream for one episode and, unless `launch` is false, runs the player until it exits.
pub async fn play_episode(deps: &Deps, plan: &Plan, launch: bool) -> Result<Played, Failure> {
    let lang = i18n::current();
    if deps.manager().provider_names().is_empty() {
        return Err(fail(EXIT_NO_EXTENSION, i18n::text(lang, "cli_no_extension")));
    }
    if plan.player != PlayerChoice::Print {
        let path = plan.search_path.clone().or_else(|| std::env::var_os("PATH"));
        if find_in_path(plan.program, path.as_deref()).is_none() {
            return Err(fail(EXIT_NO_PLAYER, crate::cli::out::fill(lang, "cli_no_player", &[("player", plan.program)])));
        }
    }
    let remapped;
    let original = plan.episode;
    let plan = match season_number(deps.manager(), &plan.title, plan.episode, plan.dub).await {
        n if (n - plan.episode).abs() > 0.01 => {
            remapped = Plan { episode: n, ..plan.clone() };
            &remapped
        }
        _ => plan,
    };
    if let Some(latest) = plan.title.released.filter(|r| plan.episode > f64::from(*r)) {
        let (episode, last) = (crate::providers::common::fmt_ep(plan.episode), latest.to_string());
        return Err(fail(EXIT_NOT_FOUND, crate::cli::out::fill(lang, "cli_not_aired", &[("episode", &episode), ("last", &last)])));
    }

    let category = if plan.dub { "dub" } else { "sub" };
    let kind = i18n::text(lang, if plan.dub { "cli_kind_dub" } else { "cli_kind_sub" });
    let episode_text = crate::providers::common::fmt_ep(plan.episode);
    eprintln!("{}", crate::cli::out::fill(lang, "cli_looking", &[("episode", &episode_text), ("kind", kind)]));

    let mut progress = crate::db::get_episode_progress(&deps.pool, plan.title.id as i32, plan.episode).await.ok().flatten();
    if progress.is_none() {
        // Saved under the site's number before the list was renumbered.
        let site = if (original - plan.episode).abs() > 0.01 { Some(original) } else { site_number(deps.manager(), &plan.title, plan.episode, plan.dub).await };
        if let Some(site) = site {
            progress = crate::db::get_episode_progress(&deps.pool, plan.title.id as i32, site).await.ok().flatten();
        }
    }
    let start = resume_seconds(progress);
    let sources = deps
        .manager()
        .get_sources_for_episode(plan.title.id, plan.title.mal_id, plan.episode, category, Some(plan.title.title.clone()), plan.ext.as_deref())
        .await
        .map_err(failure_from)?;
    let stream = sources
        .streams
        .first()
        .ok_or_else(|| fail(EXIT_NOT_FOUND, AppError::NoSourcesFound.to_string()))?;
    let title_line = format!("{} - {}", plan.title.title, episode_text);
    let mut args = stream_player_args(plan.program, &stream.url, Some(&title_line), stream.referer.as_deref())
        .map_err(|e| fail(EXIT_FAILED, e))?;

    // Options go in front of the `--` (mpv) or the address (VLC).
    let mut options: Vec<OsString> = Vec::new();
    if let Some(seconds) = start {
        options.push(if plan.program == "vlc" { format!("--start-time={}", seconds as i64) } else { start_arg(Some(seconds)).unwrap_or_default() }.into());
    }
    let subtitles = subtitle_files(plan, &sources.subtitles, stream.referer.as_deref(), launch).await;
    options.extend(subtitle_player_args(plan.program, &subtitles, !plan.dub));
    let options: Vec<String> = options.into_iter().map(|o| o.to_string_lossy().into_owned()).collect();
    let at = args.iter().position(|a| a == "--").unwrap_or(args.len().saturating_sub(1));
    args.splice(at..at, options);

    let started = launch && plan.player != PlayerChoice::Print;
    let followed = started && plan.program == "mpv";
    if followed {
        let target = crate::mpv_ipc::EpisodeTarget {
            anilist_id: plan.title.id as i32,
            title: plan.title.title.clone(),
            cover: None,
            episode_number: plan.episode,
            episode_title: None,
            provider: sources.provider.clone().unwrap_or_default(),
            category: category.to_string(),
        };
        run_mpv_followed(&deps.state, &args, target).await.map_err(|e| fail(EXIT_FAILED, format!("mpv: {}", e)))?;
    } else if started {
        run_player(plan.program, &args).await.map_err(|e| fail(EXIT_FAILED, format!("{}: {}", plan.program, e)))?;
    }
    Ok(Played {
        provider: sources.provider.clone().unwrap_or_default(),
        language: sources.language.clone(),
        url: stream.url.clone(),
        program: plan.program.to_string(),
        args,
        started,
        followed,
        start_seconds: start,
    })
}

/// The stream's subtitles for the player: fetched to files when a player is started (they may
/// need the stream's referer), as plain addresses in a printed command.
async fn subtitle_files(plan: &Plan, subtitles: &[crate::models::SubtitleItem], referer: Option<&str>, launch: bool) -> Vec<PathBuf> {
    if launch && plan.player != PlayerChoice::Print {
        let list: Vec<crate::commands::player::ExternalSubtitle> = subtitles
            .iter()
            .map(|s| crate::commands::player::ExternalSubtitle { url: s.url.clone(), language: Some(s.language.clone()) })
            .collect();
        let referer = referer.and_then(|r| validate_media_url(r).ok());
        return crate::commands::player::fetch_subtitle_files(&list, referer.as_deref()).await;
    }
    subtitles
        .iter()
        .filter_map(|s| validate_media_url(&s.url).ok())
        .take(PRINTED_SUBTITLES)
        .map(PathBuf::from)
        .collect()
}

/// Starts `program` and waits for it. Like the app: from home, with the AppImage's library paths
/// removed, and with stdin closed so the player never reads the terminal's keys.
async fn run_player(program: &str, args: &[String]) -> std::io::Result<()> {
    let mut command = sanitized_command(program);
    command.args(args).stdin(std::process::Stdio::null());
    let mut child = command.spawn()?;
    tokio::task::spawn_blocking(move || child.wait())
        .await
        .map_err(std::io::Error::other)??;
    Ok(())
}

/// mpv with its control socket, followed until it exits: the position is saved as it plays and
/// the watched mark (with the queued tracker update) comes from the same code as the app's.
async fn run_mpv_followed(state: &Arc<crate::state::AppState>, args: &[String], target: crate::mpv_ipc::EpisodeTarget) -> std::io::Result<()> {
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default();
    let socket = crate::mpv_ipc::socket_path(nonce);
    let mut command = sanitized_command("mpv");
    let mut arg = OsString::from("--input-ipc-server=");
    arg.push(socket.as_os_str());
    command.arg(arg).args(args);
    let child = tokio::process::Command::from(command).stdin(std::process::Stdio::null()).spawn()?;
    crate::mpv_ipc::follow(crate::mpv_ipc::HeadlessSink::new(state.clone()), child, socket, target).await;
    Ok(())
}

/// Length used for an episode that never reported one (a typical 24 minutes).
const DEFAULT_EPISODE_MS: i64 = 24 * 60 * 1000;

/// Marks one episode watched, through the app's own progress code: the history row is written
/// and a tracker update is queued in the database (the app sends it on its next start).
pub async fn mark_watched(deps: &Deps, title: &Title, episode: f64, category: &str, provider: &str) -> Result<(), String> {
    let known = crate::db::get_episode_progress(&deps.pool, title.id as i32, episode).await.ok().flatten();
    let length = known.map(|(_, d)| d).filter(|d| *d > 1000).unwrap_or(DEFAULT_EPISODE_MS);
    let target = crate::mpv_ipc::EpisodeTarget {
        anilist_id: title.id as i32,
        title: title.title.clone(),
        cover: None,
        episode_number: episode,
        episode_title: None,
        provider: provider.to_string(),
        category: category.to_string(),
    };
    crate::commands::library::save_progress(&deps.state, &target, length, length).await.map(drop)
}

fn clock(milliseconds: i64) -> String {
    let seconds = milliseconds.max(0) / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn history_json(entry: &HistoryEntry) -> Value {
    json!({
        "id": entry.anilist_id,
        "title": entry.title,
        "episode": entry.episode_number,
        "category": entry.category,
        "provider": entry.provider,
        "position_ms": entry.position_ms,
        "duration_ms": entry.duration_ms,
        "updated_at": entry.updated_at,
    })
}

/// The last `limit` titles watched, newest first.
pub async fn history_rows(pool: &SqlitePool, limit: usize) -> Result<Vec<Value>, AppError> {
    let entries = crate::db::get_watch_history(pool).await?;
    Ok(entries.iter().take(limit).map(history_json).collect())
}

/// The titles whose list status is Watching.
pub async fn watching_rows(pool: &SqlitePool) -> Result<Vec<Value>, AppError> {
    let list = crate::db::get_watchlist(pool).await?;
    Ok(list
        .into_iter()
        .filter(|e| e.status == "CURRENT")
        .map(|e| json!({ "id": e.anilist_id, "title": e.title, "format": e.format, "episodes": e.episodes }))
        .collect())
}

/// The history's newest title, at the episode it was last played. That episode can be a
/// finished one (watched to the threshold); [`continue_episode`] steps past it.
pub async fn continue_target(pool: &SqlitePool) -> Result<Option<HistoryEntry>, AppError> {
    Ok(crate::db::get_continue_watching(pool).await?.into_iter().next())
}

/// The episode `continue` plays: the entry's own when unfinished, else the next one. `None` when
/// the entry is finished and the next episode is known not to exist (past `last`).
pub fn continue_episode(entry: &HistoryEntry, last: Option<u32>) -> Option<u32> {
    let current = entry.episode_number as u32;
    if !crate::db::is_episode_watched(entry.position_ms, entry.duration_ms) {
        return Some(current);
    }
    Some(current + 1).filter(|next| last.is_none_or(|last| *next <= last))
}

/// One history line in the user's language.
pub fn history_line(lang: &str, row: &Value) -> String {
    let kind = i18n::text(lang, if row["category"] == "dub" { "cli_kind_dub" } else { "cli_kind_sub" });
    let episode = crate::providers::common::fmt_ep(row["episode"].as_f64().unwrap_or(0.0));
    let position = format!("{} / {}", clock(row["position_ms"].as_i64().unwrap_or(0)), clock(row["duration_ms"].as_i64().unwrap_or(0)));
    crate::cli::out::fill(lang, "cli_history_line", &[("title", row["title"].as_str().unwrap_or("")), ("episode", &episode), ("kind", kind), ("position", &position)])
}
