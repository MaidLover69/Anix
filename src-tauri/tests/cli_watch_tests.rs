//! `anix --cli` watching flow, in process: in-memory database, in-process providers and a fake
//! catalogue, `--player print` so no player starts. No network and no real settings.

mod english_ui;

use anix_lib::cli::args::{Mark, PlayerChoice};
use anix_lib::cli::out::{EXIT_FAILED, EXIT_NEEDS_VERIFY, EXIT_NOT_FOUND, EXIT_NO_EXTENSION, EXIT_NO_PLAYER};
use anix_lib::cli::watch::{
    choose_player, continue_episode, continue_target, find_in_path, history_rows, mark_decision, mark_watched, next_unwatched,
    play_episode, resume_seconds, search_titles, shell_line, watching_rows, Deps, Lookup, Plan, Title,
};
use anix_lib::db;
use anix_lib::error::AppError;
use anix_lib::models::{AnimeQuery, Category, EpisodeItem, HistoryEntry, ProviderData, SourcesResult, StreamItem};
use anix_lib::providers::languages::{LanguagePrefs, Languages};
use anix_lib::providers::manager::ProviderManager;
use anix_lib::providers::AnimeProvider;
use async_trait::async_trait;
use english_ui::english_ui;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy)]
enum Behaviour {
    Works,
    NotListed,
    NeedsCheck,
    Refused,
}

struct Site {
    name: &'static str,
    languages: Languages,
    dub: bool,
    behaviour: Behaviour,
    asked: Mutex<Vec<Category>>,
}

fn site(name: &'static str, sub: &[&str], dub: &[&str], behaviour: Behaviour) -> Arc<Site> {
    let codes = |l: &[&str]| l.iter().map(|c| c.to_string()).collect();
    Arc::new(Site {
        name,
        languages: Languages { sub: codes(sub), dub: codes(dub) },
        dub: !dub.is_empty(),
        behaviour,
        asked: Mutex::new(Vec::new()),
    })
}

#[async_trait]
impl AnimeProvider for Site {
    fn name(&self) -> &'static str {
        self.name
    }
    fn supports_dub(&self) -> bool {
        self.dub
    }
    fn languages(&self) -> Option<Languages> {
        Some(self.languages.clone())
    }
    fn verifies_streams(&self) -> bool {
        true
    }
    async fn get_episodes(&self, _query: &AnimeQuery) -> Result<ProviderData, AppError> {
        Ok(ProviderData::empty(self.name))
    }
    async fn get_sources(&self, _episode: &EpisodeItem, category: Category) -> Result<SourcesResult, AppError> {
        self.asked.lock().unwrap().push(category.clone());
        match self.behaviour {
            Behaviour::NotListed => Err(AppError::provider(self.name, "anime not found on this site")),
            Behaviour::Refused => Err(AppError::provider(self.name, "refused by the site (HTTP 403, automated access not allowed)")),
            Behaviour::NeedsCheck => Err(AppError::VerificationRequired { site: self.name.to_string(), origin: "https://x.example".into() }),
            Behaviour::Works => Ok(SourcesResult::new(vec![StreamItem::new(
                format!("https://{}.example/master.m3u8?a=1&b=2", self.name),
                "hls".to_string(),
                None,
                Some(category.as_str().to_string()),
                Some(format!("https://{}.example/", self.name)),
                true,
            )])),
        }
    }
    fn episode_by_number(&self, query: &AnimeQuery, number: f64) -> Option<EpisodeItem> {
        Some(EpisodeItem::new(format!("{}-{}", query.anilist_id, number), number, None, None, false))
    }
}

struct Catalogue(Vec<Title>);

#[async_trait]
impl Lookup for Catalogue {
    async fn search(&self, query: &str) -> Result<Vec<Title>, AppError> {
        let q = query.to_lowercase();
        Ok(self.0.iter().filter(|t| t.title.to_lowercase().contains(&q)).cloned().collect())
    }
    async fn title(&self, id: i64) -> Result<Title, AppError> {
        self.0.iter().find(|t| t.id == id).cloned().ok_or_else(|| AppError::Other("unknown id".into()))
    }
}

