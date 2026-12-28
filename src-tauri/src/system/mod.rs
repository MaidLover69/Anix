//! Desktop integration: the tray and background mode, the autostart entry, the windowless
//! `--background` release checks, the AppImage's `anix://` handler, restarts, and the
//! hardware-acceleration diagnostics of Settings › System, and the OS random source for tokens.

pub mod autostart;
pub mod background;
pub mod fast_drawing;
pub mod gnutls;
pub mod hwaccel;
pub mod memory;
pub mod page_crash;
pub mod random;
pub mod safe_mode;
pub mod second_launch;
pub mod session_marker;
pub mod tray;
pub mod url_handler;
pub mod webview_privacy;

use crate::profile;
use serde::Serialize;
use serde_json::Value;
use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};

/// Passed by the autostart entry: start hidden in the tray.
pub const MINIMIZED_ARG: &str = "--minimized";
/// Runs only the release checks, without a window (see [`background`]).
pub const BACKGROUND_ARG: &str = "--background";
/// Turns TV mode on for this start (bigger UI, arrow-key movement), whatever Settings › Appearance says.
pub const TV_ARG: &str = "--tv";

/// Whether this start was asked for TV mode; a restart keeps the flag (see [`restart_args`]).
pub fn tv_mode_asked<S: AsRef<std::ffi::OsStr>>(args: &[S]) -> bool {
    args.get(1..).unwrap_or_default().iter().any(|arg| arg.as_ref() == TV_ARG)
}

/// The launch arguments a restart passes on: the program and harmless flags such as
/// `--web-player`. Dropped: `--minimized` (the restart is meant to show the window),
/// `--background`, `--safe-graphics` (a one-time rescue that already turned fast drawing off;
/// kept, it would undo turning it back on), and `anix://` / `anilili://` links (the link was
/// already opened; replaying it would compete with the route the restart reopens).
pub fn restart_args(args: &[OsString]) -> Vec<OsString> {
    let dropped = |arg: &OsString| {
        let arg = arg.to_string_lossy().to_ascii_lowercase();
        arg == MINIMIZED_ARG
            || arg == BACKGROUND_ARG
            || arg == fast_drawing::SAFE_ARG
            || arg.starts_with("anix:")
            || arg.starts_with("anilili:")
    };
    args.iter()
        .enumerate()
        .filter(|(index, arg)| *index == 0 || !dropped(arg))
        .map(|(_, arg)| arg.clone())
        .collect()
}

/// Set by [`restart`]; the app's `RunEvent::Exit` handler then calls [`restart_if_asked`].
static RESTART_ASKED: AtomicBool = AtomicBool::new(false);

/// Restarts Anix like `AppHandle::restart`, but with [`restart_args`] instead of the original
/// launch arguments. Off the main thread it asks the event loop to exit, so the exit handlers
/// run first; on the GTK main thread, which must not block, it restarts directly, as Tauri does.
pub fn restart(app: &AppHandle) -> ! {
    session_marker::end_current();
    if gtk::is_initialized_main_thread() {
        app.cleanup_before_exit();
        restart_now(app);
    }
    RESTART_ASKED.store(true, Ordering::SeqCst);
    // Tauri's own restart (with the old arguments) is only the fallback when the exit request
    // fails; otherwise `restart_if_asked` restarts first and never returns.
    app.request_restart();
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}

/// Closing the terminal Anix was started from (SIGHUP), `kill` (SIGTERM) and Ctrl+C (SIGINT)
/// end Anix like Quit does, so the exit handler runs (players stopped, session marker removed).
/// A stuck app still ends: it is forced out a few seconds after the signal.
pub fn exit_on_signals(app: &AppHandle) {
    use tokio::signal::unix::{signal, SignalKind};
    const FORCE_AFTER: std::time::Duration = std::time::Duration::from_secs(5);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Under `nohup` the hangup stays ignored: watching it would replace that.
        let hup = if sighup_ignored() { None } else { Some(signal(SignalKind::hangup())) };
        let (Ok(mut hup), Ok(mut term), Ok(mut int)) =
            (hup.transpose(), signal(SignalKind::terminate()), signal(SignalKind::interrupt()))
        else {
            tracing::warn!("Quit signals could not be watched; they end Anix without its exit steps");
            return;
        };
        let name = tokio::select! {
            Some(_) = async { hup.as_mut()?.recv().await } => "SIGHUP",
            _ = term.recv() => "SIGTERM",
            _ = int.recv() => "SIGINT",
        };
        // Quit first: the log line goes to a terminal that may just have closed.
        app.exit(0);
        tracing::info!("{} received, quitting", name);
        tokio::time::sleep(FORCE_AFTER).await;
        tracing::warn!("Anix did not quit within {:?} of {}; forcing it", FORCE_AFTER, name);
        std::process::exit(1);
    });
}

/// Whether SIGHUP is ignored in this process, as `nohup` leaves it.
pub fn sighup_ignored() -> bool {
    // SAFETY: a null new action only reads the current one into `old`.
    unsafe {
        let mut old: libc::sigaction = std::mem::zeroed();
        libc::sigaction(libc::SIGHUP, std::ptr::null(), &mut old) == 0 && old.sa_sigaction == libc::SIG_IGN
    }
}

/// Called from the app's `RunEvent::Exit` handler: finishes a [`restart`].
pub fn restart_if_asked(app: &AppHandle) {
    if RESTART_ASKED.load(Ordering::SeqCst) {
        app.cleanup_before_exit();
        restart_now(app);
    }
}

