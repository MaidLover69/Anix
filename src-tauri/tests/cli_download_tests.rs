//! `anix --cli d` and `downloads`: the rows the command line queues and runs, who owns them, and
//! how the app's queue treats them. In-memory database, a temp download folder, an in-process
//! extension and a server on 127.0.0.1; no real data and no outside network.

mod english_ui;

use anix_lib::cli::args::DownloadsCmd;
use anix_lib::cli::download::{manage, numbered, queue_episodes, row_line, standing, Standing};
use anix_lib::cli::out::{Out, EXIT_FAILED, EXIT_NOT_FOUND, EXIT_OK};
use anix_lib::cli::watch::{Deps, Title};
use anix_lib::db;
use anix_lib::downloads;
use anix_lib::error::AppError;
use anix_lib::models::{AnimeQuery, Category, DownloadRecord, EpisodeItem, ProviderData, SourcesResult, StreamItem};
use anix_lib::providers::manager::ProviderManager;
use anix_lib::providers::AnimeProvider;
use async_trait::async_trait;
use english_ui::english_ui;
use sqlx::SqlitePool;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::watch;

const FINISH_WITHIN: Duration = Duration::from_secs(60);
const JSON: Out = Out { json: true };

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("anix-cli-dl-test-{}-{}", std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Another command-line run: it holds an owner lock file for as long as it lives.
struct Rival(downloads::OwnerLock);

impl Rival {
    fn start() -> Self {
        scratch_data();
        Self(downloads::OwnerLock::acquire().expect("the lock is taken"))
    }
    fn owner(&self) -> String {
        self.0.token().to_string()
    }
}

/// A well-formed owner token whose lock nobody holds: its run is gone.
const DEAD_OWNER: &str = "ffffffffffffffffffffffffffffffff";
/// The token of "this run" in tests that only look at rows (no lock needed).
const MINE: &str = "0123456789abcdef0123456789abcdef";

/// The data folder (where owner locks live) is a scratch one, never the real one.
fn scratch_data() {
    english_ui();
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let dir = std::env::temp_dir().join(format!("anix-cli-dl-data-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("scratch data folder");
        std::env::set_var("XDG_DATA_HOME", &dir);
    });
}

fn frieren() -> Title {
    Title { id: 154587, title: "Sousou no Frieren".into(), year: None, format: None, episodes: Some(28), mal_id: None, released: Some(28) }
}

async fn deps() -> Deps {
    scratch_data();
    let pool = db::init_db_in_memory().await.unwrap();
    struct Nothing;
    #[async_trait]
    impl anix_lib::cli::watch::Lookup for Nothing {
        async fn search(&self, _q: &str) -> Result<Vec<Title>, AppError> {
            Ok(vec![])
        }
        async fn title(&self, _id: i64) -> Result<Title, AppError> {
            Err(AppError::Other("none".into()))
        }
    }
    Deps { state: Arc::new(anix_lib::state::AppState::new(pool.clone())), pool, lookup: Arc::new(Nothing), providers: None }
}

async fn pool() -> SqlitePool {
    scratch_data();
    db::init_db_in_memory().await.unwrap()
}

fn plain(id: &str, episode: f64) -> DownloadRecord {
    DownloadRecord {
        id: id.into(),
        anilist_id: 1,
        episode_num: episode,
        series_title: "Test Show".into(),
        provider: "auto".into(),
        category: "sub".into(),
        quality: "720p".into(),
        status: db::STATUS_QUEUED.into(),
        ..Default::default()
    }
}

async fn status(pool: &SqlitePool, id: &str) -> String {
    db::get_download_by_id(pool, id).await.unwrap().unwrap().status
}

async fn owner_of(pool: &SqlitePool, id: &str) -> Option<String> {
    db::list_download_owners(pool).await.unwrap().into_iter().find(|(i, _)| i == id).map(|(_, o)| o)
}

// ---------------------------------------------------------------------------------------
// Queueing
// ---------------------------------------------------------------------------------------

#[tokio::test]
async fn queueing_adds_owned_rows_like_the_apps_dialog_and_skips_what_is_already_there() {
    let pool = pool().await;
    let owner = MINE.to_string();
    db::create_download(&pool, &DownloadRecord { anilist_id: 154587, episode_num: 2.0, category: "sub".into(), ..plain("have", 2.0) }).await.unwrap();
    db::create_download(&pool, &DownloadRecord { anilist_id: 154587, episode_num: 3.0, category: "sub".into(), ..plain("broken", 3.0) }).await.unwrap();
    db::update_download_status(&pool, "broken", "FAILED", None, None, None, None, Some("HTTP 403")).await.unwrap();

    let queued = queue_episodes(&pool, &frieren(), &[1, 2, 3], false, Some("alpha"), "best", &owner).await.unwrap();

    assert_eq!(queued.skipped, vec![2], "an episode that already has a download is left out");
    assert_eq!(queued.ids.len(), 2, "episode 3 failed before, so it is queued again");
    for id in &queued.ids {
        let row = db::get_download_by_id(&pool, id).await.unwrap().unwrap();
        assert_eq!((row.status.as_str(), row.provider.as_str(), row.category.as_str(), row.quality.as_str()), ("QUEUED", "alpha", "sub", "best"));
        assert_eq!(owner_of(&pool, id).await.as_deref(), Some(owner.as_str()));
    }
    let dub = queue_episodes(&pool, &frieren(), &[2], true, None, "best", &owner).await.unwrap();
    assert!(dub.skipped.is_empty(), "the dub is another download");
    assert_eq!(db::get_download_by_id(&pool, &dub.ids[0]).await.unwrap().unwrap().provider, "auto");
}

#[tokio::test]
async fn the_list_is_numbered_oldest_first_and_stays_in_that_order() {
    let pool = pool().await;
    for (id, at) in [("c", 30), ("a", 10), ("b", 20)] {
        db::create_download(&pool, &plain(id, 1.0)).await.unwrap();
        sqlx::query("UPDATE downloads SET created_at = ?1 WHERE id = ?2").bind(at).bind(id).execute(&pool).await.unwrap();
    }
    db::update_download_status(&pool, "a", "FAILED", None, None, None, None, Some("x")).await.unwrap();
    let rows = numbered(&pool).await.unwrap();
    let ids: Vec<(usize, &str)> = rows.iter().map(|(n, r, _)| (*n, r.id.as_str())).collect();
    assert_eq!(ids, vec![(1, "a"), (2, "b"), (3, "c")], "an update does not renumber");
}

#[test]
fn progress_lines_exist_for_started_rows_only() {
    english_ui();
    let lang = anix_lib::i18n::current();
    let mut row = plain("x", 3.0);
    assert_eq!(row_line(lang, &row), None, "a queued row says nothing yet");
    row.status = "DOWNLOADING".into();
    row.progress = 0.426;
    assert_eq!(row_line(lang, &row).unwrap(), "Test Show · episode 3 · 42%");
    row.status = "COMPLETED".into();
    row.file_path = Some("/d/Test Show/Episode 03/x.mkv".into());
    assert_eq!(row_line(lang, &row).unwrap(), "Test Show · episode 3 · saved: /d/Test Show/Episode 03/x.mkv");
    row.status = "FAILED".into();
    row.error_msg = Some("HTTP 403".into());
    assert_eq!(row_line(lang, &row).unwrap(), "Test Show · episode 3 · failed: HTTP 403");
}

// ---------------------------------------------------------------------------------------
// Ownership
// ---------------------------------------------------------------------------------------

fn lock_file(token: &str) -> PathBuf {
    anix_lib::db::get_app_dir().unwrap().join("downloads").join("owners").join(format!("{}.lock", token))
}

#[test]
fn an_owner_is_alive_only_while_its_lock_is_held() {
    scratch_data();
    let lock = downloads::OwnerLock::acquire().unwrap();
    let token = lock.token().to_string();
    assert_eq!(token.len(), 32);
    assert!(lock_file(&token).exists());
    assert!(downloads::owner_is_alive(&token), "a held lock means the run lives");
    assert_eq!(downloads::owner_pid(&token), Some(std::process::id()));

    drop(lock);
    assert!(!downloads::owner_is_alive(&token), "a released lock means the run is gone");
    assert!(!lock_file(&token).exists());
}

#[test]
fn a_lock_file_nobody_holds_is_a_dead_owner_and_is_removed() {
    scratch_data();
    let token = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let path = lock_file(token);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "1").unwrap();
    assert!(!downloads::owner_is_alive(token), "a crashed run leaves a file with no lock");
    assert!(!path.exists(), "the dead lock file is removed");
    assert!(!downloads::owner_is_alive(DEAD_OWNER), "no file at all");
}

