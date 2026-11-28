use anix_lib::screenshots::{check_png, file_name, sanitize_name, save_png, MAX_PNG_BYTES};

fn png(extra: usize) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    bytes.resize(bytes.len() + extra, 0);
    bytes
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("anix-shot-test-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn names_lose_paths_and_control_characters() {
    assert_eq!(sanitize_name("../../etc/passwd"), "etc passwd");
    assert_eq!(sanitize_name("Frieren: Beyond Journey's End / Ep 3\n"), "Frieren Beyond Journey's End Ep 3");
    assert_eq!(sanitize_name("   "), "Anix");
    assert_eq!(sanitize_name(".hidden"), "hidden");
    assert!(sanitize_name(&"a".repeat(500)).chars().count() <= 80);
}

#[test]
fn file_names_carry_the_position() {
    assert_eq!(file_name("Frieren - Episode 3", 754.2), "Frieren - Episode 3 - 12m34s.png");
    assert_eq!(file_name("x", 3725.0), "x - 1h02m05s.png");
    assert_eq!(file_name("x", f64::NAN), "x - 0m00s.png");
}

#[test]
fn only_png_files_of_sane_size_pass() {
    assert!(check_png(&png(10)).is_ok());
    assert!(check_png(b"GIF89a....").is_err());
    assert!(check_png(&[]).is_err());
    assert!(check_png(&png(MAX_PNG_BYTES)).is_err());
}

#[test]
fn saving_never_overwrites_and_stays_in_the_folder() {
    let dir = scratch("save");
    let first = save_png(&dir, "Show", 60.0, &png(4)).unwrap();
    let second = save_png(&dir, "Show", 60.0, &png(8)).unwrap();
    assert_ne!(first, second);
    assert_eq!(first.parent().unwrap(), dir.as_path());
    assert_eq!(second.parent().unwrap(), dir.as_path());
    assert_eq!(std::fs::read(&first).unwrap().len(), 12);
    // A path in the hint does not leave the folder.
    let sneaky = save_png(&dir, "../../outside", 1.0, &png(1)).unwrap();
    assert_eq!(sneaky.parent().unwrap(), dir.as_path());
    // A bad file is refused and leaves nothing behind.
    let before = std::fs::read_dir(&dir).unwrap().count();
    assert!(save_png(&dir, "Show", 1.0, b"not a png").is_err());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_long_cjk_title_still_fits_the_file_name_limit_twice_in_the_same_second() {
    // 3 bytes per character: 100 of them would pass an 80-character cap at 240 bytes, and with
    // " - 1h02m05s (2).png" the name would pass the 255-byte limit of Linux file systems.
    let hint = "葬送のフリーレン".repeat(13);
    assert!(sanitize_name(&hint).len() <= 200, "{}", sanitize_name(&hint).len());
    let dir = scratch("cjk");
    let first = save_png(&dir, &hint, 3725.0, &png(1)).unwrap();
    let second = save_png(&dir, &hint, 3725.0, &png(1)).unwrap();
    assert_ne!(first, second);
    for path in [&first, &second] {
        assert!(path.file_name().unwrap().len() <= 255);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
