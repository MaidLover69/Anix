use anix_lib::local_media::{register_playable, PlayableKind};
use anix_lib::thumbnails::{
    cache_key, evict, ffmpeg_args, find_in_path, frame_count, frame_position, generate, generate_within, interval_for, settle_count, temp_folder, lookup,
    parse_probe, ready_set, sheet_count, tile_height, ThumbIndex,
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
    assert_eq!(tile_height(720, 480), 106);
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
    assert_eq!(filter, "fps=1000/7200:round=up,scale=160:90,format=yuvj420p,tile=10x10");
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
    let key = register_playable(PlayableKind::Video, &video).unwrap();
    let base = "http://127.0.0.1:4000/tok";
    let url = format!("{}/local/{}", base, key);
    let cache = root.join("cache");
    let set = cache.join(anix_lib::thumbnails::key_for(&video).unwrap());
    std::fs::create_dir_all(&set).unwrap();
    std::fs::write(set.join("0.jpg"), b"jpg").unwrap();
    std::fs::create_dir_all(cache.join(format!(".tmp-{}", anix_lib::thumbnails::key_for(&video).unwrap()))).unwrap();
    assert!(ready_set(&cache, &video).is_none());
    assert!(lookup(&url, base, &cache, None).is_none());
    std::fs::write(set.join("index.json"), serde_json::to_vec(&index(150)).unwrap()).unwrap();
    assert!(lookup(&url, base, &cache, None).is_none());
    std::fs::write(set.join("1.jpg"), b"jpg").unwrap();
    assert_eq!(lookup(&url, base, &cache, None).expect("complete").sheets.len(), 2);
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
    assert!(anix_lib::thumbnails::failed(&video), "a failed file stays failed");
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
    assert_eq!(found.sheets.len(), 2);
    assert!(found.sheets.iter().all(|s| s.starts_with("data:image/jpeg;base64,")));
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
    let bytes = std::fs::read(cache.join(anix_lib::thumbnails::key_for(&clip).unwrap()).join("0.jpg")).unwrap();
    assert_eq!(&bytes[..2], &[0xff, 0xd8], "a JPEG");
    assert!(bytes.len() < 400_000, "a sheet stays small: {}", bytes.len());
    assert!(std::fs::read_dir(&cache).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(".tmp-")));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_missing_last_sheet_does_not_fail_the_set() {
    assert_eq!(settle_count(201, 2), Some((200, 2)));
    assert_eq!(settle_count(201, 3), Some((201, 3)));
    assert_eq!(settle_count(150, 2), Some((150, 2)));
    assert_eq!(settle_count(50, 1), Some((50, 1)));
    assert_eq!(settle_count(201, 9), Some((201, 3)));
    assert_eq!(settle_count(150, 0), None);
}

#[test]
fn every_run_gets_a_temp_folder_of_its_own_and_clear_cache_leaves_it() {
    let root = scratch("temp");
    let (a, b) = (temp_folder(&root, "abc"), temp_folder(&root, "abc"));
    assert_ne!(a, b);
    assert!(a.file_name().unwrap().to_string_lossy().starts_with(".tmp-abc-"));
    std::fs::create_dir_all(&a).unwrap();
    fake_set(&root, "done", 1, 100);
    anix_lib::thumbnails::clear(&root);
    assert!(a.exists(), "a run in progress is not cleared");
    assert!(!root.join("done").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_hanging_ffmpeg_is_stopped_at_the_limit_and_leaves_nothing_behind() {
    use std::os::unix::fs::PermissionsExt;
    let root = scratch("hang");
    let video = root.join("clip.mkv");
    std::fs::write(&video, b"x").unwrap();
    let fake = root.join("fake-ffmpeg");
    std::fs::write(&fake, "#!/bin/sh\ncase \"$*\" in\n*-vf*) sleep 30;;\n*) echo '  Duration: 00:01:00.00, start: 0' >&2; echo '  Stream #0:0: Video: h264, yuv420p, 640x360' >&2;;\nesac\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cache = root.join("cache");
    let started = std::time::Instant::now();
    let error = generate_within(&cache, &video, &fake.to_string_lossy(), Some(std::time::Duration::from_secs(1))).unwrap_err();
    assert!(error.contains("longer than"), "{}", error);
    assert!(started.elapsed() < std::time::Duration::from_secs(15), "the sleep was not waited for");
    assert!(ready_set(&cache, &video).is_none());
    assert!(std::fs::read_dir(&cache).unwrap().next().is_none(), "no temp folder is left");
    let _ = std::fs::remove_dir_all(&root);
}

/// Needs ffmpeg: skips with a note when it is not installed. 1440.0 s of video with 1440.3 s of
/// audio: the container says 1440.3 s, the planned count lands one frame over a sheet boundary
/// and ffmpeg stops with the video, one sheet short.
#[test]
fn a_clip_whose_audio_outlasts_the_video_still_gets_a_set() {
    let Some(ffmpeg) = find_in_path("ffmpeg", &std::env::var_os("PATH").unwrap_or_default()) else {
        println!("skipped: ffmpeg is not installed");
        return;
    };
    let root = scratch("overhang");
    let clip = root.join("long.mp4");
    let made = std::process::Command::new(&ffmpeg)
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=64x36:rate=1:duration=1440", "-f", "lavfi", "-i", "anullsrc=r=8000:cl=mono", "-t", "1440.3", "-map", "0:v", "-map", "1:a", "-pix_fmt", "yuv420p", "-c:v", "libx264", "-g", "60", "-c:a", "aac", "-b:a", "8k"])
        .arg(&clip)
        .status()
        .is_ok_and(|s| s.success());
    if !made {
        println!("skipped: the test clip could not be made");
        return;
    }
    let text = std::process::Command::new(&ffmpeg).args(["-hide_banner", "-i"]).arg(&clip).output().unwrap();
    let probe = parse_probe(&String::from_utf8_lossy(&text.stderr)).expect("probe");
    let planned = frame_count(probe.duration_s, interval_for(probe.duration_s));
    println!("planned {} frames, {} sheets", planned, sheet_count(planned));
    let cache = root.join("cache");
    generate(&cache, &clip, &ffmpeg.to_string_lossy()).expect("generation does not fail");
    let set = ready_set(&cache, &clip).expect("ready");
    println!("written {:?}", set);
    assert!(sheet_count(planned) > set.sheet_count, "the clip must overshoot a sheet boundary: planned {}", planned);
    assert!(set.count <= set.sheet_count * 100 && set.count > (set.sheet_count - 1) * 100, "{:?}", set);
    let _ = std::fs::remove_dir_all(&root);
}
