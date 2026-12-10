//! `dev bundle <file>`: what a bug report needs in one gzip file of JSON, redacted. The owner
//! looks inside before sharing it.

use super::{doctor, fail, log_path, paths};
use crate::cli::out::{Out, EXIT_OK};
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;

const LOG_LINES: usize = 500;

/// Every string of `value` through the diagnostics redaction (one at a time, so the JSON stays valid).
fn redact_all(value: &mut Value, home: Option<&str>) {
    match value {
        Value::String(text) => *text = crate::diagnostics::redact(text, home),
        Value::Array(items) => items.iter_mut().for_each(|v| redact_all(v, home)),
        Value::Object(map) => map.values_mut().for_each(|v| redact_all(v, home)),
        _ => {}
    }
}

fn last_log_lines() -> Vec<String> {
    let text = log_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(LOG_LINES)..].iter().map(|l| l.to_string()).collect()
}

/// The settings as Settings › Save report shows them: no account names, ids or logins.
fn settings() -> Value {
    let raw = super::config_dir()
        .and_then(|dir| std::fs::read_to_string(dir.join("settings.json")).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .unwrap_or_else(|| json!({}));
    crate::diagnostics::report_settings(&raw)
}

pub async fn build() -> Value {
    let mut bundle = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "doctor": doctor::report(false).await,
        "paths": paths(),
        "settings": settings(),
        "log": last_log_lines(),
    });
    let home = dirs::home_dir().map(|h| h.to_string_lossy().into_owned());
    redact_all(&mut bundle, home.as_deref());
    bundle
}

pub async fn run(file: &Path, out: Out) -> i32 {
    let bundle = build().await;
    let text = match serde_json::to_vec_pretty(&bundle) {
        Ok(text) => text,
        Err(e) => return fail(&e.to_string()),
    };
    // `create_new`: an existing file is never overwritten.
    let target = match std::fs::OpenOptions::new().write(true).create_new(true).open(file) {
        Ok(target) => target,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return fail(&format!("{} already exists; choose another file (nothing was overwritten)", file.display()))
        }
        Err(e) => return fail(&format!("{}: {}", file.display(), e)),
    };
    let mut encoder = flate2::write::GzEncoder::new(target, flate2::Compression::default());
    if let Err(e) = encoder.write_all(&text).and_then(|_| encoder.finish().map(|_| ())) {
        let _ = std::fs::remove_file(file);
        return fail(&format!("{}: {}", file.display(), e));
    }
    out.emit(&json!({ "bundle": file, "note": "gzip-compressed JSON; look inside before sharing" }));
    EXIT_OK
}
