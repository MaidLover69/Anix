//! Gives memory the app no longer needs back to the system. Each extension runs in a thread of its
//! own, and glibc keeps the pages a thread freed in that thread's arena until it is asked to trim
//! them, so one lookup on a long show left the process tens of megabytes larger for the whole run.

use std::time::Duration;

/// How often the idle check looks at the last lookup.
const TICK: Duration = Duration::from_secs(5);
/// How long lookups must have been quiet before memory is trimmed (so a burst is not interrupted).
const QUIET_FOR: Duration = Duration::from_secs(6);

/// True on the one check that falls in the first `TICK` after lookups have been quiet for `QUIET_FOR`,
/// so each quiet period trims once. `None` (no lookup yet) never trims.
pub fn trim_due(since_last_lookup: Option<Duration>) -> bool {
    since_last_lookup.is_some_and(|since| since >= QUIET_FOR && since < QUIET_FOR + TICK)
}

/// Returns freed heap pages of every thread to the system. False where the C library cannot do it.
pub fn trim_now() -> bool {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // SAFETY: malloc_trim only releases free memory and may be called from any thread.
        unsafe { libc::malloc_trim(0) != 0 }
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    {
        false
    }
}

/// Trims in the background whenever extension lookups have gone quiet.
pub fn start_idle_trim() {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(TICK).await;
            if trim_due(crate::providers::manager::since_last_lookup()) {
                let _ = tokio::task::spawn_blocking(trim_now).await;
            }
        }
    });
}
