pub mod accounts;
pub mod backup;
pub mod bookmarks;
pub mod cache;
pub mod catalogue;
pub mod clients;
pub mod collection_file;
pub mod commands;
pub mod db;
pub mod diagnostics;
pub mod downloads;
pub mod embedded_mpv;
pub mod cli;
pub mod error;
pub mod headless;
pub mod i18n;
pub mod image_cache;
pub mod local_library;
pub mod local_media;
pub mod migration;
pub mod models;
pub mod mpris;
pub mod mpv_ipc;
pub mod notices;
pub mod notifier;
pub mod offline;
pub mod party;
pub mod plugins;
pub mod profile;
pub mod providers;
pub mod release_check;
pub mod release_parser;
pub mod reminders;
pub mod screenshots;
pub mod state;
pub mod stream_proxy;
pub mod thumbnails;
pub mod system;
pub mod web_session;

use state::AppState;
use tauri::Manager;
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

/// An environment variable under its current name, or under the name it had before the app
/// was renamed (`ANILILI_…`), which keeps working.
pub fn env_var_os(name: &str, legacy_name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).or_else(|| std::env::var_os(legacy_name))
}

/// Sends backend logs to stderr in development and to a log file in packaged builds,
/// where nothing is attached to stderr.
pub(crate) fn init_logging() {
    // A write that fails (stderr on a closed terminal, a full disk) must not panic: tracing would
    // report it with `eprintln!`, which panics when stderr is gone.
    let builder = tracing_subscriber::fmt().with_max_level(tracing::Level::INFO).log_internal_errors(false);

    // A profile keeps a log file in dev builds too, so `dev log` has something to read.
    if cfg!(debug_assertions) && profile::active().is_none() {
        let _ = builder.with_writer(std::io::stderr).try_init();
        return;
    }

    let log_file =
        db::get_app_dir().ok().and_then(|dir| open_log(&dir.join(migration::LOG_FILE_NAME), LOG_MAX_BYTES));

    let _ = match log_file {
        Some(file) => builder
            .with_ansi(false)
            .with_writer(std::sync::Mutex::new(file))
            .try_init(),
        None => builder.with_writer(std::io::stderr).try_init(),
    };
    log_panics();
}

const LOG_MAX_BYTES: u64 = 2 * 1024 * 1024;

/// Opens the log for appending. Once it is past `max_bytes` it becomes `<name>.1` (replacing the
/// older one) and a new file starts, so the lines before a crash survive the next start.
pub fn open_log(path: &std::path::Path, max_bytes: u64) -> Option<std::fs::File> {
    if std::fs::metadata(path).map(|m| m.len() > max_bytes).unwrap_or(false) {
        let mut previous = path.as_os_str().to_owned();
        previous.push(".1");
        if let Err(e) = std::fs::rename(path, &previous) {
            eprintln!("The log could not be moved aside: {}", e);
        }
    }
    std::fs::OpenOptions::new().create(true).append(true).open(path).ok()
}

/// Writes a panic's message and place to the log before the default handler runs.
fn log_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("panic: {}", info);
        default(info);
    }));
}

