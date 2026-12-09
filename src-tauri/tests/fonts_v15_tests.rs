//! The font list runs the host's `fc-list` without the AppImage's library paths.

use std::os::unix::fs::PermissionsExt;

#[tokio::test]
async fn the_font_list_runs_fc_list_without_the_appimage_library_path() {
    // Arrange: a fake fc-list that only works when the bundle's folder is not in LD_LIBRARY_PATH.
    let dir = std::env::temp_dir().join(format!("anix-fonts-v15-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("fc-list");
    std::fs::write(&script, "#!/bin/sh\ncase \"$LD_LIBRARY_PATH\" in *bundle*) exit 1;; esac\necho 'Test Family'\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::env::set_var("PATH", &dir);
    std::env::set_var("APPDIR", "/opt/bundle");
    std::env::set_var("LD_LIBRARY_PATH", "/opt/bundle/usr/lib");
    // Act
    let fonts = anix_lib::commands::fonts::list_system_fonts().await;
    let _ = std::fs::remove_dir_all(&dir);
    // Assert
    assert_eq!(fonts, vec!["Test Family".to_string()]);
}
