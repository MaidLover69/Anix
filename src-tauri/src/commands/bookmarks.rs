use crate::bookmarks::{self, Bookmark};
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub async fn list_bookmarks(state: State<'_, AppState>, anilist_id: i32, episode_number: f64) -> Result<Vec<Bookmark>, String> {
    bookmarks::list(&state.pool, anilist_id, episode_number).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn add_bookmark(
    state: State<'_, AppState>,
    anilist_id: i32,
    episode_number: f64,
    seconds: f64,
    label: String,
) -> Result<Bookmark, String> {
    bookmarks::add(&state.pool, anilist_id, episode_number, seconds, &label).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_bookmark(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    bookmarks::delete(&state.pool, id).await.map_err(|e| e.to_string())
}