#[test]
fn old_pid_values_and_junk_are_dead_owners() {
    scratch_data();
    for gone in ["4000000000:1", "x", "12", "a:b", "", "../../etc/passwd", "ABCDEFABCDEFABCDEFABCDEFABCDEFAB"] {
        assert!(!downloads::owner_is_alive(gone), "{:?}", gone);
    }
}

#[tokio::test]
async fn the_apps_queue_never_claims_an_owned_row_and_the_owner_claims_only_its_own() {
    let pool = pool().await;
    let rival = Rival::start();
    db::create_download_owned(&pool, &plain("mine", 1.0), Some(MINE)).await.unwrap();
    db::create_download_owned(&pool, &plain("theirs", 2.0), Some(&rival.owner())).await.unwrap();
    db::create_download(&pool, &plain("apps", 3.0)).await.unwrap();

    assert_eq!(db::claim_next_queued_download(&pool).await.unwrap().unwrap().id, "apps");
    assert!(db::claim_next_queued_download(&pool).await.unwrap().is_none(), "owned rows are not the app's");
    assert_eq!(db::claim_next_queued_owned(&pool, MINE).await.unwrap().unwrap().id, "mine");
    assert!(db::claim_next_queued_owned(&pool, MINE).await.unwrap().is_none());
    assert_eq!(status(&pool, "theirs").await, "QUEUED", "another owner's row is not touched");
}

