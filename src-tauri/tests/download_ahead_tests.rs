//! Download ahead: no download competes with a loading stream (each keeps what it fetched while
//! it waits), and automatic ones never fill the disk or queue twice. Loopback servers only.

use anix_lib::db;
use anix_lib::downloads::{self, auto, Ask, Found, LookupFn};
use anix_lib::models::{DownloadRecord, SourcesResult, StreamItem};
use anix_lib::providers::resolution::VariantPref;
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The hold, the running jobs and the deleted set are process-wide: one test at a time.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const SETTLE: Duration = Duration::from_millis(500);
/// Large enough that half of it outgrows the writer's 1 MiB buffer and reaches the disk.
const BODY: usize = 4 << 20;

async fn start(name: &str) -> (tokio::sync::MutexGuard<'static, ()>, SqlitePool, PathBuf) {
    let guard = ONE_AT_A_TIME.lock().await;
    let dir = std::env::temp_dir().join(format!("anix-ahead-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Settings and data of the machine running the tests are neither read nor written.
    let home = std::env::temp_dir().join(format!("anix-ahead-home-{}", std::process::id()));
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_CONFIG_HOME", home.join("config"));
    std::env::set_var("XDG_DATA_HOME", home.join("data"));
    let pool = db::init_db_in_memory().await.unwrap();
    auto::set_settle_delay_for_tests(Duration::ZERO);
    auto::set_stream_loading(&pool, false).await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    auto::set_settle_delay_for_tests(SETTLE);
    auto::set_keep_free_for_tests(Some(0));
    (guard, pool, dir)
}

fn row(id: &str, anime: i64, episode: f64) -> DownloadRecord {
    serde_json::from_value(serde_json::json!({
        "id": id, "anilist_id": anime, "series_title": format!("Show {anime}"), "series_cover": null,
        "episode_num": episode, "episode_title": null, "category": "sub", "provider": "auto",
        "quality": "720p", "status": "QUEUED", "progress": 0.0, "file_path": null,
        "file_size": null, "duration_s": null, "error_msg": null, "created_at": 0, "updated_at": 0
    }))
    .unwrap()
}

/// `(path, Range start)` of every request.
type Seen = Arc<Mutex<Vec<(String, Option<usize>)>>>;

/// A video host: a first request gets half the file and then nothing, a `Range` request gets the
/// rest. `/gone` answers 404.
async fn host() -> (String, Seen) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    downloads::allow_private_origin_for_tests(&base);
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let log = log.clone();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut buf = [0u8; 2048];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                let text = String::from_utf8_lossy(&head).to_ascii_lowercase();
                let path = text.split(' ').nth(1).unwrap_or("/").to_string();
                let range: Option<usize> = text
                    .lines()
                    .find_map(|l| l.strip_prefix("range: bytes="))
                    .and_then(|r| r.split('-').next())
                    .and_then(|n| n.trim().parse().ok())
                    // `bytes=0-` (a probe for range support) is a request from the start.
                    .filter(|n| *n > 0);
                log.lock().unwrap().push((path.clone(), range));
                if path == "/gone" {
                    let _ = socket.write_all(b"HTTP/1.1 404 X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                    return;
                }
                let body = vec![7u8; BODY];
                let from = range.unwrap_or(0);
                let status = match range {
                    Some(_) => format!("206 X\r\nContent-Range: bytes {from}-{}/{BODY}", BODY - 1),
                    None => "200 X".to_string(),
                };
                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                    BODY - from
                );
                let _ = socket.write_all(header.as_bytes()).await;
                if range.is_none() {
                    let _ = socket.write_all(&body[..BODY / 2]).await;
                    let _ = socket.flush().await;
                    tokio::time::sleep(Duration::from_secs(120)).await;
                    return;
                }
                let _ = socket.write_all(&body[from..]).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    (base, seen)
}

/// An extension that has every episode at `<base>/<row id>` (`<base>/gone` for anime 404), and
/// nothing for anime 3.
fn extension(base: String) -> (LookupFn, Arc<AtomicUsize>) {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    let lookup: LookupFn = Arc::new(move |record: DownloadRecord, _ask: Ask| {
        count.fetch_add(1, Ordering::SeqCst);
        let path = if record.anilist_id == 404 { "gone".to_string() } else { record.id.clone() };
        let url = format!("{base}/{path}");
        let missing = record.anilist_id == 3;
        Box::pin(async move {
            if missing {
                return Err("No playable stream was found for this episode.".to_string());
            }
            let stream = StreamItem::new(url, "mp4".to_string(), Some("720p".to_string()), None, None, true);
            Ok(Found { sources: SourcesResult::new(vec![stream]), variant: VariantPref::None })
        })
    });
    (lookup, asked)
}

async fn status(pool: &SqlitePool, id: &str) -> Option<String> {
    db::get_download_by_id(pool, id).await.unwrap().map(|r| r.status)
}

async fn wait_status(pool: &SqlitePool, id: &str, wanted: &str) {
    let start = Instant::now();
    while status(pool, id).await.as_deref() != Some(wanted) {
        assert!(start.elapsed() < Duration::from_secs(20), "{id} never became {wanted}: {:?}", status(pool, id).await);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn wait_status_gone(pool: &SqlitePool, id: &str) {
    let start = Instant::now();
    while status(pool, id).await.is_some() {
        assert!(start.elapsed() < Duration::from_secs(20), "{id} was not removed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Sizes of the files under `dir`.
fn sizes(dir: &Path) -> Vec<u64> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match entry.metadata() {
            Ok(m) if m.is_dir() => out.extend(sizes(&entry.path())),
            Ok(m) => out.push(m.len()),
            Err(_) => {}
        }
    }
    out
}

/// Sizes of the partly fetched videos under `dir`.
fn partials(dir: &Path) -> Vec<usize> {
    sizes(dir).into_iter().map(|s| s as usize).filter(|s| (1 << 20..=BODY / 2).contains(s)).collect()
}

async fn wait_partial(dir: &Path, how_many: usize) {
    let start = Instant::now();
    while partials(dir).len() < how_many {
        assert!(start.elapsed() < Duration::from_secs(20), "no half-fetched file: {:?}", sizes(dir));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Let the writer settle on everything the host sent.
    tokio::time::sleep(Duration::from_millis(200)).await;
}

/// Asked from the start, then once for the rest.
fn assert_resumed(seen: &Seen, path: &str) {
    let ranges = requests(seen, path);
    assert!(matches!(ranges.split_last(), Some((Some(from), before)) if *from >= 1 << 20 && *from <= BODY / 2 && before.iter().all(Option::is_none)), "resumed, not restarted: {ranges:?}");
}

fn requests(seen: &Seen, path: &str) -> Vec<Option<usize>> {
    seen.lock().unwrap().iter().filter(|(p, _)| p == path).map(|(_, r)| *r).collect()
}

#[tokio::test]
async fn a_stream_pauses_every_download_and_they_resume_from_their_partial_files() {
    let (_guard, pool, dir) = start("pause").await;
    let (base, seen) = host().await;
    let (lookup, _) = extension(base);
    db::create_download(&pool, &row("auto-1", 1, 2.0)).await.unwrap();
    db::create_download(&pool, &row("manual", 2, 1.0)).await.unwrap();
    downloads::spawn_queue_under(pool.clone(), lookup, dir.clone());
    wait_partial(&dir, 2).await;

    let asked = [requests(&seen, "/auto-1").len(), requests(&seen, "/manual").len()];
    auto::set_stream_loading(&pool, true).await;
    for id in ["auto-1", "manual"] {
        let paused = db::get_download_by_id(&pool, id).await.unwrap().unwrap();
        assert_eq!((paused.status.as_str(), paused.error_msg), ("QUEUED", None), "{id} waits, not failed");
    }
    assert_eq!(partials(&dir).len(), 2, "the partial files are kept: {:?}", sizes(&dir));
    downloads::notify_queue();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!([requests(&seen, "/auto-1").len(), requests(&seen, "/manual").len()], asked, "nothing is asked for while the stream loads");

    auto::set_stream_loading(&pool, false).await;
    tokio::time::sleep(SETTLE / 3).await;
    assert_eq!(status(&pool, "auto-1").await.as_deref(), Some("QUEUED"), "it waits out the settling delay");
    for id in ["auto-1", "manual"] {
        wait_status(&pool, id, "COMPLETED").await;
        assert_resumed(&seen, &format!("/{id}"));
    }
}

#[tokio::test]
async fn the_end_of_a_stream_does_not_resume_a_queue_the_user_paused() {
    let (_guard, pool, dir) = start("pauseall").await;
    let (base, seen) = host().await;
    let (lookup, _) = extension(base);
    db::create_download(&pool, &row("held", 1, 2.0)).await.unwrap();
    downloads::set_queue_paused(true);
    downloads::spawn_queue_under(pool.clone(), lookup, dir);

    auto::set_stream_loading(&pool, true).await;
    auto::set_stream_loading(&pool, false).await;
    tokio::time::sleep(SETTLE * 2).await;
    assert_eq!(status(&pool, "held").await.as_deref(), Some("QUEUED"));
    assert!(requests(&seen, "/held").is_empty());
    downloads::set_queue_paused(false);
}

#[tokio::test]
async fn the_next_episode_on_a_slow_line_starts_nothing_in_between() {
    let (_guard, pool, dir) = start("slow").await;
    let (base, seen) = host().await;
    let (lookup, asked) = extension(base);
    auto::set_stream_loading(&pool, true).await;
    db::create_download(&pool, &row("auto-3", 1, 3.0)).await.unwrap();
    downloads::spawn_queue_under(pool.clone(), lookup, dir);

    // Episode 1 is loaded as it ends; episode 2 starts at once.
    auto::set_stream_loading(&pool, false).await;
    tokio::time::sleep(SETTLE / 2).await;
    auto::set_stream_loading(&pool, true).await;
    tokio::time::sleep(SETTLE * 2).await;
    downloads::notify_queue();
    tokio::time::sleep(Duration::from_millis(100)).await;

    assert_eq!(status(&pool, "auto-3").await.as_deref(), Some("QUEUED"));
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    assert!(requests(&seen, "/auto-3").is_empty());
}

#[tokio::test]
async fn the_watched_episodes_own_automatic_row_goes_with_its_partial_file() {
    let (_guard, pool, dir) = start("watched").await;
    let (base, _) = host().await;
    let (lookup, _) = extension(base);
    assert_eq!(auto::queue_auto(&pool, &dir, vec![row("w", 7, 2.0)]).await.unwrap(), 1);
    downloads::spawn_queue_under(pool.clone(), lookup, dir.clone());
    wait_partial(&dir, 1).await;
    // The user streams the very episode that is half downloaded.
    auto::set_stream_loading(&pool, true).await;
    assert_eq!(status(&pool, "auto-w").await.as_deref(), Some("QUEUED"));

    auto::drop_auto(&pool, &dir, 7, 2.0, "dub").await.unwrap();
    assert!(status(&pool, "auto-w").await.is_some(), "the other audio stays");
    auto::drop_auto(&pool, &dir, 7, 2.0, "sub").await.unwrap();

    assert_eq!(status(&pool, "auto-w").await, None);
    assert!(sizes(&dir).is_empty(), "{:?}", sizes(&dir));
    assert_eq!(auto::queue_auto(&pool, &dir, vec![row("w2", 7, 2.0)]).await.unwrap(), 0, "not downloaded again");
}

#[tokio::test]
async fn an_episode_no_plugin_has_leaves_no_failed_row_but_real_errors_stay() {
    let (_guard, pool, dir) = start("missing").await;
    let (base, _) = host().await;
    downloads::set_retry_wait_for_tests(Duration::from_millis(10));
    assert_eq!(auto::queue_auto(&pool, &dir, vec![row("m", 3, 2.0)]).await.unwrap(), 1);
    db::create_download(&pool, &row("by-hand", 3, 3.0)).await.unwrap();
    let (lookup, _) = extension(base);
    downloads::spawn_queue_under(pool.clone(), lookup, dir.clone());

    wait_status(&pool, "by-hand", "FAILED").await;
    assert_eq!(status(&pool, "auto-m").await, None);
    assert_eq!(anix_lib::notices::list(&pool, None).await.unwrap().len(), 1, "only the manual failure is told");
    // Gone quietly, so the next trigger may try again.
    assert_eq!(auto::queue_auto(&pool, &dir, vec![row("m2", 3, 2.0)]).await.unwrap(), 1);
    wait_status_gone(&pool, "auto-m2").await;

    // A stream that was found but cannot be fetched is a real error.
    assert_eq!(auto::queue_auto(&pool, &dir, vec![row("e", 404, 1.0)]).await.unwrap(), 1);
    wait_status(&pool, "auto-e", "FAILED").await;
}

#[tokio::test]
async fn without_room_nothing_automatic_is_queued_or_started() {
    let (_guard, pool, dir) = start("space").await;
    let (base, seen) = host().await;
    let (lookup, _) = extension(base);
    let warned = Arc::new(AtomicUsize::new(0));
    let count = warned.clone();
    auto::on_low_space(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    auto::set_keep_free_for_tests(Some(i64::MAX));

    assert_eq!(auto::queue_auto(&pool, &dir, vec![row("a", 1, 2.0), row("b", 1, 3.0)]).await.unwrap(), 0);
    assert!(db::get_all_downloads(&pool).await.unwrap().is_empty());
    // A row queued while there was room is checked again right before it starts.
    db::create_download(&pool, &row("auto-old", 2, 1.0)).await.unwrap();
    db::create_download(&pool, &row("manual", 2, 2.0)).await.unwrap();
    downloads::spawn_queue_under(pool.clone(), lookup, dir.clone());
    wait_partial(&dir, 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;

    assert_eq!(status(&pool, "auto-old").await.as_deref(), Some("QUEUED"));
    assert_eq!(status(&pool, "manual").await.as_deref(), Some("DOWNLOADING"));
    assert!(requests(&seen, "/auto-old").is_empty());
    assert_eq!(warned.load(Ordering::SeqCst), 1, "told once per run");
    downloads::cancel_download("manual").await;
}

#[tokio::test]
async fn an_episode_is_queued_once() {
    let (_guard, pool, dir) = start("twice").await;
    let mut saved = row("saved", 9, 2.0);
    saved.status = "COMPLETED".to_string();
    db::create_download(&pool, &saved).await.unwrap();
    let wanted = || vec![row("x", 9, 2.0), row("y", 9, 3.0)];

    assert_eq!(auto::queue_auto(&pool, &dir, wanted()).await.unwrap(), 1, "episode 2 is saved already");
    assert_eq!(auto::queue_auto(&pool, &dir, wanted()).await.unwrap(), 0);
    let mut dub = row("z", 9, 3.0);
    dub.category = "dub".to_string();
    assert_eq!(auto::queue_auto(&pool, &dir, vec![dub]).await.unwrap(), 1);

    // Deleted by the user: not again in this run.
    let y = db::get_download_by_id(&pool, "auto-y").await.unwrap().unwrap();
    auto::remember_deleted(&y);
    db::delete_download(&pool, "auto-y").await.unwrap();
    assert_eq!(auto::queue_auto(&pool, &dir, wanted()).await.unwrap(), 0);
}

#[tokio::test]
async fn a_failed_automatic_episode_is_tried_again_but_the_users_own_is_not() {
    let (_guard, pool, dir) = start("again").await;
    for (id, episode) in [("auto-old", 1.0), ("mine", 2.0)] {
        db::create_download(&pool, &row(id, 9, episode)).await.unwrap();
        db::update_download_status(&pool, id, "FAILED", None, None, None, None, Some("connection failed")).await.unwrap();
    }

    assert_eq!(auto::queue_auto(&pool, &dir, vec![row("a", 9, 1.0), row("b", 9, 2.0)]).await.unwrap(), 1);

    assert_eq!(status(&pool, "auto-old").await.as_deref(), Some("QUEUED"));
    assert_eq!(status(&pool, "mine").await.as_deref(), Some("FAILED"));
    assert_eq!(db::get_all_downloads(&pool).await.unwrap().len(), 2, "no second row for the same episode");
}

/// Large enough to be fetched in two parts.
const BIG: usize = 40 << 20;
const HALF: usize = BIG / 2;
/// What a part gets before the host goes quiet.
const PIECE: usize = 4 << 20;

/// `(first, last)` byte of every range asked.
type Ranges = Arc<Mutex<Vec<(usize, usize)>>>;

fn big_body() -> Vec<u8> {
    (0..BIG).map(|i| (i % 251) as u8).collect()
}

/// A host that answers ranges. Until `whole` is set, a part gets `PIECE` bytes and then nothing.
async fn range_host() -> (String, Arc<AtomicBool>, Ranges) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    downloads::allow_private_origin_for_tests(&base);
    let (whole, seen) = (Arc::new(AtomicBool::new(false)), Ranges::default());
    let (all, log) = (whole.clone(), seen.clone());
    tokio::spawn(async move {
        let body = Arc::new(big_body());
        loop {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let (all, log, body) = (all.clone(), log.clone(), body.clone());
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut buf = [0u8; 2048];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                let text = String::from_utf8_lossy(&head).to_ascii_lowercase();
                let Some((from, to)) = text
                    .lines()
                    .find_map(|l| l.strip_prefix("range: bytes="))
                    .and_then(|r| r.trim().split_once('-'))
                    .map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap_or(BIG - 1)))
                else {
                    return;
                };
                log.lock().unwrap().push((from, to));
                let length = to - from + 1;
                let header = format!(
                    "HTTP/1.1 206 X\r\nContent-Type: video/mp4\r\nContent-Length: {length}\r\nContent-Range: bytes {from}-{to}/{BIG}\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n"
                );
                let _ = socket.write_all(header.as_bytes()).await;
                let stall = !all.load(Ordering::SeqCst) && length > PIECE;
                let _ = socket.write_all(&body[from..from + if stall { PIECE } else { length }]).await;
                let _ = socket.flush().await;
                if stall {
                    tokio::time::sleep(Duration::from_secs(120)).await;
                }
                let _ = socket.shutdown().await;
            });
        }
    });
    (base, whole, seen)
}

/// The part files under `dir` that hold something.
fn parts(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(parts(&path));
        } else if path.to_string_lossy().contains(".download.p") && entry.metadata().is_ok_and(|m| m.len() >= 1 << 20) {
            out.push(path);
        }
    }
    out
}

