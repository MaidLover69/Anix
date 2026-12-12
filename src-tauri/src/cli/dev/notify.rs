//! `dev notify-test`: one sample desktop notification; nothing is recorded.

use crate::cli::out::{self, Out, EXIT_FAILED, EXIT_OK};
use serde_json::json;
use std::sync::Arc;

pub async fn run(out: Out) -> i32 {
    // Read-only: the bell's title comes from a read-only connection (an empty in-memory one when
    // there is no database), and with no cover folder nothing is downloaded or cached.
    let path = super::data_dir().map(|dir| crate::db::database_path(&dir)).filter(|p| p.is_file());
    let before = path.as_deref().map(super::db::side_files).unwrap_or_default();
    let pool = match &path {
        Some(path) => super::db::open_read_only(path).await.ok(),
        None => None,
    };
    let from_file = pool.is_some();
    let pool = match pool {
        Some(pool) => pool,
        None => match sqlx::SqlitePool::connect("sqlite::memory:").await {
            Ok(pool) => pool,
            Err(e) => {
                out::error(&e.to_string());
                return EXIT_FAILED;
            }
        },
    };
    // A click has nothing to open here.
    let on_click: crate::notifier::OnClick = Arc::new(|_| {});
    let sink = crate::notifier::DesktopSink::new("Anix".to_string(), reqwest::Client::new(), None, on_click);
    crate::notifier::show_sample(&pool, &sink).await;
    if let (true, Some(path)) = (from_file, &path) {
        super::db::close_read_only(pool, path, before).await;
    }
    out.emit(&json!({ "shown": true }));
    EXIT_OK
}
