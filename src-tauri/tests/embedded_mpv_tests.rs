use anix_lib::embedded_mpv::{default_sub_font, is_gpl_license, margins, plan, Action, AudioPreset, Fit, Op};

const BASE: &str = "http://127.0.0.1:40000/token";

fn action(json: &str) -> Action {
    serde_json::from_str(json).expect("valid action")
}

#[test]
fn loads_only_from_the_stream_proxy() {
    let ok = plan(&action(r#"{"action":"load","url":"http://127.0.0.1:40000/token/proxy?url=x","start":12.5}"#), BASE).unwrap();
    assert_eq!(ok[0], Op::Set("start", "12.500".into()));
    assert_eq!(ok[1], Op::Command(vec!["loadfile".into(), "http://127.0.0.1:40000/token/proxy?url=x".into(), "replace".into()]));
    for url in [
        "https://example.com/a.m3u8",
        "http://127.0.0.1:40000/other/proxy",
        "http://127.0.0.1:40000/token",
        "file:///etc/passwd",
        "http://127.0.0.1:40000/token/proxy?url=x\nquit",
    ] {
        let load = Action::Load { url: url.into(), start: None };
        assert!(plan(&load, BASE).is_err(), "{} must be refused", url);
    }
}

#[test]
fn start_defaults_to_none() {
    let ops = plan(&action(r#"{"action":"load","url":"http://127.0.0.1:40000/token/p","start":null}"#), BASE).unwrap();
    assert_eq!(ops[0], Op::Set("start", "none".into()));
}

#[test]
fn values_are_clamped_and_must_be_numbers() {
    assert_eq!(plan(&Action::SetVolume { value: 500.0 }, BASE).unwrap(), vec![Op::Set("volume", "130.0".into())]);
    assert_eq!(plan(&Action::SetSpeed { value: 0.0 }, BASE).unwrap(), vec![Op::Set("speed", "0.250".into())]);
    assert!(plan(&Action::Seek { seconds: f64::NAN, absolute: true }, BASE).is_err());
    assert!(plan(&Action::SetSubTrack { id: Some(0) }, BASE).is_err());
    assert_eq!(plan(&Action::SetSubTrack { id: None }, BASE).unwrap(), vec![Op::Set("sid", "no".into())]);
}

#[test]
fn unknown_actions_and_presets_are_rejected() {
    assert!(serde_json::from_str::<Action>(r#"{"action":"command","args":["quit"]}"#).is_err());
    assert!(serde_json::from_str::<Action>(r#"{"action":"set_audio_preset","preset":"lavfi=[x]"}"#).is_err());
    let ops = plan(&Action::SetAudioPreset { preset: AudioPreset::None }, BASE).unwrap();
    assert_eq!(ops, vec![Op::Set("af", String::new())]);
    let fill = plan(&Action::SetFit { fit: Fit::Fill }, BASE).unwrap();
    assert_eq!(fill[0], Op::Set("keepaspect", "no".into()));
}

#[test]
fn subtitle_titles_are_cleaned() {
    let ops = plan(
        &Action::AddSubtitle { url: format!("{}/proxy?url=s", BASE), title: Some("English\n".into()), select: true },
        BASE,
    )
    .unwrap();
    assert_eq!(ops[0], Op::CommandAsync(vec!["sub-add".into(), format!("{}/proxy?url=s", BASE), "cached".into(), "English".into()]));
}

#[test]
fn subtitle_files_are_added_without_blocking_playback() {
    // sub-add downloads the whole file before it returns; run synchronously it froze playback.
    let add = |select| plan(&Action::AddSubtitle { url: format!("{}/s", BASE), title: None, select }, BASE).unwrap();
    // "cached" shows the file and reuses it when it was added before, instead of a second copy.
    assert_eq!(add(true), vec![Op::CommandAsync(vec!["sub-add".into(), format!("{}/s", BASE), "cached".into(), String::new()])]);
    assert_eq!(add(false), vec![Op::CommandAsync(vec!["sub-add".into(), format!("{}/s", BASE), "auto".into(), String::new()])]);
    let outside = Action::AddSubtitle { url: "https://example.com/s.ass".into(), title: None, select: true };
    assert!(plan(&outside, BASE).is_err());
}

#[test]
fn loaded_event_carries_mpv_pause_state() {
    use anix_lib::embedded_mpv::loaded_event;
    use serde_json::json;
    // mpv only reports `pause` when it changes, so the page learns the state at load.
    assert_eq!(loaded_event(json!([]), Some("no")), json!({ "kind": "loaded", "tracks": [], "paused": false }));
    assert_eq!(loaded_event(json!([]), Some("yes"))["paused"], json!(true));
    assert_eq!(loaded_event(json!([]), None)["paused"], json!(null));
}

#[test]
fn video_rect_becomes_margin_ratios() {
    let [l, r, t, b] = margins(0.0, 40.0, 1000.0, 560.0, 1000.0, 600.0).unwrap();
    assert_eq!((l, r), (0.0, 0.0));
    assert!((t - 40.0 / 600.0).abs() < 1e-9 && b.abs() < 1e-9);
    assert!(margins(0.0, 0.0, 1.0, 1.0, 1000.0, 600.0).is_err());
    assert!(margins(0.0, 0.0, 10.0, 10.0, 0.0, 600.0).is_err());
}

#[test]
fn recognises_gpl_ffmpeg_builds() {
    assert!(is_gpl_license("GPL version 2 or later"));
    assert!(is_gpl_license("nonfree and unredistributable"));
    assert!(!is_gpl_license("LGPL version 2.1 or later"));
}

// ---- engine choice, confirm-or-revert, hwdec, self-test, black watch, cache, Anime4K ------

use anix_lib::embedded_mpv::policy::{
    self, all_black, anime4k_files, cache_options, colours_match, decide, forced_web, hwdec_value, is_interop,
    needs_confirmation, selftest_due, shader_list, valid_route, Anime4k, Answer, BlackWatch, EngineState, HwdecMode,
    SelfTest, Start,
};
use serde_json::json;
use std::path::Path;

#[test]
fn engine_decision_follows_setting_flags_and_unanswered_trials() {
    let fresh = EngineState::default();
    assert_eq!(decide("web", None, &fresh), Start::Web { reason: None });
    assert_eq!(decide("external", None, &fresh), Start::Web { reason: None });
    assert_eq!(decide("mpv", None, &fresh), Start::Mpv);
    let forced = forced_web(&["anix".into(), "--web-player".into()], None);
    assert!(matches!(decide("mpv", forced, &fresh), Start::Web { reason: Some(_) }));
    assert!(forced_web(&["anix".into(), "--safe-graphics".into()], None).is_some());
    assert!(forced_web(&[], Some(" WEB ")).is_some());
    assert!(forced_web(&[], Some("mpv")).is_none());
    // Killed during the question: the next start is on the web engine, with the reason.
    let killed = EngineState { trial: true, ..Default::default() };
    assert_eq!(decide("mpv", None, &killed), Start::Web { reason: Some(policy::UNCONFIRMED_REASON.to_string()) });
}

#[test]
fn confirmation_is_asked_once_per_switch_and_per_libmpv_or_webkit_version() {
    let fp = policy::fingerprint("mpv v0.41.0", "2.50.1");
    let mut state = EngineState { trial: true, ..Default::default() };
    assert!(needs_confirmation(&state, &fp));
    state = policy::answer(state, Answer::Keep, &fp);
    assert!(!state.trial && !needs_confirmation(&state, &fp));
    // A WebKit update asks again.
    assert!(needs_confirmation(&state, &policy::fingerprint("mpv v0.41.0", "2.52.0")));
    // Switching back in Settings and to mpv again asks again.
    state = policy::engine_changed(state, "web");
    assert!(!needs_confirmation(&state, &fp));
    state = policy::engine_changed(state, "mpv");
    assert!(needs_confirmation(&state, &fp));
    let reverted = policy::answer(EngineState { trial: true, ..Default::default() }, Answer::NoAnswer, &fp);
    assert!(!reverted.trial && reverted.confirmed.is_none() && reverted.reason.is_some());
}

#[test]
fn only_in_app_routes_are_reopened() {
    assert!(valid_route("/watch/21/3?cat=sub&prov=auto"));
    assert!(valid_route("/settings"));
    for bad in ["https://example.com", "//example.com", "watch/1", "/a b", "/a\\b", ""] {
        assert!(!valid_route(bad), "{bad}");
    }
}

#[test]
fn hwdec_mode_uses_copy_back_unless_the_self_test_passed() {
    assert_eq!(hwdec_value(HwdecMode::Auto, false), "auto-copy-safe");
    assert_eq!(hwdec_value(HwdecMode::Auto, true), "auto-safe");
    assert_eq!(hwdec_value(HwdecMode::Copy, true), "auto-copy-safe");
    assert_eq!(hwdec_value(HwdecMode::Off, true), "no");
    assert_eq!(HwdecMode::from_setting(None), HwdecMode::Auto);
    assert_eq!(HwdecMode::from_setting(Some("off")), HwdecMode::Off);
    assert!(is_interop("vaapi") && !is_interop("vaapi-copy") && !is_interop("no") && !is_interop(""));
}

#[test]
fn self_test_runs_once_per_driver_mpv_and_app_version() {
    let stored = SelfTest { ok: true, driver: "Intel | Mesa | 4.6".into(), mpv: "mpv v0.41.0".into(), app: "1.3.0".into(), at: 1 };
    let state = EngineState { selftest: Some(stored), ..Default::default() };
    assert!(!selftest_due(&state, HwdecMode::Auto, "Intel | Mesa | 4.6", "mpv v0.41.0", "1.3.0"));
    assert!(selftest_due(&state, HwdecMode::Auto, "AMD | Mesa | 4.6", "mpv v0.41.0", "1.3.0"));
    assert!(selftest_due(&state, HwdecMode::Auto, "Intel | Mesa | 4.6", "mpv v0.41.0", "1.3.1"));
    assert!(!selftest_due(&state, HwdecMode::Copy, "AMD", "x", "y"));
    let recheck = EngineState { selftest_recheck: true, ..state };
    assert!(selftest_due(&recheck, HwdecMode::Auto, "Intel | Mesa | 4.6", "mpv v0.41.0", "1.3.0"));
}

#[test]
fn self_test_pixels_must_show_the_four_bands() {
    let good = [[250, 4, 3], [2, 240, 10], [5, 3, 251], [247, 250, 252]];
    assert!(colours_match(&good, &policy::SELFTEST_COLOURS, 60));
    assert!(!colours_match(&[[0, 0, 0]; 4], &policy::SELFTEST_COLOURS, 60));
    assert!(!colours_match(&good[..3], &policy::SELFTEST_COLOURS, 60));
    assert!(all_black(&[[0, 0, 0], [16, 12, 3]]) && !all_black(&[[0, 0, 0], [40, 0, 0]]) && !all_black(&[]));
}

#[test]
fn black_watch_switches_after_three_seconds_of_black_while_playing() {
    let mut watch = BlackWatch::default();
    assert!(!watch.observe(0.0, true, 10.0));
    assert!(!watch.observe(2.5, true, 12.5));
    assert!(watch.observe(3.0, true, 13.0));
    assert!(!watch.observe(3.5, true, 13.5), "fires only once");

    // A picture in between, or a paused playhead, does not count.
    let mut watch = BlackWatch::default();
    watch.observe(0.0, true, 10.0);
    watch.observe(2.0, false, 12.0);
    assert!(!watch.observe(4.0, true, 14.0));
    let mut paused = BlackWatch::default();
    paused.observe(0.0, true, 10.0);
    assert!(!paused.observe(5.0, true, 10.2));
}

#[test]
fn black_watch_fires_when_sampled_every_half_second_for_three_seconds() {
    // Models the render loop: a frame every 100 ms, a sample only when `sample_due`, picture black, playhead moving.
    let mut watch = BlackWatch::default();
    let mut fired_at = None;
    for step in 0..60 {
        let now = step as f64 * 0.1;
        if watch.sample_due(now) && watch.observe(now, true, 10.0 + now) {
            fired_at = Some(now);
        }
    }
    let at = fired_at.expect("a black picture for 3 s must switch the session");
    assert!((3.0..=3.6).contains(&at), "fired at {at}");
}

#[test]
fn black_watch_samples_at_most_twice_a_second() {
    let mut watch = BlackWatch::default();
    assert!(watch.sample_due(0.0));
    assert!(!watch.sample_due(0.3));
    assert!(watch.sample_due(0.5));
}

#[test]
fn cache_settings_map_to_mpv_options() {
    let dir = Path::new("/var/cache/anix/video-cache");
    let defaults = cache_options(&json!({}), dir);
    assert!(defaults.contains(&("demuxer-max-bytes", "150MiB".to_string())));
    assert!(defaults.contains(&("cache-on-disk", "no".to_string())));
    assert!(!defaults.iter().any(|(k, _)| *k == "cache-dir"));
    let disk = cache_options(
        &json!({"player_buffer_mb": 64, "player_readahead_secs": 9999, "player_disk_cache": true, "player_disk_cache_mb": 2048}),
        dir,
    );
    assert!(disk.contains(&("demuxer-max-bytes", "2048MiB".to_string())));
    assert!(disk.contains(&("demuxer-readahead-secs", "600".to_string())));
    assert!(disk.contains(&("cache-dir", "/var/cache/anix/video-cache".to_string())));
}

#[test]
fn anime4k_presets_build_the_documented_chains() {
    assert!(anime4k_files(Anime4k::Off).is_empty());
    assert_eq!(
        anime4k_files(Anime4k::AFast),
        ["Clamp_Highlights", "Restore_CNN_M", "Upscale_CNN_x2_M", "AutoDownscalePre_x2", "AutoDownscalePre_x4", "Upscale_CNN_x2_S"]
    );
    assert_eq!(anime4k_files(Anime4k::CHq)[1], "Upscale_Denoise_CNN_x2_VL");
    let list = shader_list(Path::new("/opt/anix/resources/anime4k/"), Anime4k::BFast).unwrap();
    assert!(list.starts_with("/opt/anix/resources/anime4k/Anime4K_Clamp_Highlights.glsl:"));
    assert_eq!(shader_list(Path::new("/x"), Anime4k::Off).unwrap(), "");
    assert!(shader_list(Path::new("/a:b"), Anime4k::AHq).is_err());
    // Every file a preset names is bundled.
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/anime4k");
    for preset in [Anime4k::AFast, Anime4k::BFast, Anime4k::CFast, Anime4k::AHq, Anime4k::BHq, Anime4k::CHq] {
        for name in anime4k_files(preset) {
            assert!(bundled.join(format!("Anime4K_{name}.glsl")).is_file(), "{name} is missing");
        }
    }
    assert!(serde_json::from_str::<Action>(r#"{"action":"set_shaders","preset":"b_hq"}"#).is_ok());
}

#[test]
fn second_subtitle_track_and_position() {
    assert_eq!(plan(&Action::SetSecondarySubTrack { id: Some(3) }, BASE).unwrap(), vec![Op::Set("secondary-sid", "3".into())]);
    assert_eq!(plan(&Action::SetSecondarySubPos { value: 12.4 }, BASE).unwrap(), vec![Op::Set("secondary-sub-pos", "12".into())]);
    assert_eq!(plan(&Action::SetShaders { preset: Anime4k::Off }, BASE).unwrap(), vec![Op::Shaders(Anime4k::Off)]);
}

#[test]
fn a_restart_drops_the_dmabuf_switch_anix_set_itself() {
    use anix_lib::system::hwaccel::{dmabuf_env, DmabufEnv};
    // The last argument says whether the renderer stays on: true with mpv, and with the web player
    // unless NVIDIA's driver is loaded.
    // Fresh start, web player on NVIDIA: Anix turns the renderer off and marks the value as its own.
    assert_eq!(dmabuf_env(None, None, false), DmabufEnv::Disable);
    // Fresh start, mpv or any other GPU: the renderer stays on.
    assert_eq!(dmabuf_env(None, None, true), DmabufEnv::Untouched);
    // "Restart now" (web → mpv), or the first start of 1.4.1 after 1.4.0 turned it off on a
    // non-NVIDIA GPU, inherits Anix's own value: it is removed again.
    assert_eq!(dmabuf_env(Some("1"), Some("1"), true), DmabufEnv::Clear);
    // A restart that still needs it off keeps it off, still as Anix's own.
    assert_eq!(dmabuf_env(Some("1"), Some("1"), false), DmabufEnv::Disable);
    // A value the user set is never touched, with or without a stray mark.
    assert_eq!(dmabuf_env(Some("1"), None, true), DmabufEnv::User);
    assert_eq!(dmabuf_env(Some("0"), Some("1"), false), DmabufEnv::User);
    assert_eq!(dmabuf_env(Some("0"), None, true), DmabufEnv::User);
}

#[test]
fn a_web_engine_crash_during_web_playback_switches_to_mpv_only_once_and_only_when_mpv_can_run() {
    use policy::switch_to_mpv_after_crash as switch;
    let fresh = EngineState::default();
    assert!(switch("web", true, false, true, &fresh));
    // Not while nothing played on the web player, without a usable libmpv (RPM/DEB), or when
    // the engine already is mpv.
    assert!(!switch("web", false, false, true, &fresh));
    assert!(!switch("web", true, false, false, &fresh));
    assert!(!switch("mpv", true, false, true, &fresh));
    // Never twice: once mpv failed and the web player came back, it stays.
    let switched = policy::auto_switched_to_mpv(fresh);
    assert!(switched.auto_switched);
    assert!(!switch("web", true, false, true, &switched));
    // The switch is confirmed like any other (the window may be blank with mpv).
    let confirmed = EngineState { confirmed: Some("fp".into()), reason: Some("old".into()), ..Default::default() };
    let switched = policy::auto_switched_to_mpv(confirmed);
    assert!(switched.confirmed.is_none() && switched.reason.is_none());
}

#[test]
fn engine_state_files_from_before_the_crash_switch_still_load() {
    let old: EngineState = serde_json::from_value(json!({ "confirmed": "fp", "trial": false })).unwrap();
    assert!(!old.auto_switched);
    assert_eq!(old.confirmed.as_deref(), Some("fp"));
}

#[test]
fn a_web_playback_marker_counts_only_when_its_owner_is_gone() {
    use policy::marker_owner_gone as gone;
    const ME: u32 = 500;
    let alive = |pid: u32| pid == 42 || pid == ME;
    // A second launch while Anix plays: the marker belongs to the running instance, keep it.
    assert!(!gone("42", ME, alive));
    assert!(!gone("42\n", ME, alive));
    // Its owner died with the web player playing: a crash.
    assert!(gone("43", ME, alive));
    // An empty or garbled marker (an older build or a torn write) belongs to nobody alive.
    assert!(gone("", ME, alive));
    assert!(gone("not a pid", ME, alive));
    // A pid reused by this very start cannot be the owner: this start wrote nothing yet.
    assert!(gone("500", ME, alive));
}

#[test]
fn a_crash_does_not_switch_when_the_web_player_is_forced() {
    use policy::switch_to_mpv_after_crash as switch;
    let fresh = EngineState::default();
    assert!(switch("web", true, false, true, &fresh));
    // `--web-player` or ANIX_PLAYER_ENGINE=web: the user asked for the web player.
    assert!(!switch("web", true, true, true, &fresh));
}

#[test]
fn only_a_user_value_that_turns_the_dmabuf_renderer_off_blocks_mpv() {
    use anix_lib::system::hwaccel::dmabuf_off_by_user as off;
    assert!(off(Some("1"), None));
    assert!(off(Some("yes"), None));
    // "0" keeps the renderer on, which embedded mpv needs (install() accepts it too).
    assert!(!off(Some("0"), None));
    // Unset, or Anix's own value from an earlier run.
    assert!(!off(None, None));
    assert!(!off(Some("1"), Some("1")));
}

#[test]
fn the_video_track_is_a_resolution_and_none_means_auto() {
    assert_eq!(plan(&Action::SetVideoTrack { id: Some(2) }, BASE).unwrap(), vec![Op::Set("vid", "2".into())]);
    assert!(plan(&Action::SetVideoTrack { id: Some(0) }, BASE).is_err());
    assert_eq!(plan(&Action::SetVideoTrack { id: None }, BASE).unwrap(), vec![Op::Set("vid", "auto".into())], "never 'no'");
}

#[test]
fn subtitle_style_maps_to_fixed_properties_and_refuses_bad_values() {
    let one = |a: Action| plan(&a, BASE);
    assert_eq!(one(Action::SetSubColor { color: "#FACC15".into() }).unwrap(), vec![Op::Set("sub-color", "#FACC15".into())]);
    assert_eq!(
        one(Action::SetSubBackColor { color: "#000000".into(), opacity: 0.5 }).unwrap(),
        vec![Op::Set("sub-back-color", "#80000000".into())]
    );
    assert_eq!(one(Action::SetSubBackColor { color: "#102030".into(), opacity: 9.0 }).unwrap(), vec![Op::Set("sub-back-color", "#FF102030".into())]);
    assert_eq!(one(Action::SetSubBorderStyle { boxed: true }).unwrap(), vec![Op::Set("sub-border-style", "background-box".into())]);
    assert_eq!(one(Action::SetSubBorderStyle { boxed: false }).unwrap(), vec![Op::Set("sub-border-style", "outline-and-shadow".into())]);
    assert_eq!(one(Action::SetSubFont { name: Some("Noto Sans JP".into()) }).unwrap(), vec![Op::Set("sub-font", "Noto Sans JP".into())]);
    assert_eq!(one(Action::SetSubFont { name: None }).unwrap(), vec![Op::Set("sub-font", default_sub_font().into())]);
    // Refused: not #RRGGBB, an extra mpv option smuggled in, control characters, empty or huge names, NaN.
    for bad in ["red", "#fff", "#GGGGGG", "#ffffff,sub-file=x", "ffffff", "#ffffff\n"] {
        assert!(one(Action::SetSubColor { color: bad.into() }).is_err(), "{bad:?}");
        assert!(one(Action::SetSubBackColor { color: bad.into(), opacity: 1.0 }).is_err(), "{bad:?}");
    }
    for bad in ["", "a\nb", "a\u{0}b", &"x".repeat(101)] {
        assert!(one(Action::SetSubFont { name: Some(bad.into()) }).is_err());
    }
    assert!(one(Action::SetSubBackColor { color: "#000000".into(), opacity: f64::NAN }).is_err());
    assert!(serde_json::from_str::<Action>(r##"{"action":"set_sub_color","color":"#ffffff"}"##).is_ok());
}

// ---- player extras: audio delay, frame step, zoom/pan/aspect, picture, screenshot ----

#[test]
fn audio_delay_is_checked_and_limited_to_five_seconds() {
    use anix_lib::embedded_mpv::Action;
    assert_eq!(plan(&Action::SetAudioDelay { seconds: 0.25 }, BASE).unwrap(), vec![Op::Set("audio-delay", "0.250".into())]);
    assert_eq!(plan(&Action::SetAudioDelay { seconds: 99.0 }, BASE).unwrap(), vec![Op::Set("audio-delay", "5.000".into())]);
    assert_eq!(plan(&Action::SetAudioDelay { seconds: -99.0 }, BASE).unwrap(), vec![Op::Set("audio-delay", "-5.000".into())]);
    assert!(plan(&Action::SetAudioDelay { seconds: f64::NAN }, BASE).is_err());
}

#[test]
fn frame_steps_are_fixed_commands() {
    use anix_lib::embedded_mpv::Action;
    assert_eq!(plan(&Action::FrameStep, BASE).unwrap(), vec![Op::Command(vec!["frame-step".into()])]);
    assert_eq!(plan(&Action::FrameBackStep, BASE).unwrap(), vec![Op::Command(vec!["frame-back-step".into()])]);
    assert_eq!(action(r#"{"action":"frame_step"}"#), Action::FrameStep);
}

#[test]
fn zoom_is_a_factor_turned_into_mpvs_log2_scale() {
    use anix_lib::embedded_mpv::Action;
    assert_eq!(plan(&Action::SetZoom { factor: 1.0 }, BASE).unwrap(), vec![Op::Set("video-zoom", "0.0000".into())]);
    assert_eq!(plan(&Action::SetZoom { factor: 2.0 }, BASE).unwrap(), vec![Op::Set("video-zoom", "1.0000".into())]);
    // Out of range values are clamped to 0.5 to 4.
    assert_eq!(plan(&Action::SetZoom { factor: 100.0 }, BASE).unwrap(), vec![Op::Set("video-zoom", "2.0000".into())]);
    assert_eq!(plan(&Action::SetZoom { factor: 0.0 }, BASE).unwrap(), vec![Op::Set("video-zoom", "-1.0000".into())]);
    assert!(plan(&Action::SetZoom { factor: f64::INFINITY }, BASE).is_err());
}

#[test]
fn pan_is_limited_to_the_video_size() {
    use anix_lib::embedded_mpv::Action;
    let ops = plan(&Action::SetPan { x: 0.25, y: -9.0 }, BASE).unwrap();
    assert_eq!(ops, vec![Op::Set("video-pan-x", "0.2500".into()), Op::Set("video-pan-y", "-1.0000".into())]);
    assert!(plan(&Action::SetPan { x: f64::NAN, y: 0.0 }, BASE).is_err());
}

#[test]
fn aspect_override_takes_only_fixed_values() {
    use anix_lib::embedded_mpv::Action;
    let aspect = |name: &str| plan(&action(&format!(r#"{{"action":"set_aspect","aspect":"{}"}}"#, name)), BASE).unwrap();
    assert_eq!(aspect("original"), vec![Op::Set("video-aspect-override", "-1".into())]);
    assert_eq!(aspect("16_9"), vec![Op::Set("video-aspect-override", "16:9".into())]);
    assert_eq!(aspect("4_3"), vec![Op::Set("video-aspect-override", "4:3".into())]);
    assert_eq!(aspect("21_9"), vec![Op::Set("video-aspect-override", "21:9".into())]);
    assert!(serde_json::from_str::<Action>(r#"{"action":"set_aspect","aspect":"2.35:1"}"#).is_err());
}

#[test]
fn picture_adjustments_are_whole_numbers_from_minus_100_to_100() {
    use anix_lib::embedded_mpv::Action;
    let ops = plan(&Action::SetPicture { brightness: 10.4, contrast: -500.0, saturation: 500.0, gamma: 0.0 }, BASE).unwrap();
    assert_eq!(
        ops,
        vec![
            Op::Set("brightness", "10".into()),
            Op::Set("contrast", "-100".into()),
            Op::Set("saturation", "100".into()),
            Op::Set("gamma", "0".into()),
        ]
    );
    assert!(plan(&Action::SetPicture { brightness: f64::NAN, contrast: 0.0, saturation: 0.0, gamma: 0.0 }, BASE).is_err());
}

#[test]
fn screenshot_carries_only_a_mode_and_a_name_hint() {
    use anix_lib::embedded_mpv::Action;
    let shot = Action::Screenshot { subtitles: true, name: "Frieren - Episode 3".into(), position: 754.2 };
    assert_eq!(
        plan(&shot, BASE).unwrap(),
        vec![Op::Screenshot { subtitles: true, name: "Frieren - Episode 3".into(), position: 754.2 }]
    );
    // A path is not a field of the action: an unknown field is ignored, never used.
    let sneaky = action(r#"{"action":"screenshot","subtitles":false,"name":"x","position":1,"path":"/etc/passwd"}"#);
    assert_eq!(plan(&sneaky, BASE).unwrap(), vec![Op::Screenshot { subtitles: false, name: "x".into(), position: 1.0 }]);
    let bad = Action::Screenshot { subtitles: true, name: "x".into(), position: f64::NAN };
    assert!(plan(&bad, BASE).is_err());
}

#[test]
fn stats_read_a_fixed_list_of_properties() {
    use anix_lib::embedded_mpv::inspect::{stats_from, STATS_PROPERTIES};
    let asked = std::cell::RefCell::new(Vec::new());
    let stats = stats_from(|name| {
        asked.borrow_mut().push(name.to_string());
        match name {
            "video-params/w" => Some("1920".into()),
            "video-params/h" => Some("1080".into()),
            "video-codec" => Some("h264".into()),
            "frame-drop-count" => Some("3".into()),
            "hwdec-current" => Some("no".into()),
            "container-fps" => Some("23.976".into()),
            "video-bitrate" => Some("2500000".into()),
            "demuxer-cache-duration" => Some("12.5".into()),
            "decoder-frame-drop-count" => Some("1".into()),
            _ => None,
        }
    });
    assert_eq!(stats.width, Some(1920));
    assert_eq!(stats.height, Some(1080));
    assert_eq!(stats.video_codec.as_deref(), Some("h264"));
    assert_eq!(stats.fps, Some(23.976));
    assert_eq!(stats.video_bitrate, Some(2_500_000.0));
    assert_eq!(stats.cache_seconds, Some(12.5));
    assert_eq!(stats.dropped_frames, Some(4));
    assert_eq!(stats.hwdec.as_deref(), Some("no"));
    assert_eq!(stats.audio_codec, None);
    assert!(asked.borrow().iter().all(|n| STATS_PROPERTIES.contains(&n.as_str())));
}

#[test]
fn chapters_are_read_from_the_chapter_list_only() {
    use anix_lib::embedded_mpv::inspect::chapters_from;
    let values = |name: &str| match name {
        "chapter-list/count" => Some("3".to_string()),
        "chapter-list/0/title" => Some("Intro".to_string()),
        "chapter-list/0/time" => Some("0.000000".to_string()),
        "chapter-list/1/title" => Some(String::new()),
        "chapter-list/1/time" => Some("90.5".to_string()),
        "chapter-list/2/time" => Some("nan".to_string()),
        _ => None,
    };
    let chapters = chapters_from(values);
    // A chapter without a usable time is dropped; an empty title stays empty.
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0].title, "Intro");
    assert_eq!(chapters[1].time, 90.5);
    // No count means no chapters, and a huge count is capped.
    assert!(chapters_from(|_| None).is_empty());
    let many = chapters_from(|n| if n == "chapter-list/count" { Some("100000".into()) } else if n.ends_with("/time") { Some("1".into()) } else { Some("c".into()) });
    assert_eq!(many.len(), 200);
}

#[test]
fn subtitle_line_jumps_take_only_one_step_either_way() {
    let seek = |direction| plan(&action(&format!(r#"{{"action":"sub_seek","direction":{direction}}}"#)), BASE);
    assert_eq!(seek(1).unwrap(), vec![Op::Command(vec!["sub-seek".into(), "1".into()])]);
    assert_eq!(seek(-1).unwrap(), vec![Op::Command(vec!["sub-seek".into(), "-1".into()])]);
    let step = |direction| plan(&action(&format!(r#"{{"action":"sub_step","direction":{direction}}}"#)), BASE);
    assert_eq!(step(1).unwrap(), vec![Op::Command(vec!["sub-step".into(), "1".into()])]);
    assert_eq!(step(-1).unwrap(), vec![Op::Command(vec!["sub-step".into(), "-1".into()])]);
    // Sub-step 0 is the line on screen (or the last one) starting now; a seek of 0 goes nowhere.
    assert_eq!(step(0).unwrap(), vec![Op::Command(vec!["sub-step".into(), "0".into()])]);
    assert!(seek(0).is_err(), "sub-seek 0 must be refused");
    // A big number would skip lines the viewer never saw.
    for direction in [2, -2, 100, i64::MAX, i64::MIN] {
        assert!(seek(direction).is_err(), "sub-seek {direction} must be refused");
        assert!(step(direction).is_err(), "sub-step {direction} must be refused");
    }
}

// ---- the render layer's sampling decision (what `layer.rs` calls) ----------------------------

#[test]
fn black_sampler_takes_a_sample_every_half_second_on_one_steady_clock() {
    // Arrange: a render loop drawing a frame every 100 ms.
    let start = std::time::Instant::now();
    let mut sampler = policy::BlackSampler::new(start);
    // Act
    let due: Vec<f64> = (0..20)
        .filter_map(|step| sampler.due(start + std::time::Duration::from_millis(step * 100)))
        .collect();
    // Assert: the clock keeps running between samples, so seconds grow instead of restarting.
    assert_eq!(due.len(), 4, "{due:?}");
    assert!(due.windows(2).all(|w| (w[1] - w[0] - 0.5).abs() < 0.01), "{due:?}");
    assert!(due[3] > 1.4, "{due:?}");
}

#[test]
fn black_sampler_switches_the_session_after_three_seconds_of_black() {
    let start = std::time::Instant::now();
    let mut sampler = policy::BlackSampler::new(start);
    let mut fired_at = None;
    for step in 0..60u64 {
        if let Some(now) = sampler.due(start + std::time::Duration::from_millis(step * 100)) {
            if sampler.observe(now, true, 10.0 + now) {
                fired_at = Some(now);
            }
        }
    }
    let at = fired_at.expect("a black picture for 3 s must switch the session");
    assert!((3.0..=3.6).contains(&at), "fired at {at}");
}

#[tokio::test]
async fn status_tells_the_page_whether_safe_mode_is_on() {
    // Not started through `main`, so safe mode is off; the field is the one the page reads to skip reopening screens.
    let status = serde_json::to_value(anix_lib::embedded_mpv::embedded_mpv_status().await).unwrap();
    assert_eq!(status["safe_mode"], false);
}
