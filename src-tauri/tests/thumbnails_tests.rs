use anix_lib::local_media::{register_playable, PlayableKind};
use anix_lib::thumbnails::{
    cache_key, evict, ffmpeg_args, find_in_path, frame_count, frame_position, generate, interval_for, lookup,
    parse_probe, ready_set, sheet_count, sheet_file, tile_height, ThumbIndex,
};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("anix-thumbs-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn index(count: u32) -> ThumbIndex {
    ThumbIndex { interval_s: 5.0, tile_width: 160, tile_height: 90, columns: 10, rows: 10, count, sheet_count: sheet_count(count) }
}

/// A finished set the way `generate` leaves it, with `sheets` files of `bytes` bytes each.
fn fake_set(root: &Path, key: &str, sheets: u32, bytes: usize) {
    let dir = root.join(key);
    std::fs::create_dir_all(&dir).unwrap();
    for n in 0..sheets {
        std::fs::write(dir.join(format!("{}.jpg", n)), vec![7u8; bytes]).unwrap();
    }
    std::fs::write(dir.join("index.json"), serde_json::to_vec(&index(sheets * 100)).unwrap()).unwrap();
}

#[test]
fn the_interval_is_five_seconds_or_a_two_hundredth_of_the_duration() {
    assert_eq!(interval_for(60.0), 5.0);
    assert_eq!(interval_for(1000.0), 5.0);
    assert_eq!(interval_for(1440.0), 7.2);
    assert_eq!(interval_for(7200.0), 36.0);
    assert_eq!(interval_for(0.0), 5.0);
}

#[test]
fn frames_and_sheets_are_counted_from_the_duration() {
    assert_eq!(frame_count(1440.0, 7.2), 200);
    assert_eq!(frame_count(1.5, 5.0), 1);
    assert_eq!(frame_count(0.0, 5.0), 0);
    assert_eq!(sheet_count(0), 0);
    assert_eq!(sheet_count(1), 1);
    assert_eq!(sheet_count(100), 1);
    assert_eq!(sheet_count(101), 2);
    assert_eq!(sheet_count(200), 2);
}

#[test]
fn a_frame_is_found_by_sheet_column_and_row() {
    assert_eq!(frame_position(0, 10, 10), (0, 0, 0));
    assert_eq!(frame_position(9, 10, 10), (0, 9, 0));
    assert_eq!(frame_position(10, 10, 10), (0, 0, 1));
    assert_eq!(frame_position(99, 10, 10), (0, 9, 9));
    assert_eq!(frame_position(100, 10, 10), (1, 0, 0));
    assert_eq!(frame_position(234, 10, 10), (2, 4, 3));
}

#[test]
fn the_tile_height_follows_the_aspect_and_is_even() {
    assert_eq!(tile_height(1920, 1080), 90);
    assert_eq!(tile_height(1280, 720), 90);
    assert_eq!(tile_height(720, 480), 108);
    assert_eq!(tile_height(1000, 1000), 160);
    assert_eq!(tile_height(0, 0), 90);
    assert_eq!(tile_height(3840, 2160) % 2, 0);
}

#[test]
fn ffmpeg_arguments_name_the_input_after_i_and_never_use_a_shell() {
    let args: Vec<String> = ffmpeg_args(Path::new("/media/-weird; rm -rf x.mkv"), 7.2, 90, Path::new("/cache/.tmp-k"))
        .iter()
        .map(|a| a.to_string_lossy().to_string())
        .collect();
    let i = args.iter().position(|a| a == "-i").expect("-i");
    assert_eq!(args[i + 1], "/media/-weird; rm -rf x.mkv");
    assert!(args.contains(&"-nostdin".to_string()));
    let filter = &args[args.iter().position(|a| a == "-vf").unwrap() + 1];
    assert_eq!(filter, "fps=1000/7200,scale=160:90,tile=10x10");
    assert!(args.last().unwrap().ends_with("/cache/.tmp-k/%d.jpg"), "{:?}", args);
    assert!(args.iter().any(|a| a == "-start_number"));
    assert!(!args.iter().any(|a| a == "sh" || a == "-c"));
}

#[test]
fn a_relative_input_is_not_passed_on_as_it_is() {
    let args = ffmpeg_args(Path::new("-evil.mkv"), 5.0, 90, Path::new("/c/t"));
    let i = args.iter().position(|a| a == &OsString::from("-i")).unwrap();
    assert!(Path::new(&args[i + 1]).is_absolute(), "{:?}", args[i + 1]);
}

