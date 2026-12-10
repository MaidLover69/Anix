//! A lookup made on a worker thread must not hold that thread for long, and a name that points
//! at this machine is refused before a user proxy is asked to connect to it.

use anix_lib::clients::net_guard::addresses_within;
use std::net::SocketAddr;
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[test]
fn a_lookup_that_never_answers_is_given_up_on_and_only_a_few_may_hang_at_once() {
    let (release, hold) = mpsc::channel::<()>();
    let started = Instant::now();
    let reason = addresses_within(Duration::from_millis(100), move || {
        let _ = hold.recv();
        Ok(Vec::new())
    })
    .unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(2), "waited {:?}", started.elapsed());
    assert!(reason.contains("did not answer"), "{}", reason);
    drop(release);

    let addr: SocketAddr = "93.184.216.34:80".parse().unwrap();
    assert_eq!(addresses_within(Duration::from_secs(5), move || Ok(vec![addr])).unwrap(), vec![addr]);
    // A lookup that fails is left to the connection that follows.
    let failed = addresses_within(Duration::from_secs(5), || Err(std::io::Error::other("no such host")));
    assert_eq!(failed.unwrap(), Vec::<SocketAddr>::new());

    // Only a few lookups may hang at once; past that a lookup fails without waiting at all.
    let mut releases = Vec::new();
    let mut busy = None;
    for _ in 0..64 {
        let (release, hold) = mpsc::channel::<()>();
        releases.push(release);
        let started = Instant::now();
        let outcome = addresses_within(Duration::from_millis(20), move || {
            let _ = hold.recv();
            Ok(Vec::new())
        });
        if started.elapsed() < Duration::from_millis(15) {
            busy = Some(outcome.unwrap_err());
            break;
        }
    }
    let reason = busy.expect("a lookup past the limit must fail at once");
    assert!(reason.contains("busy"), "{}", reason);
    assert!(releases.len() <= 16, "{} lookups were let hang", releases.len());
}