#[tokio::test]
async fn start_up_cleanup_skips_the_rows_of_a_live_owner_and_takes_over_a_dead_one() {
    let pool = pool().await;
    let rival = Rival::start();
    db::create_download_owned(&pool, &plain("live", 1.0), Some(&rival.owner())).await.unwrap();
    db::create_download_owned(&pool, &plain("dead", 2.0), Some(DEAD_OWNER)).await.unwrap();
    db::create_download_owned(&pool, &plain("deadq", 3.0), Some(DEAD_OWNER)).await.unwrap();
    db::create_download(&pool, &plain("apps", 4.0)).await.unwrap();
    for id in ["live", "dead", "apps"] {
        sqlx::query("UPDATE downloads SET status = 'DOWNLOADING', progress = 0.5 WHERE id = ?1").bind(id).execute(&pool).await.unwrap();
    }
    assert!(downloads::owner_is_alive(&rival.owner()));

    assert_eq!(downloads::release_dead_owners(&pool).await.unwrap(), 1, "one owner is gone");
    assert_eq!(db::reconcile_stale_downloads(&pool).await.unwrap(), 1, "only the app's own interrupted row is reset here");

    assert_eq!(status(&pool, "live").await, "DOWNLOADING", "a live owner keeps its running row");
    assert_eq!(owner_of(&pool, "live").await.as_deref(), Some(rival.owner().as_str()));
    assert_eq!((status(&pool, "dead").await.as_str(), owner_of(&pool, "dead").await), ("QUEUED", None), "a dead owner's running row is the app's again");
    assert_eq!((status(&pool, "deadq").await.as_str(), owner_of(&pool, "deadq").await), ("QUEUED", None));
    assert_eq!(status(&pool, "apps").await, "QUEUED");
    // The app can now claim what was released.
    let mut claimed = Vec::new();
    while let Some(row) = db::claim_next_queued_download(&pool).await.unwrap() {
        claimed.push(row.id);
    }
    claimed.sort();
    assert_eq!(claimed, vec!["apps", "dead", "deadq"]);
}

#[test]
fn rows_are_standing_to_act_on_unless_a_live_process_or_the_app_has_them() {
    let rival = Rival::start();
    let mut row = plain("x", 1.0);
    assert_eq!(standing(&row, None), Standing::Free);
    assert_eq!(standing(&row, Some(DEAD_OWNER)), Standing::Free);
    assert_eq!(standing(&row, Some(&rival.owner())), Standing::OwnedBy(std::process::id()));
    row.status = "DOWNLOADING".into();
    assert_eq!(standing(&row, None), Standing::RunningInApp, "a running row without an owner is the app's");
    assert_eq!(standing(&row, Some(DEAD_OWNER)), Standing::Free);
}