#[test]
fn duration_and_size_are_read_from_ffmpegs_own_output() {
    let text = "Input #0, matroska,webm, from 'a.mkv':\n  Duration: 00:23:40.50, start: 0.000000, bitrate: 2000 kb/s\n  Stream #0:0: Video: h264 (High), yuv420p(progressive), 1920x1080 [SAR 1:1 DAR 16:9], 23.98 fps\n";
    let probe = parse_probe(text).expect("probe");
    assert!((probe.duration_s - 1420.5).abs() < 0.001);
    assert_eq!((probe.width, probe.height), (1920, 1080));
    assert!(parse_probe("Duration: N/A, start: 0\n Video: h264, 640x360").is_none());
    assert!(parse_probe("nothing useful").is_none());
}

#[test]
fn the_cache_key_changes_with_size_or_modification_time_and_is_a_plain_name() {
    let base = cache_key(Path::new("/a/b.mkv"), 100, 5);
    assert_eq!(base, cache_key(Path::new("/a/b.mkv"), 100, 5));
    assert_ne!(base, cache_key(Path::new("/a/b.mkv"), 101, 5));
    assert_ne!(base, cache_key(Path::new("/a/b.mkv"), 100, 6));
    assert_ne!(base, cache_key(Path::new("/a/c.mkv"), 100, 5));
    assert_eq!(base.len(), 32);
    assert!(base.bytes().all(|b| b.is_ascii_hexdigit()));
}

