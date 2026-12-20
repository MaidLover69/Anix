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

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_dub_search_is_reported_when_nothing_else_was_found() {
    use anix_lib::models::AnimeQuery;
    use anix_lib::plugins::provider::{PluginProvider, ProviderSettings};
    use anix_lib::providers::AnimeProvider;
    let source = r#"class Provider {
        getSettings() { return { episodeServers: ['a'], supportsDub: true }; }
        async search(opts) { if (opts.dub) throw new Error('blocked by a check'); return []; }
    }"#;
    let settings = ProviderSettings { episode_servers: vec!["a".into()], supports_dub: true };
    let provider = PluginProvider::new("dubonly", plugin_support::runtime("dubonly", source), settings, "1");
    let query = AnimeQuery::new(1, None, Some("Made Up Title"));
    let result = provider.get_episodes(&query).await;
    assert!(result.is_err(), "an empty list would hide the failure: {:?}", result.map(|d| d.sub.len()));
}
