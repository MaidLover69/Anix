//! Plugin engine limits that a hostile or careless extension can run into: the fetch cap and
//! the cost of a big selection.

mod plugin_support;
use anix_lib::models::AnimeQuery;
use anix_lib::error::AppError;
use anix_lib::plugins::provider::combine_searches;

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

fn verify() -> AppError {
    AppError::VerificationRequired { site: "example".into(), origin: "https://x.example".into() }
}

#[test]
fn verification_wins_when_both_searches_fail() {
    let timeout = AppError::provider("p", "timed out");
    let got = combine_searches("p", Err(timeout), Err(verify())).unwrap_err();
    assert!(matches!(got, AppError::VerificationRequired { .. }));
    let sub_first = combine_searches("p", Err(AppError::provider("p", "a")), Err(AppError::provider("p", "b"))).unwrap_err();
    assert_eq!(sub_first.reason(), AppError::provider("p", "a").reason());
    // A dub-only site's Verify prompt is not lost behind a clean empty sub side.
    assert!(combine_searches("p", Ok(None), Err(verify())).is_err());
}

#[test]
fn a_found_sub_survives_a_failed_dub_search() {
    let got = combine_searches("p", Ok(Some("s".into())), Err(verify())).unwrap();
    assert_eq!(got, (Some("s".to_string()), None));
}

#[test]
fn a_timeout_on_the_other_side_keeps_not_listed() {
    let got = combine_searches("p", Ok(None), Err(AppError::provider("p", "timed out"))).unwrap();
    assert_eq!(got, (None, None));
}

fn continuous_plugin(first: i32, last: i32) -> anix_lib::plugins::provider::PluginProvider {
    use anix_lib::plugins::provider::{PluginProvider, ProviderSettings};
    let source = format!(
        r#"class Provider {{
        getSettings() {{ return {{ episodeServers: ['a'], supportsDub: false }}; }}
        async search() {{ return [{{ id: 'show', title: 'Made Up Title' }}]; }}
        async findEpisodes() {{ const out = []; for (let n = {first}; n <= {last}; n++) out.push({{ id: 'e' + n, number: n, url: '' }}); return out; }}
    }}"#
    );
    let settings = ProviderSettings { episode_servers: vec!["a".into()], supports_dub: false };
    PluginProvider::new("cont", plugin_support::runtime("cont", &source), settings, "1")
}

async fn listed(first: i32, last: i32, total: i32) -> Vec<(f64, String)> {
    use anix_lib::providers::AnimeProvider;
    let mut query = AnimeQuery::new(1, None, Some("Made Up Title"));
    query.episodes = Some(total);
    let data = continuous_plugin(first, last).get_episodes(&query).await.unwrap();
    data.sub.into_iter().map(|e| (e.number, e.pipe_id)).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_continuous_list_shows_season_numbers_and_keeps_the_raw_id() {
    let list = listed(49, 60, 12).await;
    assert_eq!(list.first().map(|e| e.0), Some(1.0));
    assert_eq!(list.last().map(|e| e.0), Some(12.0));
    assert!(list[0].1.contains("e49"), "episode 1 must play raw 49: {}", list[0].1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_listed_number_inside_the_season_is_not_shifted_twice() {
    let list = listed(13, 25, 13).await;
    assert_eq!(list[0].0, 1.0);
    assert!(list[0].1.contains("e13"));
    assert_eq!(list.len(), 13);
}

#[tokio::test(flavor = "multi_thread")]
async fn ordinary_lists_are_left_alone() {
    assert_eq!(listed(1, 12, 12).await[0].0, 1.0);
    assert_eq!(listed(2, 12, 12).await[0].0, 2.0);
    assert_eq!(listed(1100, 1110, 1200).await[0].0, 1100.0);
}
