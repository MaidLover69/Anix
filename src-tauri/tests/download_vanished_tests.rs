//! Finished downloads deleted outside the app leave the list, but never because a disk is away.

use anix_lib::downloads::vanished_downloads;
use anix_lib::models::DownloadRecord;
use std::fs;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("anix-vanished-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn row(id: &str, status: &str, file: &Path) -> DownloadRecord {
    serde_json::from_value(serde_json::json!({
        "id": id, "anilist_id": 1, "mal_id": null, "series_title": "Show", "series_cover": null,
        "episode_num": 1.0, "episode_title": null, "category": "sub", "provider": "auto",
        "quality": "1080p", "status": status, "progress": 1.0, "file_path": file.to_str(),
        "file_size": null, "duration_s": null, "error_msg": null, "created_at": 1, "updated_at": 1
    }))
    .unwrap()
}

/// `<root>/<title>/Episode 01/<title>.mkv`, written to disk.
fn saved(root: &Path, title: &str) -> PathBuf {
    let dir = root.join(title).join("Episode 01");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{title}.mkv"));
    fs::write(&file, b"v").unwrap();
    file
}

#[test]
fn one_deleted_file_is_dropped() {
    let root = scratch("one");
    let (a, b) = (saved(&root, "A"), saved(&root, "B"));
    fs::remove_file(&a).unwrap();
    assert_eq!(vanished_downloads(&[row("a", "COMPLETED", &a), row("b", "COMPLETED", &b)]), ["a"]);
}

#[test]
fn a_deleted_series_folder_is_dropped() {
    let root = scratch("series");
    let (a, b) = (saved(&root, "A"), saved(&root, "B"));
    fs::remove_dir_all(root.join("A")).unwrap();
    assert_eq!(vanished_downloads(&[row("a", "COMPLETED", &a), row("b", "COMPLETED", &b)]), ["a"]);
}

#[test]
fn a_missing_root_keeps_every_row() {
    let root = scratch("gone");
    let a = saved(&root, "A");
    fs::remove_dir_all(&root).unwrap();
    assert!(vanished_downloads(&[row("a", "COMPLETED", &a)]).is_empty());
}

#[test]
fn an_empty_root_with_everything_missing_keeps_every_row() {
    // What an unmounted disk's mount point looks like.
    let root = scratch("empty");
    let (a, b) = (saved(&root, "A"), saved(&root, "B"));
    fs::remove_dir_all(root.join("A")).unwrap();
    fs::remove_dir_all(root.join("B")).unwrap();
    assert!(vanished_downloads(&[row("a", "COMPLETED", &a), row("b", "COMPLETED", &b)]).is_empty());
}

#[test]
fn a_folder_the_user_moved_away_from_is_judged_on_its_own() {
    let (old, new) = (scratch("old"), scratch("new"));
    let (a, b) = (saved(&old, "A"), saved(&new, "B"));
    fs::remove_dir_all(&old).unwrap();
    assert!(vanished_downloads(&[row("a", "COMPLETED", &a), row("b", "COMPLETED", &b)]).is_empty());
}

#[test]
fn a_flat_file_from_an_old_version_is_dropped() {
    let root = scratch("flat");
    fs::write(root.join("other.mkv"), b"v").unwrap();
    let rows = [row("a", "COMPLETED", &root.join("A.mkv")), row("b", "COMPLETED", &root.join("other.mkv"))];
    assert_eq!(vanished_downloads(&rows), ["a"]);
}

#[test]
fn a_dangling_link_to_another_disk_keeps_the_row() {
    let root = scratch("link");
    let b = saved(&root, "B");
    std::os::unix::fs::symlink(root.join("unplugged"), root.join("A")).unwrap();
    let a = root.join("A").join("Episode 01").join("A.mkv");
    assert!(vanished_downloads(&[row("a", "COMPLETED", &a), row("b", "COMPLETED", &b)]).is_empty());
}

#[test]
fn folders_made_on_a_mount_point_do_not_empty_the_list() {
    let root = scratch("mount");
    let a = saved(&root, "A");
    fs::remove_dir_all(root.join("A")).unwrap();
    fs::create_dir_all(root.join("A").join("Episode 01")).unwrap();
    assert!(vanished_downloads(&[row("a", "COMPLETED", &a)]).is_empty());
}

#[test]
fn anix_own_folder_linked_to_an_absent_disk_keeps_every_row() {
    let base = scratch("own-link");
    let (mount, own) = (base.join("mount"), base.join("downloads"));
    fs::create_dir_all(&mount).unwrap();
    std::os::unix::fs::symlink(&mount, &own).unwrap();
    let rows = [row("a", "COMPLETED", &own.join("A").join("Episode 01").join("A.mkv"))];
    assert!(anix_lib::downloads::vanished_downloads_in(&rows, Some(&own)).is_empty());
}

#[test]
fn unfinished_rows_are_never_touched() {
    let root = scratch("unfinished");
    saved(&root, "B");
    let a = root.join("A").join("Episode 01").join("A.mkv");
    let rows: Vec<_> = ["QUEUED", "DOWNLOADING", "FAILED"].iter().map(|s| row(s, s, &a)).collect();
    assert!(vanished_downloads(&rows).is_empty());
}

#[test]
fn an_empty_folder_of_anix_itself_means_the_files_were_deleted() {
    let root = scratch("own");
    let a = saved(&root, "A");
    fs::remove_dir_all(root.join("A")).unwrap();
    let rows = [row("a", "COMPLETED", &a)];
    assert_eq!(anix_lib::downloads::vanished_downloads_in(&rows, Some(&root)), ["a"]);
    // A folder the user chose may be an unmounted disk, and a missing one always keeps its rows.
    assert!(anix_lib::downloads::vanished_downloads_in(&rows, None).is_empty());
    fs::remove_dir_all(&root).unwrap();
    assert!(anix_lib::downloads::vanished_downloads_in(&rows, Some(&root)).is_empty());
}