#[tokio::test]
async fn stopping_leaves_open_rows_failed_and_retryable_and_releases_every_row_of_the_owner() {
    let pool = pool().await;
    let rival = Rival::start();
    for id in ["q", "run", "done"] {
        db::create_download_owned(&pool, &plain(id, 1.0), Some(MINE)).await.unwrap();
    }
    db::create_download_owned(&pool, &plain("rival", 2.0), Some(&rival.owner())).await.unwrap();
    sqlx::query("UPDATE downloads SET status = 'DOWNLOADING' WHERE id = 'run'").execute(&pool).await.unwrap();
    sqlx::query("UPDATE downloads SET status = 'COMPLETED' WHERE id = 'done'").execute(&pool).await.unwrap();

    assert_eq!(db::release_owner_failing_open(&pool, MINE, "Stopped.").await.unwrap(), 2);

    for id in ["q", "run"] {
        let row = db::get_download_by_id(&pool, id).await.unwrap().unwrap();
        assert_eq!((row.status.as_str(), row.error_msg.as_deref()), ("FAILED", Some("Stopped.")));
    }
    assert_eq!(status(&pool, "done").await, "COMPLETED", "a finished download stays finished");
    assert!(owner_of(&pool, "q").await.is_none() && owner_of(&pool, "done").await.is_none());
    assert_eq!(owner_of(&pool, "rival").await.as_deref(), Some(rival.owner().as_str()), "another owner's row is not released");
    // Try again, as in Downloads, works.
    assert!(db::requeue_failed_download(&pool, "q").await.unwrap());
    assert_eq!(db::claim_next_queued_download(&pool).await.unwrap().unwrap().id, "q");
}

// ---------------------------------------------------------------------------------------
// downloads list / retry / cancel
// ---------------------------------------------------------------------------------------

#[tokio::test]
async fn downloads_commands_refuse_unknown_numbers_and_rows_other_processes_own() {
    let deps = deps().await;
    let rival = Rival::start();
    db::create_download_owned(&deps.pool, &plain("theirs", 1.0), Some(&rival.owner())).await.unwrap();
    db::create_download(&deps.pool, &plain("apps", 2.0)).await.unwrap();
    sqlx::query("UPDATE downloads SET created_at = CASE id WHEN 'theirs' THEN 1 ELSE 2 END").execute(&deps.pool).await.unwrap();
    sqlx::query("UPDATE downloads SET status = 'DOWNLOADING' WHERE id = 'apps'").execute(&deps.pool).await.unwrap();

    assert_eq!(manage(&deps, JSON, DownloadsCmd::List).await, EXIT_OK);
    assert_eq!(manage(&deps, JSON, DownloadsCmd::Cancel(9)).await, EXIT_NOT_FOUND);
    assert_eq!(manage(&deps, JSON, DownloadsCmd::Retry(9)).await, EXIT_NOT_FOUND);
    assert_eq!(manage(&deps, JSON, DownloadsCmd::Cancel(1)).await, EXIT_FAILED, "a live owner's row is left alone");
    assert_eq!(manage(&deps, JSON, DownloadsCmd::Retry(1)).await, EXIT_FAILED);
    assert_eq!(manage(&deps, JSON, DownloadsCmd::Cancel(2)).await, EXIT_FAILED, "a row the app is running is left alone");
    assert_eq!(db::get_all_downloads(&deps.pool).await.unwrap().len(), 2, "nothing was removed");
}

#[tokio::test]
async fn cancel_removes_a_free_row_and_retry_needs_a_failed_one() {
    let deps = deps().await;
    db::create_download(&deps.pool, &plain("queued", 1.0)).await.unwrap();
    db::create_download_owned(&deps.pool, &plain("orphan", 2.0), Some(DEAD_OWNER)).await.unwrap();
    sqlx::query("UPDATE downloads SET created_at = CASE id WHEN 'queued' THEN 1 ELSE 2 END").execute(&deps.pool).await.unwrap();

    assert_eq!(manage(&deps, JSON, DownloadsCmd::Retry(1)).await, EXIT_FAILED, "a queued row did not fail");
    assert_eq!(manage(&deps, JSON, DownloadsCmd::Cancel(2)).await, EXIT_OK, "a dead owner's row can be removed");
    assert!(db::get_download_by_id(&deps.pool, "orphan").await.unwrap().is_none());
    assert_eq!(manage(&deps, JSON, DownloadsCmd::Cancel(1)).await, EXIT_OK);
    assert!(db::get_all_downloads(&deps.pool).await.unwrap().is_empty());
}