fn frieren() -> Title {
    Title { id: 154587, title: "Sousou no Frieren".into(), year: Some(2023), format: Some("TV".into()), episodes: Some(28), mal_id: Some(52991), released: Some(28) }
}

async fn deps(sites: &[Arc<Site>], sub: &[&str], dub: &[&str]) -> Deps {
    english_ui();
    let codes = |l: &[&str]| l.iter().map(|c| c.to_string()).collect();
    let prefs = LanguagePrefs { sub: codes(sub), dub: codes(dub), strict: true, pinned: None };
    let pool = db::init_db_in_memory().await.unwrap();
    Deps {
        state: Arc::new(anix_lib::state::AppState::new(pool.clone())),
        pool,
        lookup: Arc::new(Catalogue(vec![frieren()])),
        providers: Some(ProviderManager::with_providers_and_languages(
            sites.iter().map(|s| s.clone() as Arc<dyn AnimeProvider>).collect(),
            prefs,
        )),
    }
}

fn plan(title: Title, episode: f64) -> Plan {
    Plan { title, episode, dub: false, ext: None, player: PlayerChoice::Print, program: "mpv", search_path: None }
}

fn entry(id: i32, episode: f64, position_ms: i64, duration_ms: i64, category: &str) -> HistoryEntry {
    HistoryEntry::new(id, "Sousou no Frieren".into(), None, episode, None, "alpha".into(), category.into(), position_ms, duration_ms, db::current_unix_millis(), false)
}

#[tokio::test]
async fn print_gives_the_exact_command_for_the_asked_episode() {
    let alpha = site("alpha", &["en"], &[], Behaviour::Works);
    let deps = deps(std::slice::from_ref(&alpha), &["en"], &["en"]).await;
    let played = play_episode(&deps, &plan(frieren(), 12.0), false).await.unwrap();
    assert_eq!(played.provider, "alpha");
    assert!(!played.started, "print starts nothing");
    assert_eq!(played.program, "mpv");
    assert_eq!(played.args.last().unwrap(), "https://alpha.example/master.m3u8?a=1&b=2");
    assert!(played.args.contains(&"--referrer=https://alpha.example/".to_string()), "{:?}", played.args);
    assert!(played.args.iter().any(|a| a.starts_with("--title=") && a.contains("Sousou no Frieren")), "{:?}", played.args);
    assert_eq!(alpha.asked.lock().unwrap().clone(), vec![Category::Sub]);
}

#[tokio::test]
async fn a_dub_request_goes_to_the_dub_tier() {
    let subs = site("subs", &["en"], &[], Behaviour::Works);
    let dubs = site("dubs", &["en"], &["en"], Behaviour::Works);
    let deps = deps(&[subs.clone(), dubs.clone()], &["en"], &["en"]).await;
    let mut p = plan(frieren(), 3.0);
    p.dub = true;
    let played = play_episode(&deps, &p, false).await.unwrap();
    assert_eq!(played.provider, "dubs");
    assert!(subs.asked.lock().unwrap().is_empty(), "a sub-only site is not asked for a dub");
    assert_eq!(dubs.asked.lock().unwrap().clone(), vec![Category::Dub]);
}

#[tokio::test]
async fn a_site_that_refuses_the_request_fails_with_its_reason() {
    let deps = deps(&[site("blocked", &["en"], &[], Behaviour::Refused)], &["en"], &["en"]).await;
    let failure = play_episode(&deps, &plan(frieren(), 1.0), false).await.expect_err("a failure");
    assert_eq!(failure.code, EXIT_FAILED);
    assert!(failure.message.contains("refused by the site"), "{}", failure.message);
}

