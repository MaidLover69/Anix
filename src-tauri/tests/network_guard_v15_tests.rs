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

    // A burst of ordinary lookups queues for a slot instead of being refused.
    let burst: Vec<_> = (0..40)
        .map(|_| {
            std::thread::spawn(move || {
                addresses_within(Duration::from_secs(2), move || {
                    std::thread::sleep(Duration::from_millis(20));
                    Ok(vec![addr])
                })
            })
        })
        .collect();
    for lookup in burst {
        assert_eq!(lookup.join().unwrap().unwrap(), vec![addr], "an ordinary lookup in a burst was refused");
    }

    // Hung lookups fill the slots: a new one waits out its budget, not longer, and is refused as busy.
    let mut releases = Vec::new();
    for _ in 0..8 {
        let (release, hold) = mpsc::channel::<()>();
        releases.push(release);
        let _ = addresses_within(Duration::from_millis(20), move || {
            let _ = hold.recv();
            Ok(Vec::new())
        });
    }
    let started = Instant::now();
    let reason = addresses_within(Duration::from_millis(200), move || Ok(vec![addr])).unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(1), "waited {:?}", started.elapsed());
    assert!(reason.contains("busy"), "{}", reason);
    // A slot that frees up within the budget is taken.
    let first = releases.remove(0);
    let waiter = std::thread::spawn(move || addresses_within(Duration::from_secs(2), move || Ok(vec![addr])));
    std::thread::sleep(Duration::from_millis(50));
    drop(first);
    assert_eq!(waiter.join().unwrap().unwrap(), vec![addr]);
    drop(releases);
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