async fn wait_parts(dir: &Path) {
    let start = Instant::now();
    while parts(dir).len() < 2 {
        assert!(start.elapsed() < Duration::from_secs(30), "no part files: {:?}", sizes(dir));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
}

#[tokio::test]
async fn a_paused_download_in_parts_continues_its_parts() {
    let (_guard, pool, dir) = start("parts").await;
    let (base, whole, seen) = range_host().await;
    let (lookup, _) = extension(base);
    db::create_download(&pool, &row("big", 2, 1.0)).await.unwrap();
    downloads::spawn_queue_under(pool.clone(), lookup, dir.clone());
    wait_parts(&dir).await;

    auto::set_stream_loading(&pool, true).await;
    assert_eq!(parts(&dir).len(), 2, "the pause keeps the parts: {:?}", sizes(&dir));
    whole.store(true, Ordering::SeqCst);
    seen.lock().unwrap().clear();
    auto::set_stream_loading(&pool, false).await;
    wait_status(&pool, "big", "COMPLETED").await;

    let asked: Vec<usize> = seen.lock().unwrap().iter().filter(|r| **r != (0, 0)).map(|r| r.0).collect();
    assert!(asked.len() == 2 && asked.iter().all(|from| from % HALF >= 1 << 20), "continued, not refetched: {asked:?}");
    let file = db::get_download_by_id(&pool, "big").await.unwrap().unwrap().file_path.unwrap();
    assert!(std::fs::read(file).unwrap() == big_body(), "the file is the host's");
}

#[tokio::test]
async fn removing_a_paused_download_removes_its_parts() {
    let (_guard, pool, dir) = start("parts-gone").await;
    let (base, _, _) = range_host().await;
    let (lookup, _) = extension(base);
    assert_eq!(auto::queue_auto(&pool, &dir, vec![row("p", 8, 2.0)]).await.unwrap(), 1);
    downloads::spawn_queue_under(pool.clone(), lookup, dir.clone());
    wait_parts(&dir).await;
    auto::set_stream_loading(&pool, true).await;
    assert_eq!(parts(&dir).len(), 2, "the pause keeps the parts: {:?}", sizes(&dir));

    auto::drop_auto(&pool, &dir, 8, 2.0, "sub").await.unwrap();
    assert!(sizes(&dir).is_empty(), "{:?}", sizes(&dir));
}

/// What the provider manager says when no plugin lists the episode.
fn not_listed() -> String {
    use anix_lib::providers::manager::{explain_failure_in, FailureKind};
    let plain = explain_failure_in("en", &FailureKind::NotListed, &anix_lib::models::Category::Sub);
    format!("{plain}\nNo source found. a: episode not listed")
}

fn failing(message: impl Fn(&DownloadRecord) -> String + Send + Sync + 'static) -> LookupFn {
    Arc::new(move |record: DownloadRecord, _ask: Ask| {
        let message = message(&record);
        Box::pin(async move { Err::<Found, _>(message) })
    })
}

#[tokio::test]
async fn an_automatic_row_is_removed_only_when_the_plugins_lack_the_episode() {
    let (_guard, pool, dir) = start("offline").await;
    downloads::set_retry_wait_for_tests(Duration::from_millis(10));
    assert_eq!(auto::queue_auto(&pool, &dir, vec![row("off", 5, 1.0), row("no", 6, 1.0)]).await.unwrap(), 2);
    let lookup = failing(|r| match r.anilist_id {
        6 => not_listed(),
        _ => "No source found. a: connection failed".to_string(),
    });
    downloads::spawn_queue_under(pool.clone(), lookup, dir.clone());

    wait_status(&pool, "auto-off", "FAILED").await;
    wait_status_gone(&pool, "auto-no").await;
    assert!(anix_lib::notices::list(&pool, None).await.unwrap().is_empty(), "nothing the user asked for failed");
}

#[tokio::test]
async fn a_partly_fetched_automatic_row_is_not_removed_by_a_lookup() {
    let (_guard, pool, dir) = start("partly").await;
    downloads::set_retry_wait_for_tests(Duration::from_millis(10));
    let (base, _) = host().await;
    let (found, _) = extension(base);
    let gone = Arc::new(AtomicBool::new(false));
    let now_gone = gone.clone();
    let lookup: LookupFn = Arc::new(move |record, ask| match now_gone.load(Ordering::SeqCst) {
        true => Box::pin(async { Err(not_listed()) }),
        false => found(record, ask),
    });
    assert_eq!(auto::queue_auto(&pool, &dir, vec![row("half", 1, 1.0)]).await.unwrap(), 1);
    downloads::spawn_queue_under(pool.clone(), lookup, dir.clone());
    wait_partial(&dir, 1).await;

    auto::set_stream_loading(&pool, true).await;
    gone.store(true, Ordering::SeqCst);
    auto::set_stream_loading(&pool, false).await;
    wait_status(&pool, "auto-half", "FAILED").await;
    assert_eq!(partials(&dir).len(), 1, "{:?}", sizes(&dir));
}

#[tokio::test]
async fn running_downloads_count_against_the_free_space() {
    let (_guard, pool, dir) = start("running").await;
    let (base, seen) = host().await;
    let (lookup, _) = extension(base);
    let mut running = row("running", 2, 1.0);
    running.status = "DOWNLOADING".to_string();
    db::create_download(&pool, &running).await.unwrap();
    db::create_download(&pool, &row("auto-next", 2, 2.0)).await.unwrap();
    // Room for one more episode, not for two.
    let (free, _) = downloads::disk_space(&dir).unwrap();
    auto::set_keep_free_for_tests(Some(free - anix_lib::models::downloads::P720_BYTES * 3 / 2));
    downloads::spawn_queue_under(pool.clone(), lookup, dir.clone());
    tokio::time::sleep(Duration::from_millis(700)).await;

    assert_eq!(status(&pool, "auto-next").await.as_deref(), Some("QUEUED"));
    assert!(requests(&seen, "/auto-next").is_empty());
}

#[tokio::test]
async fn a_row_that_finished_meanwhile_is_not_dropped() {
    let (_guard, pool, dir) = start("finished").await;
    db::create_download(&pool, &row("auto-a", 77, 2.0)).await.unwrap();
    db::create_download(&pool, &row("auto-b", 77, 2.0)).await.unwrap();
    // The other row finishes between the list being read and its turn.
    sqlx::query("CREATE TRIGGER finish AFTER DELETE ON downloads BEGIN UPDATE downloads SET status = 'COMPLETED'; END")
        .execute(&pool)
        .await
        .unwrap();

    auto::drop_auto(&pool, &dir, 77, 2.0, "sub").await.unwrap();
    let left = db::get_all_downloads(&pool).await.unwrap();
    assert_eq!(left.iter().map(|r| r.status.as_str()).collect::<Vec<_>>(), ["COMPLETED"]);
}