/// Starts the new Anix and exits. The single-instance name is given up first: the new process
/// asks the session bus whether another Anix runs (see second_launch.rs) and must not see this one.
fn restart_now(app: &AppHandle) -> ! {
    tauri_plugin_single_instance::destroy(app);
    tauri::process::restart(&clean_env(app))
}

fn clean_env(app: &AppHandle) -> tauri::Env {
    let mut env = app.env();
    env.args_os = restart_args(&env.args_os);
    env
}

/// The `settings.json` keys this module acts on. All default to off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SystemSettings {
    /// "Keep running in the tray when the window is closed".
    pub minimize_to_tray: bool,
    /// "Start with the desktop session (minimised to tray)".
    pub start_with_desktop: bool,
    /// "Alerts while Anix is closed": `--background` is started at login.
    pub background_alerts: bool,
}

impl SystemSettings {
    pub fn from_json(json: &Value) -> Self {
        let flag = |key: &str| json.get(key).and_then(Value::as_bool).unwrap_or(false);
        Self {
            minimize_to_tray: flag("minimize_to_tray"),
            start_with_desktop: flag("start_with_desktop"),
            background_alerts: flag("background_alerts"),
        }
    }

    pub fn read() -> Self {
        crate::db::get_config_dir()
            .ok()
            .and_then(|dir| std::fs::read_to_string(dir.join("settings.json")).ok())
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .map(|json| Self::from_json(&json))
            .unwrap_or_default()
    }
}

/// True inside a Flatpak sandbox. There the autostart entry and the systemd timer would land in
/// the sandbox's own folders and never run, so both stay off (the Flatpak is a preview).
pub fn is_flatpak() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
}

/// The AppImage file this copy of Anix runs from. `$APPIMAGE` alone is not enough: a package
/// started from inside another AppImage (a terminal, an editor) inherits that app's value.
pub fn own_appimage() -> Option<std::ffi::OsString> {
    appimage_of(std::env::var_os("APPIMAGE"), std::env::var_os("APPDIR"), std::env::current_exe().ok())
}

pub fn appimage_of(
    appimage: Option<std::ffi::OsString>,
    appdir: Option<std::ffi::OsString>,
    exe: Option<std::path::PathBuf>,
) -> Option<std::ffi::OsString> {
    let appimage = appimage.filter(|p| !p.is_empty())?;
    let (Some(appdir), Some(exe)) = (appdir.filter(|d| !d.is_empty()), exe) else { return Some(appimage) };
    let appdir = std::path::PathBuf::from(appdir);
    exe.starts_with(appdir.canonicalize().unwrap_or(appdir)).then_some(appimage)
}

/// With a profile the login-session hooks stay untouched: the log line, and the notice text when
/// the settings asked for one of them. `None` without a profile.
pub fn profile_gate(profile: Option<&std::path::Path>, settings: &SystemSettings) -> Option<(String, Option<String>)> {
    let why = profile::refusal(profile)?;
    let asked = settings.start_with_desktop || settings.background_alerts;
    Some((
        format!("Session hooks are off: {}", why),
        asked.then(|| format!("Start at login and alerts while Anix is closed stay off. {}", why)),
    ))
}

/// Applies the settings: creates or removes the tray icon and writes or removes the
/// autostart entry. The entry is only written while the tray is on, since it starts hidden.
pub fn apply(app: &tauri::AppHandle, settings: SystemSettings) {
    tray::set_enabled(app, settings.minimize_to_tray);
    if let Some((why, notice)) = profile_gate(profile::active().as_deref(), &settings) {
        tracing::warn!("{}", why);
        if let Some(text) = notice {
            if let Some(state) = app.try_state::<crate::state::AppState>() {
                let pool = state.pool.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = crate::notices::push(&pool, crate::notices::SYSTEM, "Profile in use", &text, None).await;
                });
            }
        }
        return;
    }
    if is_flatpak() {
        return;
    }
    let Some(config_home) = dirs::config_dir() else {
        return;
    };
    let exec = if settings.start_with_desktop && settings.minimize_to_tray {
        autostart::current_exec_target()
    } else {
        None
    };
    if let Err(e) = autostart::set_enabled(&config_home, exec.as_deref()) {
        tracing::warn!("The autostart entry could not be updated: {}", e);
    }
    let background = settings.background_alerts.then(autostart::current_exec_target).flatten();
    if let Err(e) = background::install(&config_home, background.as_deref()) {
        tracing::warn!("Alerts while Anix is closed could not be set up: {}", e);
    }
}

/// What Settings › System shows about the tray and autostart.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DesktopStatus {
    /// An AppIndicator library is installed, so a tray icon can be created.
    pub tray_supported: bool,
    /// The session shows tray icons right now.
    pub tray_host: bool,
    pub tray_active: bool,
    pub autostart_installed: bool,
    pub autostart_path: Option<String>,
    /// What the autostart entry starts.
    pub exec_target: Option<String>,
    /// Running as a Flatpak: start-at-login and alerts while closed are not available.
    pub flatpak: bool,
}

pub fn desktop_status(app: &tauri::AppHandle) -> DesktopStatus {
    let config_home = dirs::config_dir();
    DesktopStatus {
        tray_supported: tray::indicator_library().is_some(),
        tray_host: tray::tray_host_present(),
        tray_active: app.tray_by_id(tray::TRAY_ID).is_some(),
        autostart_installed: config_home.as_deref().is_some_and(autostart::is_installed),
        autostart_path: config_home
            .as_deref()
            .map(|dir| autostart::entry_path(dir).to_string_lossy().into_owned()),
        exec_target: autostart::current_exec_target().map(|p| p.to_string_lossy().into_owned()),
        flatpak: is_flatpak(),
    }
}
