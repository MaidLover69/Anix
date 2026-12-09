//! `dev doctor`: what a bug report needs, as JSON or text. Never logins.

use super::{data_dir, paths};
use crate::plugins::registry::{PluginRegistry, RegistryOptions};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const NET_TIMEOUT: Duration = Duration::from_secs(7);
/// Catalogue endpoints probed by `--net`: any HTTP answer, even an error, means reachable.
const CATALOGUE_PROBES: [(&str, &str); 4] = [
    ("anilist", "https://graphql.anilist.co"),
    ("myanimelist", "https://api.myanimelist.net/v2/"),
    ("kitsu", "https://kitsu.io/api/edge/"),
    ("shikimori", "https://shikimori.io/api/"),
];

/// The package this binary came from. DEB, RPM and AUR share `/usr/bin/anix`; they cannot be told apart.
pub fn build_kind(appimage: bool, flatpak: bool, exe: Option<&Path>) -> &'static str {
    if appimage {
        "appimage"
    } else if flatpak {
        "flatpak"
    } else if exe == Some(Path::new("/usr/bin/anix")) {
        "package"
    } else {
        "dev"
    }
}

/// The first `name` found on `PATH`.
fn which(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join(name)).find(|p| p.is_file())
}

/// Process ids of other running `anix` programs. Listed only.
fn other_anix_pids() -> Vec<u32> {
    let me = std::process::id();
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    let mut pids: Vec<u32> = entries
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| *pid != me)
        .filter(|pid| std::fs::read_to_string(format!("/proc/{}/comm", pid)).is_ok_and(|c| c.trim() == "anix"))
        .collect();
    pids.sort_unstable();
    pids
}

fn libmpv() -> Value {
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("../lib/anix/libmpv.so.2")))
        .filter(|p| p.exists());
    let system = crate::commands::player::sanitized_command("ldconfig")
        .arg("-p")
        .output()
        .ok()
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout).lines().find(|l| l.contains("libmpv.so.2")).map(|l| l.trim().to_string())
        });
    json!({ "found": bundled.is_some() || system.is_some(), "bundled": bundled, "system": system })
}

/// Only whether the tool is installed: running it would write GStreamer's registry cache.
fn gstreamer() -> Value {
    let tool = which("gst-inspect-1.0");
    json!({ "found": tool.is_some(), "tool": tool })
}

/// The real release-check timer, asked read-only: `is-enabled` and `is-active`. `None` when
/// `systemctl` cannot be run or reaches no user session (it then prints nothing on stdout).
pub(super) fn timer_state() -> Option<String> {
    let ask = |verb: &str| {
        std::process::Command::new("systemctl")
            .args(["--user", verb, &format!("{}.timer", crate::system::background::UNIT_NAME)])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|answer| !answer.is_empty())
    };
    Some(format!("enabled={} active={}", ask("is-enabled")?, ask("is-active")?))
}

fn release_check_timer() -> Value {
    let config = super::config_dir().and_then(|dir| dir.parent().map(Path::to_path_buf));
    let installed = config.as_deref().is_some_and(crate::system::background::is_installed);
    // `systemctl` talks to the real user session, which a profile does not isolate.
    let enabled = if crate::profile::active().is_some() {
        Value::from("not asked (profile)")
    } else {
        std::process::Command::new("systemctl")
            .args(["--user", "is-enabled", &format!("{}.timer", crate::system::background::UNIT_NAME)])
            .output()
            .map(|o| Value::from(String::from_utf8_lossy(&o.stdout).trim().to_string()))
            .unwrap_or(Value::Null)
    };
    json!({ "installed": installed, "enabled": enabled })
}

/// Read from the plugin state file; nothing is created, loaded or run.
fn extensions() -> Value {
    let dir = data_dir().map(|dir| dir.join("plugins"));
    let Some(dir) = dir.filter(|d| d.is_dir()) else {
        return json!({ "count": 0, "enabled": 0, "failed": [], "note": "no plugins folder" });
    };
    let plugins = PluginRegistry::open(dir, RegistryOptions::default()).list_plugins();
    json!({
        "count": plugins.len(),
        "enabled": plugins.iter().filter(|p| p.enabled).count(),
        "failed": plugins.iter().filter(|p| p.status == "error").map(|p| p.id.clone()).collect::<Vec<_>>(),
    })
}

async fn catalogue() -> Value {
    let client = crate::clients::http::build_http_client();
    let mut sources = Vec::new();
    for (name, url) in CATALOGUE_PROBES {
        let start = Instant::now();
        let answer = client.get(url).timeout(NET_TIMEOUT).send().await;
        let ms = start.elapsed().as_millis() as u64;
        sources.push(match answer {
            Ok(r) => json!({ "source": name, "reachable": true, "status": r.status().as_u16(), "ms": ms }),
            Err(e) => json!({ "source": name, "reachable": false, "error": e.without_url().to_string(), "ms": ms }),
        });
    }
    Value::Array(sources)
}

pub async fn report(net: bool) -> Value {
    let exe = std::env::current_exe().ok();
    let unclean = data_dir().map(|dir| crate::system::session_marker::peek(&dir)).unwrap_or(0);
    let marker = data_dir().is_some_and(|dir| dir.join(crate::system::session_marker::FILE_NAME).exists());
    let env = |name: &str| std::env::var(name).ok();
    let mut doctor = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "build_kind": build_kind(std::env::var_os("APPIMAGE").is_some(), crate::system::is_flatpak(), exe.as_deref()),
        "profile": crate::profile::active(),
        "paths": paths(),
        "renderer_env": {
            "WEBKIT_DISABLE_DMABUF_RENDERER": env("WEBKIT_DISABLE_DMABUF_RENDERER"),
            "WEBKIT_FORCE_DMABUF_RENDERER": env("WEBKIT_FORCE_DMABUF_RENDERER"),
            "WEBKIT_DISABLE_COMPOSITING_MODE": env("WEBKIT_DISABLE_COMPOSITING_MODE"),
        },
        "safe_mode": {
            "would_start": crate::system::safe_mode::needed(unclean),
            "compositing_off_too": crate::system::safe_mode::compositing_needed(unclean),
        },
        "crash_marker": { "present": marker, "unclean_starts_in_a_row": unclean },
        "libmpv": libmpv(),
        "gstreamer": gstreamer(),
        "tools": {
            "mpv": which("mpv"),
            "vlc": which("vlc"),
            "ffmpeg": which("ffmpeg"),
            "fzf": which("fzf"),
        },
        "extensions": extensions(),
        "release_check_timer": release_check_timer(),
        "other_anix_pids": other_anix_pids(),
    });
    if net {
        doctor["catalogue"] = catalogue().await;
    }
    doctor
}
