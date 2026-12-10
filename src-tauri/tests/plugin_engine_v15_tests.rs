//! Plugin engine limits that a hostile or careless extension can run into: the fetch cap and
//! the cost of a big selection.

mod plugin_support;

use anix_lib::web_session::SessionUse;
use plugin_support::runtime;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PROBES: &str = r#"
class Provider {
  getSettings() { return { episodeServers: [], supportsDub: false }; }
  async run(name, arg) {
    if (name === 'flood') {
      let refused = 0;
      const fire = (n) => { for (let i = 0; i < n; i++) fetch(arg + '/hold').then(() => {}, () => { refused++; }); };
      fire(30);
      await new Promise((resolve) => setTimeout(resolve, 300));
      fire(30);
      await new Promise((resolve) => setTimeout(resolve, 300));
      return refused;
    }
    const $ = LoadDoc('<html><body>' + '<i></i>'.repeat(arg) + '</body></html>');
    return $('*').length();
  }
}
"#;

#[tokio::test(flavor = "multi_thread")]
async fn requests_over_the_cap_do_not_let_later_ones_past_it() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let accepted = Arc::new(AtomicUsize::new(0));
    let (count, held) = (accepted.clone(), Arc::new(std::sync::Mutex::new(Vec::new())));
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            count.fetch_add(1, Ordering::SeqCst);
            // Never answered: the request stays in flight.
            held.lock().unwrap().push(stream);
        }
    });

    let engine = runtime("flood", PROBES);
    let refused = engine
        .call("run", &[json!("flood"), json!(base)], Duration::from_secs(10), SessionUse::Existing)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;

    assert_eq!(accepted.load(Ordering::SeqCst), 24, "no more than the cap may be in flight");
    assert_eq!(refused, json!(36));
}

#[tokio::test(flavor = "multi_thread")]
async fn selecting_every_element_of_a_big_page_is_fast() {
    let engine = runtime("big-page", PROBES);
    let started = Instant::now();
    let count = engine
        .call("run", &[json!("page"), json!(150_000)], Duration::from_secs(60), SessionUse::Existing)
        .await
        .unwrap();
    assert_eq!(count, json!(150_000 + 3));
    assert!(started.elapsed() < Duration::from_secs(5), "took {:?}", started.elapsed());
}
