//! The app's state without a window: the database, the clients and the loaded extensions.
//! Used by `--background` and by `--cli`.

use crate::error::AppError;
use crate::state::AppState;

/// Opens (creating and migrating) the database, builds the state and loads the installed
/// extensions from disk.
pub async fn state() -> Result<AppState, AppError> {
    let pool = crate::db::init_db().await?;
    let state = AppState::new(pool);
    state.plugins.load_all().await;
    Ok(state)
}