#[tokio::test]
async fn ext_limits_the_lookup_to_one_extension() {
    let a = site("alpha", &["en"], &[], Behaviour::Works);
    let b = site("beta", &["en"], &[], Behaviour::Works);
    let deps = deps(&[a.clone(), b.clone()], &["en"], &["en"]).await;
    let mut p = plan(frieren(), 1.0);
    p.ext = Some("beta".into());
    assert_eq!(play_episode(&deps, &p, false).await.unwrap().provider, "beta");
    assert!(a.asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_saved_position_becomes_start_and_a_finished_one_does_not() {
    let alpha = site("alpha", &["en"], &[], Behaviour::Works);
    let deps = deps(&[alpha], &["en"], &["en"]).await;
    anix_lib::accounts::sync::save_watch_progress(&deps.pool, &entry(154587, 5.0, 300_000, 1_400_000, "sub")).await.unwrap();
    anix_lib::accounts::sync::save_watch_progress(&deps.pool, &entry(154587, 6.0, 1_390_000, 1_400_000, "sub")).await.unwrap();
    let resumed = play_episode(&deps, &plan(frieren(), 5.0), false).await.unwrap();
    assert!(resumed.args.contains(&"--start=300.000".to_string()), "{:?}", resumed.args);
    let finished = play_episode(&deps, &plan(frieren(), 6.0), false).await.unwrap();
    assert!(!finished.args.iter().any(|a| a.starts_with("--start=")), "{:?}", finished.args);
    let fresh = play_episode(&deps, &plan(frieren(), 7.0), false).await.unwrap();
    assert!(!fresh.args.iter().any(|a| a.starts_with("--start=")));
}

#[test]
fn resume_ignores_the_first_seconds_and_the_last_five_percent() {
    assert_eq!(resume_seconds(Some((300_000, 1_400_000))), Some(300.0));
    assert_eq!(resume_seconds(Some((4_000, 1_400_000))), None);
    assert_eq!(resume_seconds(Some((1_330_000, 1_400_000))), None);
    assert_eq!(resume_seconds(Some((90_000, 0))), Some(90.0), "duration not known yet: resume anyway");
    assert_eq!(resume_seconds(None), None);
}

#[tokio::test]
async fn no_enabled_extension_is_exit_5() {
    let deps = deps(&[], &["en"], &["en"]).await;
    let failure = play_episode(&deps, &plan(frieren(), 1.0), false).await.unwrap_err();
    assert_eq!(failure.code, EXIT_NO_EXTENSION);
    assert!(failure.message.contains("No extension is enabled"), "{}", failure.message);
}

#[tokio::test]
async fn a_missing_player_is_exit_6_and_a_found_one_passes() {
    let alpha = site("alpha", &["en"], &[], Behaviour::Works);
    let deps = deps(&[alpha], &["en"], &["en"]).await;
    let empty = std::env::temp_dir().join(format!("anix-cli-watch-empty-{}", std::process::id()));
    std::fs::create_dir_all(&empty).unwrap();
    let mut p = plan(frieren(), 1.0);
    p.player = PlayerChoice::Mpv;
    p.search_path = Some(empty.clone().into_os_string());
    let failure = play_episode(&deps, &p, false).await.unwrap_err();
    assert_eq!(failure.code, EXIT_NO_PLAYER);
    assert!(failure.message.contains("mpv is not installed"), "{}", failure.message);

    use std::os::unix::fs::PermissionsExt;
    let fake = empty.join("mpv");
    std::fs::write(&fake, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(find_in_path("mpv", Some(empty.as_os_str())), Some(fake));
    assert_eq!(play_episode(&deps, &p, false).await.unwrap().program, "mpv");
    assert_eq!(find_in_path("vlc", Some(empty.as_os_str())), None);
    std::fs::remove_dir_all(&empty).unwrap();
}

#[tokio::test]
async fn a_site_that_needs_a_check_is_exit_4_with_the_message() {
    let deps = deps(&[site("guarded", &["en"], &[], Behaviour::NeedsCheck)], &["en"], &["en"]).await;
    let failure = play_episode(&deps, &plan(frieren(), 1.0), false).await.unwrap_err();
    assert_eq!(failure.code, EXIT_NEEDS_VERIFY);
    assert!(failure.message.contains("guarded needs a check in Anix"), "{}", failure.message);
    assert!(failure.message.contains("open Anix once and play from it"), "{}", failure.message);
}

#[tokio::test]
async fn a_working_site_wins_over_one_that_needs_a_check() {
    let deps = deps(
        &[site("guarded", &["en"], &[], Behaviour::NeedsCheck), site("alpha", &["en"], &[], Behaviour::Works)],
        &["en"],
        &["en"],
    )
    .await;
    assert_eq!(play_episode(&deps, &plan(frieren(), 1.0), false).await.unwrap().provider, "alpha");
}

#[tokio::test]
async fn an_episode_no_extension_has_is_exit_3() {
    let deps = deps(&[site("alpha", &["en"], &[], Behaviour::NotListed)], &["en"], &["en"]).await;
    let failure = play_episode(&deps, &plan(frieren(), 1.0), false).await.unwrap_err();
    assert_eq!(failure.code, EXIT_NOT_FOUND);
}

#[tokio::test]
async fn a_search_with_no_result_is_exit_3_and_results_come_back_in_order() {
    let deps = deps(&[], &["en"], &["en"]).await;
    let failure = search_titles(&deps, "zzzz").await.unwrap_err();
    assert_eq!(failure.code, EXIT_NOT_FOUND);
    assert!(failure.message.contains("zzzz"), "{}", failure.message);
    assert_eq!(search_titles(&deps, "frieren").await.unwrap()[0].id, 154587);
}

#[tokio::test]
async fn marking_watched_writes_the_history_row_and_leaves_settings_alone() {
    english_ui();
    let settings = db::get_config_dir().unwrap().join("settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, r#"{"external_player":"mpv","preferred_sub_languages":["en"]}"#).unwrap();
    let before = std::fs::read(&settings).unwrap();

    let alpha = site("alpha", &["en"], &[], Behaviour::Works);
    let deps = deps(&[alpha], &["en"], &["en"]).await;
    let played = play_episode(&deps, &plan(frieren(), 4.0), false).await.unwrap();
    mark_watched(&deps, &frieren(), 4.0, "sub", &played.provider).await.unwrap();

    assert_eq!(db::get_watched_episodes(&deps.pool, 154587).await.unwrap(), vec![4.0]);
    assert_eq!(std::fs::read(&settings).unwrap(), before, "the CLI never writes settings.json");
}

#[test]
fn the_mark_question_is_asked_only_on_a_terminal() {
    assert_eq!(mark_decision(Mark::Yes, false), Some(true));
    assert_eq!(mark_decision(Mark::No, true), Some(false));
    assert_eq!(mark_decision(Mark::Ask, true), None, "ask the user");
    assert_eq!(mark_decision(Mark::Ask, false), Some(false), "no terminal and no flag: leave it unmarked");
}

#[test]
fn the_player_follows_the_flag_then_the_setting_and_a_flatpak_prints() {
    assert_eq!(choose_player(None, None, false), PlayerChoice::Mpv);
    assert_eq!(choose_player(None, Some("builtin"), false), PlayerChoice::Mpv);
    assert_eq!(choose_player(None, Some("vlc"), false), PlayerChoice::Vlc);
    assert_eq!(choose_player(Some(PlayerChoice::Mpv), Some("vlc"), false), PlayerChoice::Mpv);
    assert_eq!(choose_player(None, Some("vlc"), true), PlayerChoice::Print);
    assert_eq!(choose_player(Some(PlayerChoice::Vlc), None, true), PlayerChoice::Print);
}

#[test]
fn the_episode_menu_starts_on_the_first_unwatched_one() {
    assert_eq!(next_unwatched(12, &[1.0, 2.0, 3.0]), Some(4));
    assert_eq!(next_unwatched(12, &[1.0, 3.0]), Some(2));
    assert_eq!(next_unwatched(3, &[1.0, 2.0, 3.0]), None, "everything watched");
    assert_eq!(next_unwatched(3, &[]), Some(1));
}

#[test]
fn the_printed_command_quotes_what_a_shell_would_split() {
    let line = shell_line("mpv", &["--title=Frieren: Beyond".to_string(), "--".to_string(), "https://x.example/a?b=1&c=2".to_string()]);
    assert_eq!(line, "mpv '--title=Frieren: Beyond' -- 'https://x.example/a?b=1&c=2'");
    assert_eq!(shell_line("vlc", &["it's".to_string()]), "vlc 'it'\\''s'");
}

#[tokio::test]
async fn history_watching_and_continue_read_the_database() {
    english_ui();
    let pool = db::init_db_in_memory().await.unwrap();
    anix_lib::accounts::sync::save_watch_progress(&pool, &entry(11, 3.0, 400_000, 1_400_000, "dub")).await.unwrap();
    anix_lib::accounts::sync::set_status(&pool, 12, "Another", None, None, None, "CURRENT").await.unwrap();
    anix_lib::accounts::sync::set_status(&pool, 13, "Later", None, None, None, "PLANNING").await.unwrap();

    let rows = history_rows(&pool, 20).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], 11);
    assert_eq!(rows[0]["episode"], 3.0);
    assert_eq!(rows[0]["category"], "dub");
    assert!(history_rows(&pool, 0).await.unwrap().is_empty());

    let watching = watching_rows(&pool).await.unwrap();
    assert_eq!(watching.len(), 1, "only the Watching list");
    assert_eq!(watching[0]["title"], "Another");

    let resume = continue_target(&pool).await.unwrap().unwrap();
    assert_eq!((resume.anilist_id, resume.episode_number, resume.category.as_str()), (11, 3.0, "dub"));
    assert!(continue_target(&db::init_db_in_memory().await.unwrap()).await.unwrap().is_none());
}

#[tokio::test]
async fn continue_steps_past_a_finished_episode_to_the_next_one() {
    // Arrange: episodes 4 and 5 both watched to the end; 5 is the newest.
    let pool = db::init_db_in_memory().await.unwrap();
    for ep in [4.0, 5.0] {
        anix_lib::accounts::sync::save_watch_progress(&pool, &entry(11, ep, 1_400_000, 1_400_000, "sub")).await.unwrap();
    }
    // Act
    let resume = continue_target(&pool).await.unwrap().unwrap();
    // Assert: the entry itself is the finished 5, so continuing plays 6.
    assert_eq!(resume.episode_number, 5.0);
    assert_eq!(continue_episode(&resume, None), Some(6));
    assert_eq!(continue_episode(&resume, Some(6)), Some(6));
    assert_eq!(continue_episode(&resume, Some(5)), None, "nothing newer has aired");
    // An unfinished episode is resumed as it is, whatever the count says.
    let half = entry(11, 5.0, 400_000, 1_400_000, "sub");
    assert_eq!(continue_episode(&half, Some(5)), Some(5));
}

/// A site that lists a season continuing the earlier numbering, shown with season numbers.
struct Renumbered {
    asked: Mutex<Vec<EpisodeItem>>,
    /// The dub's offset, when it has a list of its own (the sub's is 48).
    dub_offset: Option<i32>,
}

#[async_trait]
impl AnimeProvider for Renumbered {
    fn name(&self) -> &'static str {
        "renumbered"
    }
    fn verifies_streams(&self) -> bool {
        true
    }
    async fn get_episodes(&self, _query: &AnimeQuery) -> Result<ProviderData, AppError> {
        let sub = (1..=12)
            .map(|n| {
                let mut ep = EpisodeItem::new(format!("{{\"number\":{}}}", 48 + n), f64::from(n), None, None, false);
                ep.raw_number = Some(f64::from(48 + n));
                ep
            })
            .collect();
        let dub = self
            .dub_offset
            .map(|offset| {
                (1..=12)
                    .map(|n| {
                        let mut ep = EpisodeItem::new(format!("{{\"number\":{}}}", offset + n), f64::from(n), None, None, false);
                        ep.raw_number = Some(f64::from(offset + n));
                        ep
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(ProviderData { name: "renumbered".into(), sub, dub })
    }
    async fn get_sources(&self, episode: &EpisodeItem, category: Category) -> Result<SourcesResult, AppError> {
        self.asked.lock().unwrap().push(episode.clone());
        Ok(SourcesResult::new(vec![StreamItem::new(
            "https://renumbered.example/master.m3u8".to_string(),
            "hls".to_string(),
            None,
            Some(category.as_str().to_string()),
            None,
            true,
        )]))
    }
}

#[tokio::test]
async fn a_site_number_saved_before_renumbering_plays_this_seasons_episode() {
    english_ui();
    let provider = Arc::new(Renumbered { asked: Mutex::new(Vec::new()), dub_offset: None });
    let pool = db::init_db_in_memory().await.unwrap();
    let title = Title { released: Some(12), episodes: Some(12), ..frieren() };
    let deps = Deps {
        state: Arc::new(anix_lib::state::AppState::new(pool.clone())),
        pool,
        lookup: Arc::new(Catalogue(vec![title.clone()])),
        providers: Some(ProviderManager::with_providers_and_hints(
            vec![provider.clone() as Arc<dyn AnimeProvider>],
            Arc::new(|_| {
                Box::pin(async {
                    Ok(anix_lib::clients::anilist::MediaHint {
                        id_mal: None,
                        titles: vec!["Sousou no Frieren".into()],
                        english: None,
                        year: None,
                        episodes: Some(12),
                        format: None,
                    })
                })
            }),
        )),
    };
    // 1.5.0 saved 50 for the season's second episode; it used to fail with "not aired".
    let played = play_episode(&deps, &plan(title.clone(), 50.0), false).await.unwrap();
    assert_eq!(played.provider, "renumbered");
    assert_eq!(provider.asked.lock().unwrap()[0].number, 2.0);
    // Continue steps past a finished raw number to the next season episode, not to "no newer".
    let mut done = entry(title.id as i32, 50.0, 1_400_000, 1_400_000, "sub");
    done.episode_number = anix_lib::cli::watch::season_number(deps.manager(), &title, 50.0, false).await;
    assert_eq!(continue_episode(&done, title.last_episode()), Some(3));
}

async fn renumbered_deps(provider: &Arc<Renumbered>, title: &Title) -> Deps {
    english_ui();
    let pool = db::init_db_in_memory().await.unwrap();
    Deps {
        state: Arc::new(anix_lib::state::AppState::new(pool.clone())),
        pool,
        lookup: Arc::new(Catalogue(vec![title.clone()])),
        providers: Some(ProviderManager::with_providers_and_hints(
            vec![provider.clone() as Arc<dyn AnimeProvider>],
            Arc::new(|_| {
                Box::pin(async {
                    Ok(anix_lib::clients::anilist::MediaHint {
                        id_mal: None,
                        titles: vec!["Sousou no Frieren".into()],
                        english: None,
                        year: None,
                        episodes: Some(12),
                        format: None,
                    })
                })
            }),
        )),
    }
}

#[tokio::test]
async fn a_position_saved_under_the_site_number_still_resumes() {
    let provider = Arc::new(Renumbered { asked: Mutex::new(Vec::new()), dub_offset: None });
    let title = Title { released: Some(12), episodes: Some(12), ..frieren() };
    let deps = renumbered_deps(&provider, &title).await;
    // Half of episode 50 (a site number) was watched with an older version.
    let half = entry(title.id as i32, 50.0, 600_000, 1_400_000, "sub");
    db::update_watch_progress(&deps.pool, &half).await.unwrap();
    // Playing it by its old number, and by the season number (what Continue passes on).
    let by_old = play_episode(&deps, &plan(title.clone(), 50.0), false).await.unwrap();
    assert_eq!(by_old.start_seconds, Some(600.0));
    let by_season = play_episode(&deps, &plan(title.clone(), 2.0), false).await.unwrap();
    assert_eq!(by_season.start_seconds, Some(600.0));
}

#[tokio::test]
async fn a_dub_site_number_maps_with_the_dubs_own_offset() {
    let provider = Arc::new(Renumbered { asked: Mutex::new(Vec::new()), dub_offset: Some(49) });
    let title = Title { released: Some(12), episodes: Some(12), ..frieren() };
    let deps = renumbered_deps(&provider, &title).await;
    assert_eq!(anix_lib::cli::watch::season_number(deps.manager(), &title, 50.0, true).await, 1.0);
    assert_eq!(anix_lib::cli::watch::season_number(deps.manager(), &title, 50.0, false).await, 2.0);
}
