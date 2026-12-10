//! A rescan of a folder that reads as empty keeps the numbers the user set by hand, and an
//! unreadable folder is an error instead of an empty library.

use anix_lib::commands::local_scanner::{parse_episode_and_title, LocalAnimeFile};
use anix_lib::{db, local_media};

fn file(path: &str) -> LocalAnimeFile {
    let name = path.rsplit('/').next().unwrap().to_string();
    let (parsed_title, parsed_episode) = parse_episode_and_title(&name);
    LocalAnimeFile { file_path: path.into(), file_name: name, file_size: 1, parsed_title, parsed_episode }
}

#[tokio::test]
async fn an_empty_rescan_keeps_hand_numbered_files_and_drops_the_rest() {
    // Arrange: two linked files, one numbered by hand
    let pool = db::init_db_in_memory().await.unwrap();
    let files = [file("/mnt/a/Show - 01.mkv"), file("/mnt/a/Extra.mkv")];
    local_media::save_scan(&pool, 5, Some("/mnt/a"), &files).await.unwrap();
    let link = local_media::get_link(&pool, 5).await.unwrap();
    let extra = link.files.iter().find(|f| f.file_name == "Extra.mkv").unwrap().id;
    local_media::set_file_episode(&pool, 5, extra, Some(2.0)).await.unwrap();
    // Act: the drive is gone, the mount point scans as empty
    local_media::save_scan(&pool, 5, Some("/mnt/a"), &[]).await.unwrap();
    // Assert
    let after = local_media::get_link(&pool, 5).await.unwrap();
    assert_eq!(after.files.len(), 1);
    assert_eq!(after.files[0].file_name, "Extra.mkv");
    assert_eq!(after.files[0].episode_number, Some(2.0));
}

#[tokio::test]
async fn an_unreadable_folder_is_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("anix-unreadable-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
    let readable = std::fs::read_dir(&dir).is_ok(); // running as root reads anything
    let result = anix_lib::commands::scan_local_anime_directory(dir.to_string_lossy().to_string()).await;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    if !readable {
        assert!(result.is_err(), "an unreadable folder must not scan as empty");
    }
}

#[tokio::test]
async fn a_non_empty_rescan_drops_a_hand_numbered_file_that_is_gone() {
    // Arrange: two files, one numbered by hand
    let pool = db::init_db_in_memory().await.unwrap();
    local_media::save_scan(&pool, 6, Some("/mnt/b"), &[file("/mnt/b/Show - 01.mkv"), file("/mnt/b/Extra.mkv")]).await.unwrap();
    let link = local_media::get_link(&pool, 6).await.unwrap();
    let extra = link.files.iter().find(|f| f.file_name == "Extra.mkv").unwrap().id;
    local_media::set_file_episode(&pool, 6, extra, Some(2.0)).await.unwrap();
    // Act: the rescan finds only the first file; the hand-numbered one was deleted from disk
    local_media::save_scan(&pool, 6, Some("/mnt/b"), &[file("/mnt/b/Show - 01.mkv")]).await.unwrap();
    // Assert
    let after = local_media::get_link(&pool, 6).await.unwrap();
    assert_eq!(after.files.len(), 1);
    assert_eq!(after.files[0].file_name, "Show - 01.mkv");
}
