//! `dev ext health` and `dev ext test <id>` in a scratch profile with no extensions leave no
//! data, config or cache folders behind.

use anix_lib::cli::dev::ext::{health, test};
use anix_lib::cli::out::{Out, EXIT_NO_EXTENSION, EXIT_USAGE};

#[tokio::test]
async fn health_and_test_without_extensions_create_no_folders_in_the_profile() {
    let dir = std::env::temp_dir().join(format!("anix-w8-scratch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    anix_lib::profile::create(&dir).unwrap();
    anix_lib::profile::apply(&dir).unwrap();

    assert_eq!(health(1, Out { json: true }).await, EXIT_NO_EXTENSION);
    assert_eq!(test("nothing", "Frieren", 1.0, false, false).await, EXIT_USAGE);

    let left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(left, vec![anix_lib::profile::MARKER.to_string()], "only the scratch marker is there");
    std::fs::remove_dir_all(&dir).unwrap();
}
