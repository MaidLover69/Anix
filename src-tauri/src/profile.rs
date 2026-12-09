//! Profiles: `--profile <dir>` (or `ANIX_PROFILE`) puts the data, config and cache folders, and
//! the home directory the app derives its other folders from, inside `<dir>`. It is applied
//! first thing in `main`, before anything reads those folders, by pointing the XDG variables and
//! `HOME` there. A profile is for tests: the app then skips its single-instance hand-off and
//! refuses everything that would reach the real login session (see [`refusal`]).

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The profile this process was actually pointed at by [`apply`]. The environment variable alone
/// is not trusted: a start that failed to apply it must not look like a profile run.
static APPLIED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Names the environment variable that selects a profile.
pub const ENV_VAR: &str = "ANIX_PROFILE";
/// A folder holding this file was made by `dev profile new` and may be deleted by `dev profile rm`.
pub const MARKER: &str = ".anix-scratch";
const FLAG: &str = "--profile";

/// The profile of this process, if any.
pub fn active() -> Option<PathBuf> {
    APPLIED.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

fn env_profile() -> Option<PathBuf> {
    std::env::var_os(ENV_VAR).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The profile named on the command line (`--profile <dir>` or `--profile=<dir>`), else the one
/// in `ANIX_PROFILE`. A `--profile` without a folder is an error: running on the real data
/// instead would defeat the point.
pub fn from_args(args: &[OsString]) -> Result<Option<PathBuf>, String> {
    let mut iter = args.get(1..).unwrap_or_default().iter();
    while let Some(arg) = iter.next() {
        if arg == FLAG {
            return match iter.next() {
                Some(dir) => Ok(Some(PathBuf::from(dir))),
                None => Err("--profile needs a folder".to_string()),
            };
        }
        if let Some(value) = arg.to_str().and_then(|a| a.strip_prefix("--profile=")) {
            return Ok(Some(PathBuf::from(value)));
        }
    }
    Ok(env_profile())
}

/// Points this process at `dir` (made if missing). Call before any thread starts: it changes
/// the environment.
pub fn apply(dir: &Path) -> io::Result<PathBuf> {
    let dir = std::path::absolute(dir)?;
    std::fs::create_dir_all(&dir)?;
    for (name, sub) in [
        ("XDG_DATA_HOME", "data"),
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_CACHE_HOME", "cache"),
        ("XDG_STATE_HOME", "state"),
        ("HOME", "home"),
    ] {
        std::env::set_var(name, dir.join(sub));
    }
    std::env::set_var(ENV_VAR, &dir);
    *APPLIED.lock().unwrap_or_else(|p| p.into_inner()) = Some(dir.clone());
    Ok(dir)
}

/// Makes `dir` a scratch profile: the folder and its marker. An existing folder must be empty
/// (or already a scratch profile), so `rm` can never delete files that were there before.
pub fn create(dir: &Path) -> Result<PathBuf, String> {
    let dir = std::path::absolute(dir).map_err(|e| e.to_string())?;
    let occupied = std::fs::read_dir(&dir).is_ok_and(|mut entries| entries.next().is_some());
    if occupied && !is_scratch(&dir) {
        return Err(format!("{} already holds files and is not a scratch profile; use an empty or new folder", dir.display()));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    std::fs::write(dir.join(MARKER), "made by `anix --cli dev profile new`\n")
        .map_err(|e| format!("{}: {}", dir.display(), e))?;
    Ok(dir)
}

/// Whether `dir` is a real folder (not a link) that carries the marker.
pub fn is_scratch(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) && dir.join(MARKER).is_file()
}

/// Deletes a scratch profile. Anything without the marker is refused.
pub fn remove(dir: &Path) -> Result<(), String> {
    if !is_scratch(dir) {
        return Err(format!("{} is not a scratch profile (no {} inside); nothing was deleted", dir.display(), MARKER));
    }
    // The marker goes last, so a failed removal still leaves a folder `rm` accepts again.
    let fail = |e: io::Error| format!("{}: {}", dir.display(), e);
    for entry in std::fs::read_dir(dir).map_err(fail)? {
        let path = entry.map_err(fail)?.path();
        if path.file_name().is_some_and(|n| n == MARKER) {
            continue;
        }
        if std::fs::symlink_metadata(&path).map_err(fail)?.is_dir() {
            std::fs::remove_dir_all(&path).map_err(fail)?;
        } else {
            std::fs::remove_file(&path).map_err(fail)?;
        }
    }
    std::fs::remove_file(dir.join(MARKER)).map_err(fail)?;
    std::fs::remove_dir(dir).map_err(fail)
}

/// Whether the app registers as the single instance. With a profile it must not: a test launch
/// would hand its arguments to the Anix the owner has open.
pub fn single_instance(profile: Option<&Path>) -> bool {
    profile.is_none()
}

/// Why the login-session hooks (systemd timer, autostart entry, `anix://` handler) are refused:
/// they live in the real user session, which a profile does not isolate.
pub fn refusal(profile: Option<&Path>) -> Option<&'static str> {
    profile.map(|_| "refused: this run uses a profile, and the release-check timer, autostart and anix:// handler belong to the real login session")
}

/// For the functions that touch the login session: an error while a profile is active.
pub fn refuse_session_change() -> io::Result<()> {
    refuse_session_change_for(active().as_deref())
}

pub fn refuse_session_change_for(profile: Option<&Path>) -> io::Result<()> {
    match refusal(profile) {
        Some(why) => Err(io::Error::new(io::ErrorKind::PermissionDenied, why)),
        None => Ok(()),
    }
}