#[tokio::test]
async fn cancel_never_removes_a_finished_row_but_removes_a_failed_one() {
    let deps = deps().await;
    db::create_download(&deps.pool, &plain("done", 1.0)).await.unwrap();
    db::create_download(&deps.pool, &plain("failed", 2.0)).await.unwrap();
    sqlx::query("UPDATE downloads SET status = 'COMPLETED', file_path = '/x/y.mkv', created_at = 1 WHERE id = 'done'").execute(&deps.pool).await.unwrap();
    sqlx::query("UPDATE downloads SET status = 'FAILED', created_at = 2 WHERE id = 'failed'").execute(&deps.pool).await.unwrap();

    assert_eq!(manage(&deps, JSON, DownloadsCmd::Cancel(1)).await, EXIT_FAILED, "a completed row is not cancelled");
    assert_eq!(status(&deps.pool, "done").await, "COMPLETED");
    assert_eq!(manage(&deps, JSON, DownloadsCmd::Cancel(2)).await, EXIT_OK);
    assert!(db::get_download_by_id(&deps.pool, "failed").await.unwrap().is_none());
}

#[tokio::test]
async fn the_conditional_delete_leaves_a_row_that_changed_since_it_was_listed() {
    let pool = pool().await;
    db::create_download(&pool, &plain("q", 1.0)).await.unwrap();
    db::create_download(&pool, &plain("started", 2.0)).await.unwrap();
    db::create_download_owned(&pool, &plain("taken", 3.0), Some(MINE)).await.unwrap();
    db::create_download(&pool, &plain("finished", 4.0)).await.unwrap();
    sqlx::query("UPDATE downloads SET status = 'DOWNLOADING' WHERE id = 'started'").execute(&pool).await.unwrap();
    sqlx::query("UPDATE downloads SET status = 'COMPLETED' WHERE id = 'finished'").execute(&pool).await.unwrap();

    assert!(!db::remove_open_unowned_download(&pool, "started").await.unwrap(), "it began running meanwhile");
    assert!(!db::remove_open_unowned_download(&pool, "taken").await.unwrap(), "another run took it meanwhile");
    assert!(!db::remove_open_unowned_download(&pool, "finished").await.unwrap(), "finished rows stay");
    assert!(!db::remove_open_unowned_download(&pool, "nope").await.unwrap());
    assert_eq!(db::get_all_downloads(&pool).await.unwrap().len(), 4);
    assert!(db::remove_open_unowned_download(&pool, "q").await.unwrap());
    assert!(db::get_download_by_id(&pool, "q").await.unwrap().is_none());
}

// ---------------------------------------------------------------------------------------
// Start-up clean-up and stopping
// ---------------------------------------------------------------------------------------

#[test]
fn the_start_up_clean_up_keeps_the_work_files_of_a_live_owner_and_deletes_a_dead_ones() {
    let rival = Rival::start();
    let root = TempDir::new();
    let (live, dead) = (plain("live", 1.0), plain("dead", 1.0));
    let ep = anix_lib::downloads::output_dir(&root.0, &live.series_title, live.episode_num);
    let (kept, gone) = (downloads::work_file_path(&ep, &live, "download"), downloads::work_file_path(&ep, &dead, "download"));
    std::fs::create_dir_all(&ep).unwrap();
    for f in [&kept, &gone] {
        std::fs::write(f, b"x").unwrap();
    }
    let owned = vec![(downloads::work_tag("live"), rival.owner()), (downloads::work_tag("dead"), DEAD_OWNER.to_string())];

    downloads::remove_stale_part_files_owned(&root.0, &[], &owned);

    assert!(kept.exists(), "a live owner's file survives");
    assert!(!gone.exists(), "a dead owner's file goes");
    drop(rival);
    downloads::remove_stale_part_files_owned(&root.0, &[], &owned);
    assert!(!kept.exists(), "ownership is checked when the file would be deleted: now its owner is gone");
}

