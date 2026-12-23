//! When idle memory is handed back to the system.

use anix_lib::plugins::engine::{since_last_activity, EngineLimits, EngineSpec, PluginRuntime};
use anix_lib::system::memory::{trim_due, trim_now};
use anix_lib::web_session::{app_session, SessionUse};
use std::sync::Arc;
use std::time::Duration;

fn secs(n: u64) -> Option<Duration> {
    Some(Duration::from_secs(n))
}

#[test]
fn never_trims_before_the_first_plugin_call() {
    assert!(!trim_due(None));
}

#[test]
fn waits_while_plugin_calls_are_still_recent() {
    assert!(!trim_due(secs(0)));
    assert!(!trim_due(secs(5)));
}

#[test]
fn trims_once_in_each_quiet_period() {
    // Checks run 5 s apart, so exactly one of them lands in [6 s, 11 s).
    assert!(trim_due(secs(6)));
    assert!(trim_due(secs(10)));
    assert!(!trim_due(secs(11)));
    assert!(!trim_due(secs(600)));
}

#[test]
fn two_quiet_spells_trim_twice() {
    // Activity at second 0 and at second 100; a check every 5 s, off the activity's beat.
    let activity = [0u64, 100];
    let trims = (3..220u64)
        .step_by(5)
        .filter(|&now| {
            let last = activity.iter().copied().filter(|&at| at <= now).max();
            trim_due(last.map(|at| Duration::from_secs(now - at)))
        })
        .count();
    assert_eq!(trims, 2);
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn trimming_gives_back_what_a_thread_freed() {
    fn resident_mb() -> u64 {
        let pages: u64 = std::fs::read_to_string("/proc/self/statm").unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
        pages * 4096 / (1024 * 1024)
    }
    let (before, after) = std::thread::spawn(|| {
        // 16 MB in small blocks of this thread's arena; the last one stays, so the freed space
        // below it is not returned by the allocator by itself.
        let mut blocks: Vec<Vec<u8>> = (0..4096).map(|_| vec![1u8; 4096]).collect();
        let keep = blocks.pop().unwrap();
        drop(blocks);
        let before = resident_mb();
        assert!(trim_now(), "something was released");
        let after = resident_mb();
        drop(keep);
        (before, after)
    })
    .join()
    .unwrap();
    assert!(before >= after + 8, "resident memory went from {} MB to {} MB", before, after);
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
#[test]
fn trimming_does_nothing_without_glibc() {
    assert!(!trim_now());
}

/// The only test here that runs a plugin: the running-calls count is shared by the process.
#[tokio::test(flavor = "multi_thread")]
async fn never_trims_while_a_call_is_running() {
    let runtime = Arc::new(PluginRuntime::new(EngineSpec {
        id: "hanging".into(),
        source: "class Provider { hang() { return new Promise(() => {}); } }".into(),
        typescript: false,
        preferences: Default::default(),
        limits: EngineLimits::default(),
        session: app_session(),
        allow_private_network: false,
        log: None,
    }));
    runtime.engine().unwrap();
    let call = tokio::spawn({
        let runtime = runtime.clone();
        async move { runtime.call("hang", &[], Duration::from_secs(8), SessionUse::Existing).await }
    });
    // Past the quiet time that would trim if only the call's start counted.
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert_eq!(since_last_activity(), Some(Duration::ZERO));
    assert!(!trim_due(since_last_activity()));
    assert!(call.await.unwrap().is_err(), "it timed out");
    assert!(since_last_activity().unwrap() > Duration::ZERO, "the count is back to zero");
}
