// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // The TypeScript converter runs in this program as a helper (see plugins/transpile.rs), before
    // anything else starts.
    if std::env::args_os().nth(1).is_some_and(|arg| arg == anix_lib::plugins::transpile::CHILD_ARG) {
        std::process::exit(anix_lib::plugins::transpile::run_child());
    }

    // A profile keeps every folder inside one directory; it must be set before anything reads them.
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    match anix_lib::profile::from_args(&args) {
        Ok(Some(dir)) => {
            if let Err(e) = anix_lib::profile::apply(&dir) {
                eprintln!("anix: profile {}: {}", dir.display(), e);
                std::process::exit(1);
            }
        }
        Ok(None) => {}
        Err(e) => {
            eprintln!("anix: {}", e);
            std::process::exit(2);
        }
    }

    // The command line: no window, no webview (see cli/).
    if args.iter().any(|arg| arg == anix_lib::cli::CLI_ARG) {
        std::process::exit(anix_lib::cli::run(args));
    }

    // Release checks only: no window, no webview.
    if std::env::args().any(|arg| arg == anix_lib::system::BACKGROUND_ARG) {
        std::process::exit(anix_lib::system::background::run());
    }

    #[cfg(target_os = "linux")]
    {
        // Covers load over TLS outside Fedora too (see system/gnutls.rs).
        anix_lib::system::gnutls::apply();

        // After two crashes in a row: the web player and no DMA-BUF renderer; after three, no compositing
        // either (see system/safe_mode.rs).
        anix_lib::system::safe_mode::apply(anix_lib::db::app_dir_path().as_deref());

        // A second launch only hands its arguments to the running window (see lib.rs): the choices
        // below change files the first instance's open question depends on, so it leaves them be.
        let second_launch = anix_lib::profile::single_instance(anix_lib::profile::active().as_deref())
            && anix_lib::db::app_dir_path().is_some_and(|dir| anix_lib::system::session_marker::another_running(&dir));
        if !second_launch {
            // WebKit's DMA-BUF renderer blanks the window with some NVIDIA drivers; everywhere else it
            // stays on (off, scrolling drops to about 1 frame a second). Embedded mpv always needs it,
            // and on NVIDIA the user can turn it on for the web player too (Settings › System).
            let wants_mpv = anix_lib::embedded_mpv::wants_embedded_player();
            let fast_drawing = anix_lib::system::fast_drawing::decide_at_start(wants_mpv);
            anix_lib::system::hwaccel::apply_dmabuf_workaround(wants_mpv, fast_drawing);
        }
    }

    anix_lib::run();
}
