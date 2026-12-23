//! The commands people type: menus, the episode queue and the questions after a play.
//! Prompts and lists go to stdout, notes and errors to stderr; with `--json` nothing is asked.

use super::args::{Mark, PlayerChoice, Target, Watch, WatchOpts};
use super::episodes::{Episodes, MAX_EPISODE};
use super::out::{self, Out, EXIT_FAILED, EXIT_NOT_FOUND, EXIT_OK, EXIT_USAGE};
use super::pick::{self, After};
use super::watch::{self, Deps, Failure, LiveLookup, Plan, Title};
use crate::i18n;
use serde_json::{json, Value};
use std::io::{BufRead, IsTerminal, Write};
use std::sync::Arc;

/// How often an unreadable yes/no answer is asked again.
const ASK_TRIES: usize = 3;

/// Longest episode list the numbered menu prints in full.
const LIST_FULL_UP_TO: u32 = 40;

pub(crate) struct Ui {
    /// Both ends are terminals, so questions can be asked.
    pub(crate) tty: bool,
    pub(crate) fzf: bool,
}

pub(super) fn ask_line(prompt: &str) -> Option<String> {
    print!("{}", prompt);
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    (std::io::stdin().lock().read_line(&mut line).ok()? > 0).then_some(line)
}

fn choose(ui: &Ui, lang: &str, word_key: &str, prompt_key: &str, vars: &[(&str, &str)], items: &[String], default: Option<usize>) -> Option<usize> {
    if ui.fzf {
        if let Some(chosen) = pick::run_fzf(i18n::text(lang, word_key), items, default, false) {
            return chosen.first().copied();
        }
    }
    pick::pick_numbered(&mut std::io::stdin().lock(), &mut std::io::stdout(), &crate::cli::out::fill(lang, prompt_key, vars), items, default.or(Some(0)))
}

fn title_line(t: &Title) -> String {
    let mut parts = vec![super::out::clean(&t.title)];
    parts.extend(t.year.map(|y| y.to_string()));
    parts.extend(t.format.clone());
    parts.extend(t.episodes.map(|e| format!("{} ep", e)));
    parts.join(" · ")
}

fn pick_title(ui: &Ui, lang: &str, found: &[Title], first: bool) -> Option<Title> {
    if first {
        return found.first().cloned();
    }
    let items: Vec<String> = found.iter().map(title_line).collect();
    choose(ui, lang, "cli_title_word", "cli_prompt_title", &[], &items, Some(0)).map(|i| found[i].clone())
}

/// One episode, asked for: a list with marks and the first unwatched one preselected (fzf, or
/// numbered for a short show), else just the number.
async fn pick_episode(deps: &Deps, ui: &Ui, lang: &str, title: &Title) -> Option<u32> {
    // Without a known count any episode up to the parser's cap is accepted, and no list is printed.
    let known = title.last_episode();
    let last = known.unwrap_or(MAX_EPISODE);
    let watched = crate::db::get_watched_episodes(&deps.pool, title.id as i32).await.unwrap_or_default();
    let next = watch::next_unwatched(last, &watched).unwrap_or(last);
    let (last_text, next_text) = (last.to_string(), next.to_string());
    let vars = [("last", last_text.as_str()), ("next", next_text.as_str())];
    if known.is_some() && (ui.fzf || last <= LIST_FULL_UP_TO) {
        let items: Vec<String> = (1..=last)
            .map(|n| format!("{} {}", if watched.iter().any(|w| (w - f64::from(n)).abs() < 0.01) { "✓" } else { " " }, n))
            .collect();
        if ui.fzf {
            return choose(ui, lang, "cli_episode_word", "cli_prompt_episode", &vars, &items, Some(next as usize - 1)).map(|i| i as u32 + 1);
        }
        for item in &items {
            println!("  {}", item);
        }
    }
    let prompt = crate::cli::out::fill(lang, "cli_prompt_episode", &vars);
    loop {
        let line = ask_line(&prompt)?;
        match line.trim() {
            "" => return Some(next),
            q if q.eq_ignore_ascii_case("q") => return None,
            n => {
                if let Some(n) = n.parse::<u32>().ok().filter(|n| (1..=last).contains(n)) {
                    return Some(n);
                }
            }
        }
    }
}

