//! Saving watch progress without a window: the history row, the "never lowers progress" rule,
//! the queued tracker update, and the headless mpv sink the CLI uses.

use anix_lib::accounts::oauth::Service;
use anix_lib::accounts::sync;
use anix_lib::commands::library::save_progress;
use anix_lib::db;
use anix_lib::mpv_ipc::{follow, EpisodeTarget, HeadlessSink};
use anix_lib::state::AppState;
use std::sync::Arc;
use tokio::io::AsyncWriteExt;

fn target() -> EpisodeTarget {
    EpisodeTarget {
        anilist_id: 154587,
        title: "Frieren".into(),
        cover: None,
        episode_number: 3.0,
        episode_title: None,
        provider: "test".into(),
        category: "sub".into(),
    }
}

/// Points HOME and every XDG folder at a scratch profile, once, before the first `AppState`
/// reads them (the owner's real data is never opened). Left in the temp folder; the next run
/// clears it first.
fn profile_dir() -> &'static std::path::Path {
    static DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join("anix-progress-v15-profile");
        let _ = std::fs::remove_dir_all(&dir);
        anix_lib::profile::apply(&dir).expect("scratch profile")
    })
}

async fn state() -> AppState {
    profile_dir();
    AppState::new(db::init_db_in_memory().await.unwrap())
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("anix-progress-{}-{}", name, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const EPISODE_MS: i64 = 1_400_000;

#[tokio::test]
async fn saving_past_the_threshold_stores_the_row_and_queues_a_tracker_update() {
    // Arrange
    let state = state().await;
    // Act
    let queued = save_progress(&state, &target(), EPISODE_MS, EPISODE_MS).await.unwrap();
    // Assert
    assert!(queued);
    assert_eq!(db::get_watched_episodes(&state.pool, 154587).await.unwrap(), vec![3.0]);
    let pending = sync::pending(&state.pool, Service::AniList).await.unwrap();
    assert_eq!(pending.len(), 1);
}

#[tokio::test]
async fn a_save_before_the_threshold_queues_nothing() {
    // Arrange
    let state = state().await;
    // Act
    let queued = save_progress(&state, &target(), 600_000, EPISODE_MS).await.unwrap();
    // Assert
    assert!(!queued);
    assert!(sync::pending(&state.pool, Service::AniList).await.unwrap().is_empty());
    let progress = db::get_episode_progress(&state.pool, 154587, 3.0).await.unwrap();
    assert_eq!(progress, Some((600_000, EPISODE_MS)));
}

#[tokio::test]
async fn a_non_finite_episode_number_is_refused() {
    let state = state().await;
    let mut t = target();
    t.episode_number = f64::NAN;
    assert!(save_progress(&state, &t, 1, EPISODE_MS).await.is_err());
}

/// The headless path never creates or changes `settings.json` (the CLI only queues).
#[tokio::test]
async fn the_headless_save_does_not_touch_settings() {
    // Arrange
    let state = state().await;
    // Act
    save_progress(&state, &target(), EPISODE_MS, EPISODE_MS).await.unwrap();
    // Assert: the scratch profile's config folder stays empty (or is never made).
    let config = profile_dir().join("config");
    let entries = std::fs::read_dir(&config).map(|d| d.count()).unwrap_or(0);
    assert_eq!(entries, 0, "the headless save wrote into the config folder");
}

#[tokio::test]
async fn a_save_never_lowers_the_progress_already_stored() {
    // Arrange: episode 3 finished, and the tracker update queued.
    let state = state().await;
    save_progress(&state, &target(), EPISODE_MS, EPISODE_MS).await.unwrap();
    // Act: a later, earlier-position save of the same episode (a replay from the start).
    let queued = save_progress(&state, &target(), 5_000, EPISODE_MS).await.unwrap();
    // Assert: still counted as watched, nothing new queued.
    assert!(!queued);
    assert_eq!(db::get_watched_episodes(&state.pool, 154587).await.unwrap(), vec![3.0]);
    assert_eq!(sync::pending(&state.pool, Service::AniList).await.unwrap().len(), 1);
}

#[tokio::test]
async fn follow_with_the_headless_sink_saves_the_position_of_a_fake_mpv() {
    // Arrange: a fake mpv socket that plays 30 s of a 1400 s file, pauses, and hangs up.
    let dir = scratch("sock");
    let socket = dir.join("mpv.sock");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut script = String::from("{\"event\":\"property-change\",\"id\":2,\"name\":\"duration\",\"data\":1400}\n");
        for t in 0..=30 {
            script.push_str(&format!("{{\"event\":\"property-change\",\"id\":1,\"name\":\"time-pos\",\"data\":{}}}\n", t));
        }
        script.push_str("{\"event\":\"property-change\",\"id\":3,\"name\":\"pause\",\"data\":true}\n");
        stream.write_all(script.as_bytes()).await.unwrap();
    });
    let child = tokio::process::Command::new("sleep").arg("0.3").spawn().unwrap();
    let state = Arc::new(state().await);
    // Act
    follow(HeadlessSink::new(state.clone()), child, socket, target()).await;
    // Assert
    let progress = db::get_episode_progress(&state.pool, 154587, 3.0).await.unwrap();
    assert_eq!(progress, Some((30_000, EPISODE_MS)));
    let _ = std::fs::remove_dir_all(&dir);
}
