//! When idle memory is handed back to the system.

use anix_lib::system::memory::{trim_due, trim_now};
use std::time::Duration;

fn secs(n: u64) -> Option<Duration> {
    Some(Duration::from_secs(n))
}

#[test]
fn never_trims_before_the_first_lookup() {
    assert!(!trim_due(None));
}

#[test]
fn waits_while_lookups_are_still_recent() {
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
fn trimming_is_safe_after_a_thread_freed_memory() {
    // Fills and frees a thread's arena, then trims; where the C library cannot trim it says so.
    std::thread::spawn(|| {
        let blocks: Vec<Vec<u8>> = (0..4096).map(|_| vec![1u8; 4096]).collect();
        drop(blocks);
    })
    .join()
    .unwrap();
    let trimmed = trim_now();
    if !cfg!(all(target_os = "linux", target_env = "gnu")) {
        assert!(!trimmed);
    }
}
