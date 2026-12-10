//! A lookup made on a worker thread must not hold that thread for long, and a name that points
//! at this machine is refused before a user proxy is asked to connect to it.

use anix_lib::clients::net_guard::addresses_within;
use std::net::SocketAddr;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Both tests use the process-wide limit on waiting lookups.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[test]
fn a_lookup_that_never_answers_is_given_up_on_and_only_a_few_may_hang_at_once() {
    let _serial = SERIAL.blocking_lock();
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

#[tokio::test]
async fn the_lookup_before_a_first_request_is_bounded_and_a_public_answer_is_remembered() {
    use anix_lib::clients::net_guard::check_target_resolved_with;
    let _serial = SERIAL.lock().await;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let url = |host: &str| url::Url::parse(&format!("http://{host}/x")).unwrap();

    // A lookup that never answers refuses the target within the budget.
    let (release, hold) = mpsc::channel::<()>();
    let started = Instant::now();
    let reason = check_target_resolved_with(&url("hangs.first.test"), Duration::from_millis(200), move || {
        let _ = hold.recv();
        Ok(Vec::new())
    })
    .await
    .unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(2), "waited {:?}", started.elapsed());
    assert!(reason.contains("did not answer"), "{}", reason);
    drop(release);

    // A public answer is looked up once per window.
    let lookups = Arc::new(AtomicUsize::new(0));
    let public: SocketAddr = "93.184.216.34:80".parse().unwrap();
    for _ in 0..3 {
        let counter = lookups.clone();
        check_target_resolved_with(&url("seg.first.test"), Duration::from_secs(5), move || {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok(vec![public])
        })
        .await
        .unwrap();
    }
    assert_eq!(lookups.load(Ordering::SeqCst), 1);

    // A private answer is refused every time, never remembered as public.
    let private: SocketAddr = "127.0.0.1:80".parse().unwrap();
    for _ in 0..2 {
        let counter = lookups.clone();
        let reason = check_target_resolved_with(&url("rebind.first.test"), Duration::from_secs(5), move || {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok(vec![private])
        })
        .await
        .unwrap_err();
        assert!(reason.contains("private network access denied"), "{}", reason);
    }
    assert_eq!(lookups.load(Ordering::SeqCst), 3);

    // A failed lookup is left to the connection and not remembered.
    assert!(check_target_resolved_with(&url("gone.first.test"), Duration::from_secs(5), || Err(std::io::Error::other("no host"))).await.is_ok());
}
