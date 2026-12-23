//! Plugin engine limits that a hostile or careless extension can run into (the fetch cap, the
//! cost of a big selection), search error ordering, and renumbering of continuous episode lists.

mod plugin_support;
use anix_lib::models::AnimeQuery;
use anix_lib::error::AppError;
use anix_lib::plugins::provider::combine_searches;
use anix_lib::release_check::Walk;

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

/// A plugin with separate sub and dub series, each listing its own numbers, titled `Episode <n>`
/// for the odd ones and by name for the even ones.
fn two_series_plugin(sub: (i32, i32), dub: (i32, i32)) -> anix_lib::plugins::provider::PluginProvider {
    use anix_lib::plugins::provider::{PluginProvider, ProviderSettings};
    let source = format!(
        r#"class Provider {{
        getSettings() {{ return {{ episodeServers: ['a'], supportsDub: true }}; }}
        async search(opts) {{ return [{{ id: opts.dub ? 'dubshow' : 'subshow', title: 'Made Up Title', subOrDub: opts.dub ? 'dub' : 'sub' }}]; }}
        async findEpisodes(id) {{
          const [a, b] = id === 'dubshow' ? [{}, {}] : [{}, {}];
          const out = [];
          for (let n = a; n <= b; n++) out.push({{ id: id + n, number: n, title: n % 2 ? 'Episode ' + n : 'Named ' + n, url: '' }});
          return out;
        }}
    }}"#,
        dub.0, dub.1, sub.0, sub.1
    );
    let settings = ProviderSettings { episode_servers: vec!["a".into()], supports_dub: true };
    PluginProvider::new("two", plugin_support::runtime("two", &source), settings, "1")
}