pub fn run() {
    // Before anything else: the log file, the database and the webview's storage are all in
    // folders this renames when they still carry the app's earlier name. Tauri creates the
    // webview's folder while building the main window, which is before `setup` runs.
    let bases = migration::BaseDirs::system();
    let migrated = migration::migrate(&bases);
    init_logging();
    migrated.log();
    // Before the window is built, so a start that crashes while building it is counted too.
    // A second launch hands over and exits; it leaves the running Anix's marker alone (in a Flatpak
    // both have the same pid, so the marker's pid check cannot tell them apart).
    let unclean = if system::second_launch::this_start() {
        0
    } else {
        db::get_app_dir().map(|dir| system::session_marker::begin(&dir)).unwrap_or(0)
    };

    let mut builder = tauri::Builder::default();
    // Not with a profile: a test launch would hand its arguments to the owner's running Anix.
    if profile::single_instance(profile::active().as_deref()) {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // A second launch (for example from an anix:// link) brings the running window
            // forward, also when it is hidden in the tray.
            system::tray::show_main_window(app);
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_deep_link::init())
        .manage(commands::party::PartyState::default())
        // A page that loads again (reload, or recovery from a crash) reports only changes, so
        // the hold the old page put on downloads ends here.
        .on_page_load(|webview, payload| {
            if webview.label() != "main" || !matches!(payload.event(), tauri::webview::PageLoadEvent::Started) {
                return;
            }
            let app = webview.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Some(state) = app.try_state::<AppState>() {
                    downloads::auto::set_stream_loading(&state.pool, false).await;
                }
            });
        })
        .setup(move |app| {
            web_session::init(app.handle().clone());
            // Whatever happens below, the main window exists: deny its camera and microphone.
            system::webview_privacy::apply_to_label(app.handle(), "main");
            match tauri::async_runtime::block_on(db::init_db()) {
                Ok(pool) => {
                    match tauri::async_runtime::block_on(migration::repoint_download_paths(&pool, &bases)) {
                        Ok(0) => {}
                        Ok(count) => tracing::info!("{} downloads now point into the renamed data folder", count),
                        Err(e) => tracing::warn!("Download paths could not be checked after the rename: {}", e),
                    }
                    let state = AppState::new(pool);
                    plugins::start(app.handle().clone(), state.plugins.clone());
                    let registry = state.plugins.clone();
                    web_session::set_labeller(std::sync::Arc::new(move |site| {
                        Some(registry.site_label(site.key, site.label))
                    }));
                    app.manage(state);
                    accounts::spawn_sync(app.handle().clone());
                    downloads::spawn_queue_worker(app.handle().clone());
                    notices::init(app.handle().clone());
                    if system::safe_mode::active() {
                        tracing::warn!("{} sessions in a row did not exit cleanly: starting in safe mode", unclean);
                        notices::push_translated(
                            app.handle(),
                            notices::SYSTEM,
                            "safe_mode_title",
                            "safe_mode_body",
                            Some("/settings?section=system"),
                        );
                    } else if unclean > 0 {
                        tracing::warn!("The last session did not exit cleanly");
                        notices::push_translated(
                            app.handle(),
                            notices::SYSTEM,
                            "unclean_exit_title",
                            "unclean_exit_body",
                            Some("/settings?section=system"),
                        );
                    }
                    notifier::start(app.handle().clone());
                    system::apply(app.handle(), system::SystemSettings::read());
                    system::url_handler::register_for_appimage();
                    system::exit_on_signals(app.handle());
                    system::memory::start_idle_trim();
                    commands::updates::check_version_at_start(app.handle());
                    let progress = app.handle().clone();
                    providers::manager::set_progress_sink(std::sync::Arc::new(move |step| {
                        use tauri::Emitter;
                        let _ = progress.emit(providers::manager::EVENT_SOURCES_PROGRESS, step);
                    }));
                    let stale = mpv_ipc::remove_stale_sockets(&mpv_ipc::socket_dir());
                    if stale > 0 {
                        tracing::info!("Removed {} mpv socket(s) left by an earlier session", stale);
                    }
                    let args: Vec<String> = std::env::args().collect();
                    system::tray::hide_if_started_minimised(app.handle(), &args);
                    let pool = app.state::<AppState>().pool.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Err(e) = offline::prune(&pool, db::current_unix_timestamp()).await {
                            tracing::warn!("Saved AniList data could not be pruned: {}", e);
                        }
                    });
                    if let Err(e) = stream_proxy::start() {
                        tracing::error!("{}", e);
                    }
                    embedded_mpv::install(app.handle());
                    #[cfg(target_os = "linux")]
                    system::page_crash::watch(app.handle());
                }
                Err(e) => {
                    tracing::error!("Failed to initialize database: {}", e);
                    if let Ok(dir) = db::get_app_dir() {
                        system::session_marker::abandon(&dir, unclean);
                    }
                    let handle = app.handle().clone();
                    // i18n reads settings.json and the locale, not the database, so this works.
                    let text = crate::i18n::text(crate::i18n::current(), "db_open_failed");
                    app.dialog()
                        .message(format!("{}\n\n{}", text, e))
                        .title("Anix")
                        .kind(MessageDialogKind::Error)
                        .show(move |_| handle.exit(1));
                }
            }
            Ok(())
        })
        .on_window_event(system::tray::on_window_event)
        // Only commands the frontend calls are exposed over IPC.
        .invoke_handler(tauri::generate_handler![
            // AniList
            commands::fetch_home_data,
            commands::search_anime,
            commands::suggest_title,
            commands::anime_tags,
            commands::fetch_anime_details,
            commands::saved_anime_details,
            commands::get_anilist_viewer,
            commands::fetch_anilist_library,
            commands::save_anilist_entry,
            commands::get_offline_status,
            // Providers & Streams
            commands::get_all_episodes,
            commands::get_anime_catalog_episodes,
            commands::get_episode_sources,
            commands::get_site_verification_status,
            commands::open_site_verification,
            commands::prepare_extension_verification,
            commands::open_extension_verification,
            commands::get_skip_times,
            commands::get_filler_episodes,
            commands::fetch_mal_anime_synopsis,
            // Plugins
            commands::list_plugin_repos,
            commands::add_plugin_repo,
            commands::remove_plugin_repo,
            commands::refresh_plugin_repos,
            commands::list_plugins,
            commands::set_plugin_enabled,
            commands::get_plugin_config,
            commands::set_plugin_config,
            commands::test_plugin,
            commands::test_all_plugins,
            commands::get_plugin_health,
            commands::check_plugin_updates,
            commands::get_plugin_directory,
            // Library & History
            commands::get_watched_episodes,
            commands::get_episode_progress,
            commands::get_episode_progress_list,
            commands::get_continue_watching,
            commands::get_watch_history,
            commands::update_watch_progress,
            commands::add_to_watchlist,
            commands::saved_page_note,
            commands::waiting_list_changes,
            commands::save_image,
            commands::saved_image,
            commands::image_cache_size,
            commands::trim_image_cache,
            commands::remove_from_watchlist,
            commands::get_watchlist,
            commands::set_episodes_watched,
            commands::get_watched_history,
            commands::get_watch_times,
            commands::get_recap_events,
            commands::set_list_status,
            commands::get_list_status,
            commands::sync_list_statuses,
            // Notification centre
            commands::list_notices,
            commands::list_bell_progress,
            commands::get_unread_notice_count,
            commands::mark_notices_read,
            commands::clear_notices,
            commands::push_test_notice,
            // Backup & restore
            commands::export_backup,
            commands::import_backup,
            commands::export_playlist,
            commands::import_playlist,
            commands::fetch_anilist_stats,
            // Downloads
            commands::create_download,
            commands::start_episode_download,
            commands::queue_auto_downloads,
            commands::set_stream_loading,
            commands::drop_auto_download,
            commands::retry_download,
            commands::get_all_downloads,
            commands::set_downloads_paused,
            commands::get_downloads_paused,
            commands::open_download_folder,
            commands::get_download_speeds,
            commands::delete_download,
            commands::check_storage_for_download,
            commands::get_download_directory,
            commands::pick_download_directory,
            // Schedule & Notifications
            commands::fetch_airing_schedule,
            commands::save_notification_preference,
            commands::list_notification_preferences,
            commands::set_bell_lead_time,
            commands::list_bell_lead_times,
            // Settings
            commands::get_settings,
            commands::save_settings,
            // System
            commands::get_desktop_status,
            commands::data_disk_low,
            commands::get_hardware_report,
            commands::save_diagnostics_report,
            commands::open_log_folder,
            commands::get_desktop_appearance,
            commands::window_is_fullscreen,
            commands::webkit_compositing_off,
            // Player
            commands::launch_external_player,
            commands::read_subtitle_file,
            commands::pick_subtitle_file,
            commands::list_bookmarks,
            commands::add_bookmark,
            commands::delete_bookmark,
            mpris::mpris_update,
            mpris::mpris_clear,
            // Watch party
            commands::party::party_host,
            commands::party::party_join,
            commands::party::party_leave,
            commands::party::party_status,
            commands::party::party_discover,
            commands::party::party_load,
            commands::party::party_report,
            commands::party::party_ready,
            // AnimeThemes & Local Media
            commands::fetch_anime_themes,
            commands::open_file_in_player,
            commands::player::open_external,
            // Your files (local episodes linked to a title)
            commands::get_local_media,
            commands::pick_local_media,
            commands::link_local_folder,
            commands::rescan_local_media,
            commands::add_local_files,
            commands::set_local_file_episode,
            commands::remove_local_file,
            commands::unlink_local_media,
            commands::get_local_episode_source,
            thumbnails::seek_thumbnails,
            // Library › Local files (series matched to AniList)
            commands::scan_local_library,
            commands::match_local_series,
            commands::search_local_match,
            commands::set_local_series_match,
            // Updates
            commands::check_for_update,
            commands::get_update_install_support,
            commands::install_update,
            commands::restart_after_update,
            commands::get_rollback,
            commands::rollback_update,
            commands::list_system_fonts,
            // Stream proxy
            stream_proxy::get_stream_proxy_base,
            // Embedded mpv player
            embedded_mpv::embedded_mpv,
            embedded_mpv::embedded_mpv_status,
            embedded_mpv::embedded_mpv_stats,
            embedded_mpv::embedded_mpv_chapters,
            screenshots::save_screenshot,
            screenshots::open_screenshot_folder,
            screenshots::save_recap_picture,
            embedded_mpv::embedded_mpv_answer,
            system::fast_drawing::fast_drawing_status,
            system::fast_drawing::fast_drawing_set,
            system::fast_drawing::fast_drawing_answer,
            embedded_mpv::embedded_mpv_engine_changed,
            embedded_mpv::embedded_mpv_restart,
            embedded_mpv::embedded_mpv_take_route,
            embedded_mpv::web_player_active,
            embedded_mpv::embedded_mpv_clear_cache,
            // Custom Playlists & Queue
            commands::create_playlist,
            commands::list_playlists,
            commands::get_playlist_items,
            commands::add_multiple_to_playlist,
            commands::remove_from_playlist,
            commands::delete_playlist,
            commands::launch_playlist_external_player,
            // Accounts
            commands::start_account_login,
            commands::get_account_status,
            commands::disconnect_account,
            commands::cancel_account_login,
            commands::get_comick_library,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                system::session_marker::end_current();
                embedded_mpv::on_exit();
                commands::party::on_exit(app);
                system::restart_if_asked(app);
            }
        });
}
