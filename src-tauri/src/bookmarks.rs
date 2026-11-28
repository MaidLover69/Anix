//! Bookmarks inside an episode: a saved time (with an optional short label) the viewer can
//! jump back to. Kept per anime id and episode number, so they survive restarts.

use crate::error::AppError;
use serde::Serialize;
use sqlx::{Row, SqliteConnection, SqlitePool};

/// The longest label, in characters.
pub const MAX_LABEL_CHARS: usize = 60;
/// How many bookmarks one episode keeps.
pub const MAX_BOOKMARKS_PER_EPISODE: usize = 100;
/// No episode is longer than a day.
const MAX_SECONDS: f64 = 24.0 * 3600.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bookmark {
    pub id: i64,
    pub position_ms: i64,
    pub label: String,
}

/// Creates the table; called from `db::run_migrations`. Only adds.
pub async fn create_tables(conn: &mut SqliteConnection) -> Result<(), AppError> {
    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS episode_bookmarks (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            anilist_id     INTEGER NOT NULL,
            episode_number REAL NOT NULL,
            position_ms    INTEGER NOT NULL,
            label          TEXT NOT NULL DEFAULT '',
            created_at     INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_bookmarks_episode
            ON episode_bookmarks(anilist_id, episode_number, position_ms);
        "#,
    )
    .execute(conn)
    .await?;
    Ok(())
}

fn check_episode(anilist_id: i32, episode: f64) -> Result<(), AppError> {
    if anilist_id == 0 || !episode.is_finite() || episode < 0.0 {
        return Err(AppError::Other("Not a valid episode".into()));
    }
    Ok(())
}

pub async fn list(pool: &SqlitePool, anilist_id: i32, episode: f64) -> Result<Vec<Bookmark>, AppError> {
    check_episode(anilist_id, episode)?;
    let rows = sqlx::query(
        "SELECT id, position_ms, label FROM episode_bookmarks
         WHERE anilist_id = ? AND episode_number = ? ORDER BY position_ms, id",
    )
    .bind(anilist_id)
    .bind(episode)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| Bookmark { id: r.get("id"), position_ms: r.get("position_ms"), label: r.get("label") })
        .collect())
}

pub async fn add(pool: &SqlitePool, anilist_id: i32, episode: f64, seconds: f64, label: &str) -> Result<Bookmark, AppError> {
    check_episode(anilist_id, episode)?;
    if !seconds.is_finite() || !(0.0..=MAX_SECONDS).contains(&seconds) {
        return Err(AppError::Other("Not a valid time".into()));
    }
    let label = label.trim();
    if label.chars().count() > MAX_LABEL_CHARS || label.chars().any(char::is_control) {
        return Err(AppError::Other("A label is at most 60 characters, without control characters".into()));
    }
    let existing: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM episode_bookmarks WHERE anilist_id = ? AND episode_number = ?")
        .bind(anilist_id)
        .bind(episode)
        .fetch_one(pool)
        .await?;
    if existing as usize >= MAX_BOOKMARKS_PER_EPISODE {
        return Err(AppError::Other("This episode has the most bookmarks it can keep".into()));
    }
    let position_ms = (seconds * 1000.0).round() as i64;
    let id = sqlx::query(
        "INSERT INTO episode_bookmarks (anilist_id, episode_number, position_ms, label, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(anilist_id)
    .bind(episode)
    .bind(position_ms)
    .bind(label)
    .bind(crate::db::current_unix_millis())
    .execute(pool)
    .await?
    .last_insert_rowid();
    Ok(Bookmark { id, position_ms, label: label.to_string() })
}

/// True when a bookmark with this id existed.
pub async fn delete(pool: &SqlitePool, id: i64) -> Result<bool, AppError> {
    let done = sqlx::query("DELETE FROM episode_bookmarks WHERE id = ?").bind(id).execute(pool).await?;
    Ok(done.rows_affected() > 0)
}