fn raw_number(pipe_id: &str) -> f64 {
    serde_json::from_str::<serde_json::Value>(pipe_id).unwrap()["number"].as_f64().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shorter_dub_follows_the_sub_offset_and_default_titles_are_dropped() {
    use anix_lib::providers::AnimeProvider;
    let mut query = AnimeQuery::new(1, None, Some("Made Up Title"));
    query.episodes = Some(12);
    let data = two_series_plugin((49, 60), (49, 58)).get_episodes(&query).await.unwrap();
    let numbers = |l: &[anix_lib::models::EpisodeItem]| l.iter().map(|e| e.number).collect::<Vec<_>>();
    assert_eq!(numbers(&data.sub), (1..=12).map(f64::from).collect::<Vec<_>>());
    assert_eq!(numbers(&data.dub), (1..=10).map(f64::from).collect::<Vec<_>>());
    assert_eq!(raw_number(&data.dub[0].pipe_id), 49.0);
    // "Episode 49" named the raw number: dropped. A real name stays.
    assert_eq!(data.dub[0].title, None);
    assert_eq!(data.dub[1].title.as_deref(), Some("Named 50"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_list_holding_the_previous_finale_is_not_shifted() {
    use anix_lib::providers::AnimeProvider;
    let mut query = AnimeQuery::new(1, None, Some("Made Up Title"));
    query.episodes = Some(12);
    let data = two_series_plugin((48, 60), (48, 60)).get_episodes(&query).await.unwrap();
    assert_eq!(data.sub[0].number, 48.0);
}

/// Wraps a plugin provider and keeps the episode the manager asked sources for.
struct Recording {
    inner: anix_lib::plugins::provider::PluginProvider,
    asked: std::sync::Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl anix_lib::providers::AnimeProvider for Recording {
    fn name(&self) -> &'static str {
        "two"
    }
    fn supports_dub(&self) -> bool {
        true
    }
    async fn get_episodes(&self, query: &AnimeQuery) -> Result<anix_lib::models::ProviderData, AppError> {
        self.inner.get_episodes(query).await
    }
    async fn get_sources(
        &self,
        episode: &anix_lib::models::EpisodeItem,
        _category: anix_lib::models::Category,
    ) -> Result<anix_lib::models::SourcesResult, AppError> {
        self.asked.lock().unwrap().push(episode.pipe_id.clone());
        Err(AppError::provider("two", "stop here"))
    }
}

fn hints_with(episodes: i32) -> anix_lib::providers::manager::HintSource {
    Arc::new(move |_| {
        Box::pin(async move {
            Ok(anix_lib::clients::anilist::MediaHint {
                id_mal: None,
                titles: vec!["Made Up Title".into()],
                english: None,
                year: None,
                episodes: Some(episodes),
                format: None,
            })
        })
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_manager_asks_for_the_raw_episode_without_shifting_again() {
    use anix_lib::providers::manager::ProviderManager;
    use anix_lib::providers::AnimeProvider;
    for (first, last, total, picked) in [(49, 60, 12, 1), (13, 25, 13, 1), (49, 60, 12, 12)] {
        let provider = Arc::new(Recording { inner: continuous_plugin(first, last), asked: Default::default() });
        let manager = ProviderManager::with_providers_and_hints(
            vec![provider.clone() as Arc<dyn AnimeProvider>],
            hints_with(total),
        );
        // The browser's listing shows season numbers.
        let listing = manager.get_all_episodes(5, None, Some("Made Up Title".into())).await.unwrap();
        assert_eq!(listing[0].sub.first().map(|e| e.number), Some(1.0));
        assert_eq!(listing[0].sub.last().map(|e| e.number), Some(f64::from(total)));
        // Asking for a season number reaches the site's own number, once.
        let _ = manager
            .get_sources_for_episode(5, None, f64::from(picked), "sub", Some("Made Up Title".into()), None)
            .await;
        let asked = provider.asked.lock().unwrap().clone();
        assert_eq!(asked.len(), 1, "{asked:?}");
        let expected = f64::from(first + picked - 1);
        assert_eq!(raw_number(&asked[0]), expected);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_release_check_sees_season_numbers_of_a_continuous_list() {
    use anix_lib::models::Category;
    use anix_lib::providers::languages::LanguagePrefs;
    use anix_lib::providers::AnimeProvider;
    let mut query = AnimeQuery::new(1, None, Some("Made Up Title"));
    query.episodes = Some(12);
    let providers: Vec<Arc<dyn AnimeProvider>> = vec![Arc::new(continuous_plugin(49, 60))];
    let prefs = LanguagePrefs { sub: vec![], dub: vec![], strict: false, pinned: None };
    let mut listings = vec![None; 1];
    let found = anix_lib::release_check::find_first(&providers, &query, 12, &Category::Sub, &prefs, &mut listings, Walk::default()).await.0;
    assert!(found.is_some());
    let raw = anix_lib::release_check::find_first(&providers, &query, 60, &Category::Sub, &prefs, &mut listings, Walk::default()).await.0;
    assert!(raw.is_none(), "the site's own number must not be listed as a season episode");
}

#[test]
fn a_failed_sub_with_a_found_dub_keeps_the_dub() {
    let got = combine_searches("p", Err(AppError::provider("p", "timed out")), Ok(Some("d".into()))).unwrap();
    assert_eq!(got, (None, Some("d".to_string())));
}

#[tokio::test(flavor = "multi_thread")]
async fn each_list_outside_the_deciding_range_uses_its_own_offset() {
    use anix_lib::providers::AnimeProvider;
    let mut query = AnimeQuery::new(1, None, Some("Made Up Title"));
    query.episodes = Some(12);
    // Sub 49..60 decides; the dub 50..61 is not inside it, so it works out offset 49 itself.
    let data = two_series_plugin((49, 60), (50, 61)).get_episodes(&query).await.unwrap();
    assert_eq!(data.sub.first().map(|e| e.number), Some(1.0));
    assert_eq!(data.sub.last().map(|e| e.number), Some(12.0));
    assert_eq!(data.dub.first().map(|e| e.number), Some(1.0));
    assert_eq!(raw_number(&data.dub[0].pipe_id), 50.0);
    assert_eq!(data.dub[0].raw_number, Some(50.0));
    // No sub offset (ordinary 1..12): the dub decides on its own.
    let data = two_series_plugin((1, 12), (49, 60)).get_episodes(&query).await.unwrap();
    assert_eq!(data.sub.first().map(|e| e.number), Some(1.0));
    assert_eq!(data.dub.first().map(|e| e.number), Some(1.0));
    assert_eq!(raw_number(&data.dub[0].pipe_id), 49.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn episode_titles_naming_the_raw_number_are_dropped_in_any_case() {
    use anix_lib::providers::AnimeProvider;
    let source = r#"class Provider {
        getSettings() { return { episodeServers: ['a'], supportsDub: false }; }
        async search() { return [{ id: 's', title: 'Made Up Title' }]; }
        async findEpisodes() {
          const t = ['episode 49', 'Episode 050', 'EPISODE 51', 'Finale', 'Episode 99', 'Ep 54', 'Episode 55', 'x', 'y', 'z', 'w', 'v'];
          return t.map((title, i) => ({ id: 'e' + i, number: 49 + i, title, url: '' }));
        }
    }"#;
    let settings = anix_lib::plugins::provider::ProviderSettings { episode_servers: vec!["a".into()], supports_dub: false };
    let provider = anix_lib::plugins::provider::PluginProvider::new("t", plugin_support::runtime("t", source), settings, "1");
    let mut query = AnimeQuery::new(1, None, Some("Made Up Title"));
    query.episodes = Some(12);
    let sub = provider.get_episodes(&query).await.unwrap().sub;
    let titles: Vec<_> = sub.iter().take(7).map(|e| e.title.as_deref()).collect();
    assert_eq!(titles, [None, None, None, Some("Finale"), Some("Episode 99"), Some("Ep 54"), None]);
}

/// A stub that only answers sources, listing the numbers it is given as a plain site list.
struct Raw(Vec<f64>, std::sync::Mutex<Vec<String>>);

#[async_trait::async_trait]
impl anix_lib::providers::AnimeProvider for Raw {
    fn name(&self) -> &'static str {
        "raw"
    }
    async fn get_episodes(&self, _q: &AnimeQuery) -> Result<anix_lib::models::ProviderData, AppError> {
        let list = self
            .0
            .iter()
            .enumerate()
            .map(|(i, raw)| {
                // As the plugin makes them: season numbers, the site's own number in the id.
                let id = serde_json::json!({ "id": format!("e{raw}"), "number": raw }).to_string();
                let mut ep = anix_lib::models::EpisodeItem::new(id, (i + 1) as f64, None, None, false);
                ep.raw_number = Some(*raw);
                ep
            })
            .collect();
        Ok(anix_lib::models::ProviderData { name: "raw".into(), sub: list, dub: vec![] })
    }
    async fn get_sources(
        &self,
        episode: &anix_lib::models::EpisodeItem,
        _c: anix_lib::models::Category,
    ) -> Result<anix_lib::models::SourcesResult, AppError> {
        self.1.lock().unwrap().push(episode.pipe_id.clone());
        Err(AppError::provider("raw", "stop here"))
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_number_saved_before_renumbering_still_plays_its_own_episode() {
    use anix_lib::providers::manager::ProviderManager;
    use anix_lib::providers::AnimeProvider;
    let provider = Arc::new(Raw((49..=60).map(f64::from).collect(), Default::default()));
    let manager = ProviderManager::with_providers_and_hints(vec![provider.clone() as Arc<dyn AnimeProvider>], hints_with(12));
    // 50 is no season number of the list 1..12 here: it is the site's own, saved by 1.5.0.
    let _ = manager.get_sources_for_episode(5, None, 50.0, "sub", Some("Made Up Title".into()), None).await;
    // 2 is a season number and wins over any raw match.
    let _ = manager.get_sources_for_episode(5, None, 2.0, "sub", Some("Made Up Title".into()), None).await;
    let asked = provider.1.lock().unwrap().clone();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert_eq!(raw_number(&asked[0]), 50.0);
    assert_eq!(raw_number(&asked[1]), 50.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_season_number_wins_over_an_overlapping_site_number() {
    use anix_lib::providers::manager::ProviderManager;
    use anix_lib::providers::AnimeProvider;
    // Site numbers 3..14 for a 12-episode season: season 5 is raw 7, although raw 5 exists too.
    let provider = Arc::new(Recording { inner: continuous_plugin(3, 14), asked: Default::default() });
    let manager = ProviderManager::with_providers_and_hints(vec![provider.clone() as Arc<dyn AnimeProvider>], hints_with(12));
    let _ = manager.get_sources_for_episode(5, None, 5.0, "sub", Some("Made Up Title".into()), None).await;
    let asked = provider.asked.lock().unwrap().clone();
    assert_eq!(raw_number(&asked[0]), 7.0);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_manager_keeps_listings_apart_when_the_episode_count_changes() {
    use anix_lib::providers::manager::{HintSource, ProviderManager};
    use anix_lib::providers::AnimeProvider;
    // The first catalogue answer fails (no count, so a raw list); the second has the count.
    // Failures are not cached, so the same anime is asked again and must not reuse the raw list.
    let calls = Arc::new(AtomicUsize::new(0));
    let hints: HintSource = {
        let calls = calls.clone();
        Arc::new(move |_| {
            let first = calls.fetch_add(1, Ordering::SeqCst) == 0;
            Box::pin(async move {
                if first {
                    return Err(AppError::Network("down".into()));
                }
                Ok(anix_lib::clients::anilist::MediaHint {
                    id_mal: None,
                    titles: vec!["Made Up Title".into()],
                    english: None,
                    year: None,
                    episodes: Some(12),
                    format: None,
                })
            })
        })
    };
    let provider = Arc::new(Recording { inner: continuous_plugin(49, 60), asked: Default::default() });
    let manager = ProviderManager::with_providers_and_hints(vec![provider as Arc<dyn AnimeProvider>], hints);
    let first = manager.get_all_episodes(5, None, Some("Made Up Title".into())).await.unwrap();
    assert_eq!(first[0].sub.first().map(|e| e.number), Some(49.0), "no count: the site's own numbers");
    let second = manager.get_all_episodes(5, None, Some("Made Up Title".into())).await.unwrap();
    assert_eq!(second[0].sub.first().map(|e| e.number), Some(1.0), "with the count: season numbers");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_season_number_missing_from_a_partial_dub_is_not_listed_not_another_episode() {
    use anix_lib::providers::manager::ProviderManager;
    use anix_lib::providers::AnimeProvider;
    // Season of 24 listed as 13..36; the dub only has 13..20 (dub 1..8 after the same offset).
    let provider = Arc::new(Recording { inner: two_series_plugin((13, 36), (13, 20)), asked: Default::default() });
    let manager = ProviderManager::with_providers_and_hints(vec![provider.clone() as Arc<dyn AnimeProvider>], hints_with(24));
    let result = manager.get_sources_for_episode(5, None, 13.0, "dub", Some("Made Up Title".into()), None).await;
    assert!(result.is_err());
    assert!(provider.asked.lock().unwrap().is_empty(), "dub 13 must not play the dub's first episode");
    // Dub 2 does exist and plays the site's 14.
    let _ = manager.get_sources_for_episode(5, None, 2.0, "dub", Some("Made Up Title".into()), None).await;
    let asked = provider.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(raw_number(&asked[0]), 14.0);
}