#[test]
fn the_oldest_sets_go_first_when_the_cap_is_passed_and_the_newest_stays() {
    let root = scratch("evict");
    for (i, key) in ["aaaa", "bbbb", "cccc"].iter().enumerate() {
        fake_set(&root, key, 1, 1000);
        let when = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000 + i as u64 * 100);
        let file = std::fs::File::options().write(true).open(root.join(key).join("index.json")).unwrap();
        file.set_modified(when).unwrap();
    }
    evict(&root, 2_500, "cccc");
    assert!(!root.join("aaaa").exists(), "the oldest set stays");
    assert!(root.join("bbbb").exists());
    assert!(root.join("cccc").exists());
    // A cap smaller than the newest set still keeps it.
    evict(&root, 10, "cccc");
    assert!(!root.join("bbbb").exists());
    assert!(root.join("cccc").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_half_made_set_is_never_served() {
    let root = scratch("half");
    let video = root.join("clip.mkv");
    std::fs::write(&video, b"x").unwrap();
    let key = anix_lib::thumbnails::key_for(&video).unwrap();
    // Sheets without an index, and a temp folder: neither counts as ready.
    let dir = root.join("cache").join(&key);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("0.jpg"), b"jpg").unwrap();
    std::fs::create_dir_all(root.join("cache").join(format!(".tmp-{}", key))).unwrap();
    assert!(ready_set(&root.join("cache"), &video).is_none());
    assert!(sheet_file(&root.join("cache"), &video, "0.jpg").is_none());
    // An index that promises a sheet that is missing is not ready either.
    std::fs::write(dir.join("index.json"), serde_json::to_vec(&index(150)).unwrap()).unwrap();
    assert!(ready_set(&root.join("cache"), &video).is_none());
    std::fs::write(dir.join("1.jpg"), b"jpg").unwrap();
    assert!(ready_set(&root.join("cache"), &video).is_some());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn only_a_plain_sheet_number_inside_the_set_names_a_file() {
    let root = scratch("sheets");
    let video = root.join("clip.mkv");
    std::fs::write(&video, b"x").unwrap();
    let key = anix_lib::thumbnails::key_for(&video).unwrap();
    fake_set(&root.join("cache"), &key, 2, 10);
    let cache = root.join("cache");
    assert!(sheet_file(&cache, &video, "0.jpg").is_some());
    assert!(sheet_file(&cache, &video, "1.jpg").is_some());
    for bad in ["2.jpg", "99.jpg", "-1.jpg", "+1.jpg", "01.jpg", "0", "0.png", ".jpg", "../index.json", "0/../1.jpg", "%2e%2e.jpg", "0.jpg/", "1.jpg\0", "99999999999.jpg"] {
        assert!(sheet_file(&cache, &video, bad).is_none(), "{}", bad);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn nothing_is_generated_without_ffmpeg_and_no_error_is_raised() {
    let root = scratch("noffmpeg");
    let video = root.join("clip.mkv");
    std::fs::write(&video, b"x").unwrap();
    let cache = root.join("cache");
    assert!(anix_lib::thumbnails::ensure(&cache, &video, None).is_none());
    assert!(!cache.exists(), "nothing is created");
    assert!(find_in_path("ffmpeg", std::ffi::OsStr::new("/nonexistent-dir-for-test")).is_none());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_failed_generation_is_logged_and_not_retried_in_this_run() {
    let root = scratch("failed");
    let video = root.join("clip.mkv");
    std::fs::write(&video, b"x").unwrap();
    let cache = root.join("cache");
    assert!(anix_lib::thumbnails::ensure(&cache, &video, Some("/nonexistent/ffmpeg")).is_none());
    let mut failed = false;
    for _ in 0..100 {
        if anix_lib::thumbnails::failed(&video) {
            failed = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(failed, "the failure is remembered");
    assert!(anix_lib::thumbnails::ensure(&cache, &video, Some("/nonexistent/ffmpeg")).is_none());
    assert!(ready_set(&cache, &video).is_none());
    assert!(!cache.join(format!(".tmp-{}", anix_lib::thumbnails::key_for(&video).unwrap())).exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_command_accepts_only_a_registered_local_url_of_this_proxy() {
    let root = scratch("lookup");
    let video = root.join("Clip - 01.mkv");
    std::fs::write(&video, b"x").unwrap();
    let key = register_playable(PlayableKind::Video, &video).unwrap();
    let base = "http://127.0.0.1:4000/tok";
    let cache = root.join("cache");
    // Ready set: described with absolute proxy URLs.
    let set_key = anix_lib::thumbnails::key_for(&video).unwrap();
    fake_set(&cache, &set_key, 2, 10);
    let found = lookup(&format!("{}/local/{}", base, key), base, &cache, None).expect("ready");
    assert_eq!(found.count, 200);
    assert_eq!((found.columns, found.rows, found.tile_width, found.tile_height), (10, 10, 160, 90));
    assert_eq!(found.sheets, vec![format!("{}/thumbs/{}/0.jpg", base, key), format!("{}/thumbs/{}/1.jpg", base, key)]);
    assert!(lookup(&format!("{}/local/{}?x=1", base, key), base, &cache, None).is_some());
    // Everything else is refused.
    let foreign = [
        format!("http://127.0.0.1:4001/tok/local/{}", key),
        format!("http://127.0.0.1:4000/other/local/{}", key),
        format!("http://evil.example/tok/local/{}", key),
        format!("{}/localsub/{}", base, key),
        format!("{}/local/{}", base, "0".repeat(32)),
        format!("{}/local/../{}", base, key),
        format!("{}/local/{}x", base, key),
        video.to_string_lossy().to_string(),
        format!("file://{}", video.display()),
        String::new(),
    ];
    for url in foreign {
        assert!(lookup(&url, base, &cache, None).is_none(), "{}", url);
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// Needs ffmpeg: skips with a note when it is not installed.
#[test]
fn a_real_clip_gets_sprite_sheets_and_an_index() {
    let Some(ffmpeg) = find_in_path("ffmpeg", &std::env::var_os("PATH").unwrap_or_default()) else {
        println!("skipped: ffmpeg is not installed");
        return;
    };
    let root = scratch("e2e");
    let clip = root.join("clip.mp4");
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/resources/hwdec-selftest.mp4"), &clip).unwrap();
    let cache = root.join("cache");
    generate(&cache, &clip, &ffmpeg.to_string_lossy()).expect("generation");
    let set = ready_set(&cache, &clip).expect("ready");
    assert_eq!((set.columns, set.rows, set.tile_width), (10, 10, 160));
    assert!(set.count >= 1 && set.sheet_count == 1);
    let bytes = std::fs::read(sheet_file(&cache, &clip, "0.jpg").unwrap()).unwrap();
    assert_eq!(&bytes[..2], &[0xff, 0xd8], "a JPEG");
    assert!(std::fs::read_dir(&cache).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(".tmp-")));
    let _ = std::fs::remove_dir_all(&root);
}