// ---------------------------------------------------------------------------------------
// Running the owned rows
// ---------------------------------------------------------------------------------------

struct Fake {
    url: String,
}

#[async_trait]
impl AnimeProvider for Fake {
    fn name(&self) -> &'static str {
        "alpha"
    }
    fn supports_dub(&self) -> bool {
        false
    }
    fn allows_private_network(&self) -> bool {
        true
    }
    fn verifies_streams(&self) -> bool {
        true
    }
    fn episode_by_number(&self, query: &AnimeQuery, number: f64) -> Option<EpisodeItem> {
        Some(EpisodeItem::new(format!("{}-{}", query.anilist_id, number), number, None, None, false))
    }
    async fn get_episodes(&self, _query: &AnimeQuery) -> Result<ProviderData, AppError> {
        Ok(ProviderData { name: "alpha".into(), sub: Vec::new(), dub: Vec::new() })
    }
    async fn get_sources(&self, _episode: &EpisodeItem, _category: Category) -> Result<SourcesResult, AppError> {
        Ok(SourcesResult::new(vec![StreamItem::new(self.url.clone(), "mp4".into(), Some("720p".into()), Some("sub".into()), None, true)]))
    }
}

async fn serve_file(body: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    downloads::allow_private_origin_for_tests(&base);
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let body = body.clone();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut buf = [0u8; 2048];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                let header = format!("HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = socket.write_all(header.as_bytes()).await;
                let _ = socket.write_all(&body).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("{}/video.mp4", base)
}

#[tokio::test]
async fn the_owned_queue_downloads_its_rows_and_leaves_everyone_elses_alone() {
    let pool = pool().await;
    let root = TempDir::new();
    let body: Vec<u8> = (0..20_000u32).map(|i| (i % 251) as u8).collect();
    let manager = ProviderManager::with_providers(vec![Arc::new(Fake { url: serve_file(body.clone()).await }) as Arc<dyn AnimeProvider>]);
    let rival = Rival::start();
    let owner = MINE.to_string();
    let queued = queue_episodes(&pool, &frieren(), &[1, 2], false, None, "720p", &owner).await.unwrap();
    db::create_download(&pool, &plain("apps", 5.0)).await.unwrap();
    db::create_download_owned(&pool, &plain("theirs", 6.0), Some(&rival.owner())).await.unwrap();

    let (_stop_tx, stop_rx) = watch::channel(false);
    let run = downloads::run_owned_queue(pool.clone(), downloads::lookup_with(Arc::new(manager)), Some(root.0.clone()), owner.clone(), 2, stop_rx);
    tokio::time::timeout(FINISH_WITHIN, run).await.expect("the queue ends when its rows are done");

    for id in &queued.ids {
        let row = db::get_download_by_id(&pool, id).await.unwrap().unwrap();
        assert_eq!(row.status, db::STATUS_COMPLETED, "{:?}", row.error_msg);
        let path = PathBuf::from(row.file_path.unwrap());
        assert!(path.starts_with(&root.0), "saved under the download folder: {}", path.display());
        assert_eq!(std::fs::read(path).unwrap(), body);
    }
    assert_eq!(status(&pool, "apps").await, "QUEUED", "the app's row was not run");
    assert_eq!(status(&pool, "theirs").await, "QUEUED", "another process's row was not run");

    // Ending releases the rows; the app then sees them as plain finished downloads.
    db::release_owner_failing_open(&pool, &owner, "Stopped.").await.unwrap();
    assert!(owner_of(&pool, &queued.ids[0]).await.is_none());
    assert_eq!(status(&pool, &queued.ids[0]).await, "COMPLETED");
}

#[tokio::test]
async fn a_stopped_queue_returns_at_once_and_runs_nothing() {
    let pool = pool().await;
    let manager = ProviderManager::with_providers(vec![]);
    let owner = MINE.to_string();
    let queued = queue_episodes(&pool, &frieren(), &[1], false, None, "720p", &owner).await.unwrap();
    let (stop_tx, stop_rx) = watch::channel(false);
    stop_tx.send(true).unwrap();
    let started = Instant::now();
    downloads::run_owned_queue(pool.clone(), downloads::lookup_with(Arc::new(manager)), None, owner, 2, stop_rx).await;
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(status(&pool, &queued.ids[0]).await, "QUEUED");
}
