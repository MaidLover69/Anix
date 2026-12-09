//! `dev selftest`: offline checks in a scratch profile. One line per check; exit 0 when all pass.

use super::fail;
use crate::cli::out::{Out, EXIT_FAILED, EXIT_OK};
use crate::profile;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

type Check = Result<String, String>;

pub async fn run(out: Out) -> i32 {
    // Inside a profile it must be a scratch one; without, a temporary one is made and removed.
    let (dir, temporary) = match profile::active() {
        Some(dir) if profile::is_scratch(&dir) => (dir, false),
        Some(dir) => return fail(&format!("{} is not a scratch profile (no {} inside)", dir.display(), profile::MARKER)),
        None => {
            let dir = std::env::temp_dir().join(format!("anix-selftest-{}", std::process::id()));
            let made = profile::create(&dir).and_then(|dir| profile::apply(&dir).map_err(|e| e.to_string()));
            match made {
                Ok(dir) => (dir, true),
                Err(e) => return fail(&e),
            }
        }
    };
    let mut checks: Vec<(&str, Check)> = Vec::new();
    checks.push(("database", database().await));
    checks.push(("settings", settings()));
    checks.extend(proxy(&dir).await);
    checks.push(("leftovers", leftovers(&dir)));
    if temporary {
        let _ = profile::remove(&dir);
    }

    let ok = checks.iter().all(|(_, c)| c.is_ok());
    let items: Vec<Value> = checks
        .iter()
        .map(|(name, check)| match check {
            Ok(detail) => json!({ "name": name, "ok": true, "detail": detail }),
            Err(detail) => json!({ "name": name, "ok": false, "detail": detail }),
        })
        .collect();
    if out.json {
        out.emit(&json!({ "ok": ok, "checks": items }));
    } else {
        for item in &items {
            let mark = if item["ok"] == true { "ok  " } else { "FAIL" };
            println!("{} {:<14} {}", mark, item["name"].as_str().unwrap_or(""), item["detail"].as_str().unwrap_or(""));
        }
    }
    if ok { EXIT_OK } else { EXIT_FAILED }
}

async fn database() -> Check {
    let state = crate::headless::state().await.map_err(|e| e.to_string())?;
    let tables: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('watchlist', 'watch_history', 'notices')",
    )
    .fetch_one(&state.pool)
    .await
    .map_err(|e| e.to_string())?;
    // Migrating again must change nothing.
    crate::db::run_migrations(&state.pool).await.map_err(|e| e.to_string())?;
    if tables != 3 {
        return Err(format!("expected 3 core tables, found {}", tables));
    }
    Ok(format!("created and migrated twice; {} extensions installed", state.plugins.list_plugins().len()))
}

fn settings() -> Check {
    let dir = crate::db::get_config_dir().map_err(|e| e.to_string())?;
    let path = dir.join("settings.json");
    let written = json!({ "app_language": "en", "anilist_token": "selftest-secret", "mal_access_token": "selftest-secret" });
    std::fs::write(&path, written.to_string()).map_err(|e| e.to_string())?;
    let mut read = crate::commands::settings::saved_settings();
    if read != written {
        return Err("the settings read back differ from what was written".to_string());
    }
    crate::accounts::store::redact_secrets(&mut read);
    if read.to_string().contains("selftest-secret") || read["app_language"] != "en" {
        return Err("redaction left a login or dropped a setting".to_string());
    }
    Ok("round-trip ok; logins redacted".to_string())
}

async fn proxy(dir: &Path) -> Vec<(&'static str, Check)> {
    let result = proxy_checks(dir).await;
    match result {
        Ok(checks) => checks,
        Err(e) => vec![("proxy", Err(e))],
    }
}

fn status_of(response: Result<reqwest::Response, reqwest::Error>) -> Result<u16, String> {
    response.map(|r| r.status().as_u16()).map_err(|e| e.without_url().to_string())
}

async fn proxy_checks(dir: &Path) -> Result<Vec<(&'static str, Check)>, String> {
    let video: PathBuf = dir.join("selftest.mp4");
    std::fs::write(&video, b"anix selftest").map_err(|e| e.to_string())?;
    let key = crate::local_media::register_playable(crate::local_media::PlayableKind::Video, &video).map_err(|e| e.to_string())?;
    let base = crate::stream_proxy::start()?;
    let client = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().map_err(|e| e.to_string())?;

    let served = status_of(client.get(format!("{}/local/{}", base, key)).send().await);
    let (host, token) = base.rsplit_once('/').ok_or("the proxy address has no token")?;
    let wrong = status_of(client.get(format!("{}/{}/local/{}", host, "0".repeat(token.len()), key)).send().await);

    // A loopback server the proxy must not be talked into fetching from.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let reached = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let seen = reached.clone();
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            seen.store(true, std::sync::atomic::Ordering::SeqCst);
            let _ = stream.read(&mut [0u8; 512]);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
        }
    });
    let private = status_of(client.get(format!("{}/proxy?url=http://127.0.0.1:{}/x", base, port)).send().await);
    tokio::time::sleep(Duration::from_millis(100)).await;

    let expect = |got: Result<u16, String>, want: u16, what: &str| -> Check {
        match got {
            Ok(code) if code == want => Ok(what.to_string()),
            Ok(code) => Err(format!("{}: expected {}, got {}", what, want, code)),
            Err(e) => Err(format!("{}: {}", what, e)),
        }
    };
    Ok(vec![
        ("proxy-200", expect(served, 200, "a registered local file is served")),
        ("proxy-token", expect(wrong, 403, "a wrong token is refused (403)")),
        (
            "proxy-private",
            match private {
                Ok(200) => Err("a private upstream was fetched through the proxy".to_string()),
                _ if reached.load(std::sync::atomic::Ordering::SeqCst) => Err("the proxy connected to a private upstream".to_string()),
                Ok(code) => Ok(format!("a private upstream is refused ({})", code)),
                Err(e) => Err(e),
            },
        ),
    ])
}

/// Child processes of this one still running, and session files a profile must never get.
fn leftovers(dir: &Path) -> Check {
    let me = std::process::id();
    let children: Vec<String> = std::fs::read_dir("/proc")
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter_map(|e| {
                    let stat = std::fs::read_to_string(e.path().join("stat")).ok()?;
                    let after = &stat[stat.rfind(')')? + 2..];
                    let ppid: u32 = after.split_whitespace().nth(1)?.parse().ok()?;
                    (ppid == me).then(|| e.file_name().to_string_lossy().into_owned())
                })
                .collect()
        })
        .unwrap_or_default();
    if !children.is_empty() {
        return Err(format!("child processes still running: {}", children.join(", ")));
    }
    for name in ["systemd", "autostart"] {
        if dir.join("config").join(name).exists() {
            return Err(format!("the profile got a {} folder: a login-session hook was not refused", name));
        }
    }
    Ok("no child processes; no timer, autostart or handler files".to_string())
}
