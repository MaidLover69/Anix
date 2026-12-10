//! `dev schedule`: what the release checker would announce now. Read-only: nothing is shown and
//! nothing is marked notified. English output only.

use crate::cli::out::{self, Out, EXIT_FAILED, EXIT_OK};
use crate::notifier::{self, Preview};
use serde_json::{json, Value};

fn airing_json(a: &notifier::Airing) -> Value {
    json!({ "media_id": a.media_id, "episode": a.episode, "airing_at": a.airing_at })
}

pub fn report(preview: &Preview, enabled: bool) -> Value {
    json!({
        "release_notifications": enabled,
        "would_notify": preview.fire.iter().map(|n| json!({
            "media_id": n.media_id,
            "title": n.title,
            "text": n.body(),
            "episodes": n.episodes.iter().map(airing_json).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "would_record_silently": preview.silent.iter().map(airing_json).collect::<Vec<_>>(),
        "checks_to_start": preview.checks_start.iter().map(airing_json).collect::<Vec<_>>(),
        "checks_due": preview.checks_due.iter().map(|(media_id, episode, track)| json!({ "media_id": media_id, "episode": episode, "track": track })).collect::<Vec<_>>(),
        "schedule_error": preview.schedule_error,
    })
}

pub async fn run(out: Out) -> i32 {
    let state = match crate::headless::state().await {
        Ok(state) => state,
        Err(e) => {
            out::error(&e.to_string());
            return EXIT_FAILED;
        }
    };
    let settings = notifier::settings_value();
    let enabled = notifier::release_notifications_enabled(&settings);
    let limit_s = crate::release_check::CheckSettings::from_settings(&settings).limit_s;
    let now = crate::db::current_unix_timestamp();
    match notifier::preview(&state.pool, &*state.catalogue, enabled, limit_s, now).await {
        Ok(preview) => {
            out.emit(&report(&preview, enabled));
            if preview.schedule_error.is_some() { EXIT_FAILED } else { EXIT_OK }
        }
        Err(e) => {
            out::error(&e.to_string());
            EXIT_FAILED
        }
    }
}
