//! The page learns about safe mode from `embedded_mpv_status.safe_mode`. Its own file: safe mode is decided once per
//! process (`OnceLock`), so this must not share a process with a test that expects it off.

use anix_lib::system::{safe_mode, session_marker::FILE_NAME};

#[tokio::test]
async fn status_reports_safe_mode_after_two_unclean_exits() {
    // Arrange: a scratch folder whose marker counts two crashes in a row.
    let dir = std::env::temp_dir().join(format!("anix-safe-status-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(FILE_NAME), "1 2").unwrap();

    // Act
    safe_mode::apply(Some(&dir));
    let status = serde_json::to_value(anix_lib::embedded_mpv::embedded_mpv_status().await).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    // Assert
    assert_eq!(status["safe_mode"], true);
}