/// Sub or dub, named by the languages the user ranked; `None` when they quit.
fn pick_audio(ui: &Ui, lang: &str, dub_default: bool) -> Option<bool> {
    let prefs = crate::commands::settings::language_prefs();
    let sub = crate::cli::out::fill(lang, "wanted_sub", &[("languages", &i18n::language_list(lang, &prefs.sub))]);
    let dub = crate::cli::out::fill(lang, "wanted_dub", &[("languages", &i18n::language_list(lang, &prefs.dub))]);
    choose(ui, lang, "cli_audio_word", "cli_prompt_audio", &[], &[sub, dub], Some(usize::from(dub_default))).map(|i| i == 1)
}

pub(super) fn failure_exit(failure: &Failure) -> i32 {
    out::error(&failure.message);
    failure.code
}

fn player_for(opts: &WatchOpts) -> (PlayerChoice, &'static str) {
    let setting = crate::commands::settings::saved_settings()["external_player"].as_str().map(String::from);
    let player = watch::choose_player(opts.player, setting.as_deref(), crate::system::is_flatpak());
    let program = watch::choose_program(opts.player, setting.as_deref());
    (player, program)
}

/// Whether to record the episode: asked here after a player that does not report back.
fn wants_mark(lang: &str, mark: Mark, tty: bool, episode: f64) -> bool {
    match watch::mark_decision(mark, tty) {
        Some(answer) => answer,
        None => {
            let prompt = crate::cli::out::fill(lang, "cli_mark_ask", &[("episode", &crate::providers::common::fmt_ep(episode))]);
            // Asked again on an answer it cannot read; still unclear after three tries counts as no.
            let (yes, no) = (i18n::text(lang, "cli_answer_yes"), i18n::text(lang, "cli_answer_no"));
            for _ in 0..ASK_TRIES {
                let Some(line) = ask_line(&prompt) else { return false };
                if let Some(answer) = pick::parse_yes_no(&line, yes, no) {
                    return answer;
                }
            }
            false
        }
    }
}

pub(super) struct Session<'a> {
    pub(super) deps: &'a Deps,
    pub(super) ui: &'a Ui,
    pub(super) out: Out,
    pub(super) opts: &'a WatchOpts,
    pub(super) title: Title,
    pub(super) dub: bool,
    /// Episodes still to play; empty in the menu flow, where `next` is the following episode.
    pub(super) queue: Vec<u32>,
    /// The queue was given on the command line (the menu's "next" stops when it runs out).
    pub(super) explicit: bool,
    /// Titles (with their episodes) that follow once `queue` is used up; `[n]ext` continues into them.
    pub(super) then: Vec<(Title, Vec<u32>)>,
}

impl Session<'_> {
    /// The next episode of the queue, moving on to the next title when this one's is used up.
    fn advance(&mut self) -> Option<u32> {
        if self.queue.is_empty() && !self.then.is_empty() {
            let (title, episodes) = self.then.remove(0);
            self.title = title;
            self.queue = episodes;
        }
        (!self.queue.is_empty()).then(|| self.queue.remove(0))
    }

    async fn play_one(&self, episode: u32) -> Result<(), Failure> {
        let lang = i18n::current();
        let (player, program) = player_for(self.opts);
        let plan = Plan {
            title: self.title.clone(),
            episode: f64::from(episode),
            dub: self.dub,
            ext: self.opts.ext.clone(),
            player,
            program,
            search_path: None,
        };
        let played = watch::play_episode(self.deps, &plan, true).await?;
        let kind = if self.dub { "dub" } else { "sub" };
        if self.out.json {
            let mut value = json!(played);
            value["title"] = json!(self.title.title);
            value["id"] = json!(self.title.id);
            value["episode"] = json!(episode);
            value["category"] = json!(kind);
            value["command"] = json!(watch::shell_line(&played.program, &played.args));
            self.out.emit(&value);
        } else if !played.started {
            println!("{}", i18n::text(lang, "cli_print_intro"));
            println!("{}", watch::shell_line(&played.program, &played.args));
        } else {
            eprintln!("{}", crate::cli::out::fill(lang, "cli_playing", &[("title", &self.title.title), ("episode", &episode.to_string()), ("provider", &played.provider)]));
        }
        if !played.followed && wants_mark(lang, self.opts.mark, self.ui.tty && !self.out.json, f64::from(episode)) {
            if let Err(e) = watch::mark_watched(self.deps, &self.title, f64::from(episode), kind, &played.provider).await {
                out::error(&e);
            }
        }
        Ok(())
    }

    /// Plays `first`, then whatever the queue or the menu asks for.
    pub(super) async fn run(mut self, first: u32) -> i32 {
        let lang = i18n::current();
        let mut current = first;
        loop {
            if let Err(failure) = self.play_one(current).await {
                return failure_exit(&failure);
            }
            if !self.ui.tty || self.out.json {
                match self.advance() {
                    Some(next) => {
                        current = next;
                        continue;
                    }
                    None => return EXIT_OK,
                }
            }
            let last = self.title.last_episode().unwrap_or(u32::MAX);
            let Some(line) = ask_line(i18n::text(lang, "cli_after_menu")) else { return EXIT_OK };
            match pick::parse_after(&line) {
                After::Next => match self.advance() {
                    Some(next) => current = next,
                    None if self.explicit || current >= last => return EXIT_OK,
                    None => current += 1,
                },
                After::Replay => {}
                After::Previous => current = current.saturating_sub(1).max(1),
                After::Episode => match pick_episode(self.deps, self.ui, lang, &self.title).await {
                    Some(n) => current = n,
                    None => return EXIT_OK,
                },
                After::SubDub => self.dub = !self.dub,
                After::Quit => return EXIT_OK,
                After::Invalid => {}
            }
        }
    }
}

