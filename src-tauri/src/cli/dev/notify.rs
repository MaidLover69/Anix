//! `dev notify-test`: one sample desktop notification; nothing is recorded.

use crate::cli::out::{self, Out, EXIT_FAILED, EXIT_OK};
use serde_json::json;
use std::sync::Arc;

pub async fn run(out: Out) -> i32 {
    let state = match crate::headless::state().await {
        Ok(state) => state,
        Err(e) => {
            out::error(&e.to_string());
            return EXIT_FAILED;
        }
    };
    // A click has nothing to open here.
    let on_click: crate::notifier::OnClick = Arc::new(|_| {});
    let sink = crate::notifier::DesktopSink::new("Anix".to_string(), state.client.clone(), crate::notifier::cover_dir(), on_click);
    crate::notifier::show_sample(&state.pool, &sink).await;
    out.emit(&json!({ "shown": true }));
    EXIT_OK
}
