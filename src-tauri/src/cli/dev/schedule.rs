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
        "checks_to_start": preview.checks_start.iter().map(|(a, track)| json!({ "media_id": a.media_id, "episode": a.episode, "airing_at": a.airing_at, "track": track.as_str() })).collect::<Vec<_>>(),
        "checks_due": preview.checks_due.iter().map(|(media_id, episode, track)| json!({ "media_id": media_id, "episode": episode, "track": track })).collect::<Vec<_>>(),
        "schedule_error": preview.schedule_error,
    })
}

pub async fn run(out: Out) -> i32 {
    // Read-only: no database is created or migrated, and the catalogue has no pool to cache ids in.
    let settings = notifier::settings_value();
    let enabled = notifier::release_notifications_enabled(&settings);
    let limit_s = crate::release_check::CheckSettings::from_settings(&settings).limit_s;
    let Some(path) = super::data_dir().map(|dir| crate::db::database_path(&dir)).filter(|p| p.is_file()) else {
        out.emit(&report(&Preview::default(), enabled));
        return EXIT_OK;
    };
    let before = super::db::side_files(&path);
    let pool = match super::db::open_read_only(&path).await {
        Ok(pool) => pool,
        Err(e) => {
            out::error(&e);
            return EXIT_FAILED;
        }
    };
    let client = match crate::clients::http::http_client() {
        Ok(client) => client,
        Err(e) => {
            out::error(&e.to_string());
            return EXIT_FAILED;
        }
    };
    let catalogue = crate::catalogue::Catalogue::new(client, None);
    let now = crate::db::current_unix_timestamp();
    let result = notifier::preview(&pool, &catalogue, enabled, limit_s, now).await;
    super::db::close_read_only(pool, &path, before).await;
    match result {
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