/// Before any catalogue request: with no extension there is nothing to play, and no reason to ask
/// the network. The exit code when there is none.
pub(super) fn require_extension(deps: &Deps) -> Option<i32> {
    if !deps.manager().provider_names().is_empty() {
        return None;
    }
    out::error(i18n::text(i18n::current(), "cli_no_extension"));
    Some(out::EXIT_NO_EXTENSION)
}

pub(crate) async fn resolve_title(deps: &Deps, ui: &Ui, opts: &WatchOpts, target: &Target) -> Result<Title, Failure> {
    let lang = i18n::current();
    match target {
        Target::Id(id) => deps.lookup.title(*id).await.map_err(|e| {
            // Only the catalogue saying "no such title" is exit 3; being unable to ask is a failure.
            let code = if matches!(e, crate::error::AppError::Parse(_)) { EXIT_NOT_FOUND } else { EXIT_FAILED };
            let message = if crate::catalogue::is_all_down(&e) { i18n::text(lang, "cli_offline").to_string() } else { e.to_string() };
            Failure { code, message }
        }),
        Target::Query(query) => {
            let found = watch::search_titles(deps, query).await?;
            if !opts.first && !ui.tty {
                return Err(Failure { code: EXIT_USAGE, message: i18n::text(lang, "cli_no_tty").to_string() });
            }
            pick_title(ui, lang, &found, opts.first).ok_or(Failure { code: EXIT_OK, message: String::new() })
        }
    }
}

async fn play_command(deps: &Deps, ui: &Ui, out: Out, target: Target, episodes: Option<Episodes>, opts: &WatchOpts) -> i32 {
    let lang = i18n::current();
    if let Some(code) = require_extension(deps) {
        return code;
    }
    let title = match resolve_title(deps, ui, opts, &target).await {
        Ok(t) => t,
        Err(f) if f.code == EXIT_OK => return EXIT_OK,
        Err(f) => return failure_exit(&f),
    };
    let (queue, explicit) = match &episodes {
        Some(list) => {
            let numbers = list.resolve(title.last_episode());
            if numbers.is_empty() {
                // Only `all` can come out empty, when the catalogue gave no episode count.
                out::error(i18n::text(lang, "cli_all_unknown"));
                return EXIT_USAGE;
            }
            (numbers, true)
        }
        None if ui.tty => match pick_episode(deps, ui, lang, &title).await {
            Some(n) => (vec![n], false),
            None => return EXIT_OK,
        },
        None => {
            out::error(i18n::text(lang, "cli_no_tty"));
            return EXIT_USAGE;
        }
    };
    let dub = if opts.dub || !ui.tty || episodes.is_some() { opts.dub } else { match pick_audio(ui, lang, false) { Some(d) => d, None => return EXIT_OK } };
    let mut queue = queue;
    let first = queue.remove(0);
    Session { deps, ui, out, opts, title, dub, queue, explicit, then: Vec::new() }.run(first).await
}

async fn interactive(deps: &Deps, ui: &Ui, out: Out, query: Option<String>, opts: &WatchOpts) -> i32 {
    let lang = i18n::current();
    if !ui.tty || out.json {
        out::error(i18n::text(lang, "cli_no_tty"));
        return EXIT_USAGE;
    }
    let query = match query {
        Some(q) => q,
        None => match ask_line(i18n::text(lang, "cli_search_prompt")).map(|l| l.trim().to_string()) {
            Some(q) if !q.is_empty() => q,
            _ => return EXIT_OK,
        },
    };
    play_command(deps, ui, out, Target::Query(query), None, opts).await
}

