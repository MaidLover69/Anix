//! `anix --cli bell`: the "notify me" switch of one title. It writes the same row as the app's
//! bell; a running Anix plans its alerts again from the database.

use super::args::Bell;
use super::out::{self, Out, EXIT_FAILED, EXIT_OK};
use super::session::{self, Ui};
use super::watch::{Deps, LiveLookup, Title};
use super::{pick, args::WatchOpts};
use crate::error::AppError;
use crate::i18n;
use crate::models::NotificationPreference;
use serde_json::json;
use std::io::IsTerminal;
use std::sync::Arc;

/// Switches the bell of `title` the way the app's bell does.
pub async fn set_bell(pool: &sqlx::SqlitePool, title: &Title, on: bool) -> Result<(), AppError> {
    // Same check as the app's command: id 0 is no title.
    if title.id == 0 {
        return Err(AppError::Other("Unknown anime".to_string()));
    }
    crate::db::save_notification_preference(pool, &NotificationPreference::new(title.id, on, title.title.clone(), None)).await
}

pub async fn run(bell: Bell, out: Out) -> i32 {
    let lang = i18n::current();
    let state = match crate::headless::state().await {
        Ok(state) => Arc::new(state),
        Err(e) => {
            out::error(&e.to_string());
            return EXIT_FAILED;
        }
    };
    let deps = Deps { pool: state.pool.clone(), lookup: Arc::new(LiveLookup(state.catalogue.clone())), providers: None, state: state.clone() };
    let tty = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let ui = Ui { tty, fzf: pick::use_fzf(false, std::env::var("ANIX_CLI_FZF").ok().as_deref(), tty, pick::fzf_installed()) };
    let opts = WatchOpts { first: bell.first, ..WatchOpts::default() };
    let title = match session::resolve_title(&deps, &ui, &opts, &bell.target).await {
        Ok(title) => title,
        Err(f) => {
            if !f.message.is_empty() {
                out::error(&f.message);
            }
            return f.code;
        }
    };
    if let Err(e) = set_bell(&deps.pool, &title, bell.on).await {
        out::error(&e.to_string());
        return EXIT_FAILED;
    }
    crate::commands::schedule::BELLS_CHANGED.notify_one();
    if out.json {
        out.emit(&json!({ "id": title.id, "title": title.title, "bell": if bell.on { "on" } else { "off" } }));
    } else {
        let key = if bell.on { "cli_bell_on" } else { "cli_bell_off" };
        println!("{}", crate::cli::out::fill(lang, key, &[("title", &title.title)]));
    }
    EXIT_OK
}