async fn continue_command(deps: &Deps, ui: &Ui, out: Out, opts: &WatchOpts) -> i32 {
    let lang = i18n::current();
    if let Some(code) = require_extension(deps) {
        return code;
    }
    let entry = match watch::continue_target(&deps.pool).await {
        Ok(Some(entry)) => entry,
        Ok(None) => {
            out::error(i18n::text(lang, "cli_continue_none"));
            return EXIT_NOT_FOUND;
        }
        Err(e) => {
            out::error(&e.to_string());
            return EXIT_FAILED;
        }
    };
    // The catalogue knows how many episodes aired; offline, the history's own title will do.
    let title = deps.lookup.title(i64::from(entry.anilist_id)).await.unwrap_or(Title {
        id: i64::from(entry.anilist_id),
        title: entry.title.clone(),
        year: None,
        format: None,
        episodes: None,
        mal_id: None,
        released: None,
    });
    // A number saved before a continuous list was renumbered is mapped to this season's.
    let mut entry = entry;
    let saved = entry.episode_number;
    entry.episode_number = watch::season_number(deps.manager(), &title, saved, opts.dub || entry.category == "dub").await;
    let Some(episode) = watch::continue_episode(&entry, title.last_episode()) else {
        out::error(&crate::cli::out::fill(lang, "cli_continue_end", &[("title", &title.title)]));
        return EXIT_NOT_FOUND;
    };
    let dub = opts.dub || entry.category == "dub";
    Session { deps, ui, out, opts, title, dub, queue: Vec::new(), explicit: false, then: Vec::new() }.run(episode).await
}

fn list_command(out: Out, lang: &str, rows: Result<Vec<Value>, crate::error::AppError>, empty_key: &str, line: impl Fn(&Value) -> String) -> i32 {
    match rows {
        Ok(rows) if out.json => {
            out.emit(&Value::Array(rows));
            EXIT_OK
        }
        Ok(rows) if rows.is_empty() => {
            println!("{}", i18n::text(lang, empty_key));
            EXIT_OK
        }
        Ok(rows) => {
            rows.iter().for_each(|r| println!("{}", line(r)));
            EXIT_OK
        }
        Err(e) => {
            out::error(&e.to_string());
            EXIT_FAILED
        }
    }
}

/// Runs one watching command; returns the exit code.
pub async fn run(command: Watch, out: Out) -> i32 {
    let lang = i18n::current();
    let state = match crate::headless::state().await {
        Ok(state) => Arc::new(state),
        Err(e) => {
            out::error(&e.to_string());
            return EXIT_FAILED;
        }
    };
    let deps = Deps {
        pool: state.pool.clone(),
        lookup: Arc::new(LiveLookup(state.catalogue.clone())),
        providers: None,
        state: state.clone(),
    };
    let tty = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let fzf_for = |opts: &WatchOpts| Ui {
        tty,
        fzf: pick::use_fzf(opts.no_fzf, std::env::var("ANIX_CLI_FZF").ok().as_deref(), tty, pick::fzf_installed()),
    };
    match command {
        Watch::History { limit } => list_command(out, lang, watch::history_rows(&deps.pool, limit).await, "cli_history_empty", |r| watch::history_line(lang, r)),
        Watch::Watching => list_command(out, lang, watch::watching_rows(&deps.pool).await, "cli_watching_empty", |r| r["title"].as_str().unwrap_or("").to_string()),
        Watch::Continue { opts } => continue_command(&deps, &fzf_for(&opts), out, &opts).await,
        Watch::Play { target, episodes, opts } => play_command(&deps, &fzf_for(&opts), out, target, episodes, &opts).await,
        Watch::Interactive { query, opts } => interactive(&deps, &fzf_for(&opts), out, query, &opts).await,
        Watch::New { opts } => super::new_episodes::run(&deps, &fzf_for(&opts), out, &opts).await,
        Watch::Download { target, episodes, opts } => super::download::run(&deps, &fzf_for(&opts), out, target, episodes, &opts).await,
        Watch::Downloads(command) => super::download::manage(&deps, out, command).await,
        Watch::MarkEpisodes { target, episodes, watched, opts } => super::mark::run(&deps, &fzf_for(&opts), out, target, episodes, watched, &opts).await,
    }
}
