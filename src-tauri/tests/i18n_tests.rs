//! Backend text in the interface language: notifications, release-check lines, reminders and
//! the language a setting resolves to.

use anix_lib::i18n;
use anix_lib::models::Category;
use anix_lib::notifier::{Airing, ReleaseNotification};
use anix_lib::providers::languages::LanguagePrefs;
use anix_lib::release_check;
use anix_lib::reminders::Reminder;

fn notification(episodes: &[i32]) -> ReleaseNotification {
    ReleaseNotification {
        media_id: 7,
        title: "Frieren".to_string(),
        cover_image: None,
        episodes: episodes.iter().map(|&episode| Airing { media_id: 7, episode, airing_at: 0 }).collect(),
        note: None,
    }
}

#[test]
fn episode_out_in_french_and_english() {
    assert_eq!(notification(&[5]).body_in("fr"), "L’épisode 5 est disponible");
    assert_eq!(notification(&[5]).body_in("en"), "Episode 5 is out");
    assert_eq!(notification(&[5]).body(), "Episode 5 is out", "log lines stay English");
    assert_eq!(notification(&[3, 4]).body_in("de"), "Folgen 3 und 4 sind da");
    assert_eq!(notification(&[3, 4, 5]).body_in("fr"), "Les épisodes 3 à 5 sont disponibles");
}

#[test]
fn unknown_language_falls_back_to_english() {
    assert_eq!(notification(&[5]).body_in("xx"), "Episode 5 is out");
    assert_eq!(i18n::text("fr", "no_such_key"), "no_such_key", "a missing key shows as itself");
}

#[test]
fn release_check_lines() {
    assert_eq!(
        release_check::found_body_in("fr", 5, &Category::Sub, Some("en")),
        "L’épisode 5 est disponible — Audio japonais · sous-titres en anglais"
    );
    assert_eq!(
        release_check::found_body(5, &Category::Sub, Some("en")),
        "Episode 5 is out — Japanese audio · English subtitles"
    );
    let prefs = LanguagePrefs { sub: vec!["en".into(), "es".into()], dub: vec!["en".into()], ..LanguagePrefs::default() };
    assert_eq!(
        release_check::missing_body_in("es", 2, &Category::Sub, &prefs),
        "El episodio 2 ya se emitió, pero ninguna fuente lo tiene aún — subtítulos en inglés o español"
    );
    assert_eq!(
        release_check::missing_body(2, &Category::Sub, &prefs),
        "Episode 2 has aired, but no source has it yet — English or Spanish subtitles"
    );
}

#[test]
fn reminder_plurals() {
    let reminder = Reminder { media_id: 7, episode: 5, airing_at: 600, lead_minutes: 10 };
    assert_eq!(reminder.body_in("en", 540), "Episode 5 airs in 1 minute");
    assert_eq!(reminder.body_in("en", 0), "Episode 5 airs in 10 minutes");
    assert_eq!(reminder.body_in("de", 0), "Folge 5 läuft in 10 Minuten");
    assert_eq!(reminder.body_in("it", 540), "L’episodio 5 va in onda tra 1 minuto");
}

#[test]
fn language_setting_resolves() {
    let system = |v: &str| vec![None, None, Some(v.to_string())];
    assert_eq!(i18n::resolve(Some("ar"), &system("en_US.UTF-8")), "ar");
    assert_eq!(i18n::resolve(Some("system"), &system("pt_BR.UTF-8")), "pt");
    assert_eq!(i18n::resolve(None, &system("ja_JP.UTF-8")), "ja");
    assert_eq!(i18n::resolve(None, &system("nl_NL.UTF-8")), "en");
    assert_eq!(i18n::language_name("de", "ja"), "Japanisch");
    assert_eq!(i18n::resolve(None, &system("it_IT.UTF-8")), "it");
    assert_eq!(i18n::language_name("it", "en"), "inglese");
    assert_eq!(i18n::language_name("fr", "xx"), "xx", "unknown codes stay as written");
}

#[test]
fn every_language_has_every_text() {
    for lang in i18n::LANGUAGES {
        for key in ["episode_out", "found", "missing", "reminder_other", "tray_open", "tray_quit", "today"] {
            assert_ne!(i18n::text(lang, key), key, "{lang} {key}");
        }
    }
}

#[test]
fn system_language_follows_gettext_order() {
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |name: &str| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string())
    };
    let pick = |pairs| i18n::resolve(Some("system"), &i18n::system_languages(env(pairs)));
    assert_eq!(pick(&[("LANGUAGE", "fr:en"), ("LANG", "en_US.UTF-8")]), "fr");
    assert_eq!(pick(&[("LANGUAGE", "nl:de"), ("LANG", "en_US.UTF-8")]), "de", "unsupported entries are skipped");
    assert_eq!(pick(&[("LANGUAGE", "fr"), ("LC_ALL", "C"), ("LANG", "de_DE.UTF-8")]), "en", "C ignores LANGUAGE");
    assert_eq!(pick(&[("LANGUAGE", "fr")]), "en", "LANGUAGE needs a locale to apply");
    assert_eq!(pick(&[("LC_MESSAGES", "ru_RU.UTF-8"), ("LANG", "de_DE.UTF-8")]), "ru");
}

/// Keys for the play-failure headline, the failed-download notice and retry note, the file pickers and the
/// fatal database dialog.
const SHOWN_BY_COMMANDS: [&str; 26] = [
    "play_verify",
    "play_refused",
    "play_removed",
    "play_unreadable_host",
    "play_too_slow",
    "play_unreachable",
    "play_not_listed",
    "play_not_listed_dub",
    "play_other",
    "play_no_language",
    "play_unknown_provider",
    "download_failed",
    "download_retrying",
    "db_open_failed",
    "picker_download_folder",
    "picker_episode_files",
    "picker_episode_folder",
    "picker_video",
    "picker_save_backup",
    "picker_restore_backup",
    "picker_backup_files",
    "picker_save_report",
    "picker_text_files",
    "picker_save_collection",
    "picker_open_collection",
    "picker_collection_files",
];

#[test]
fn every_language_has_the_texts_commands_show() {
    for lang in i18n::LANGUAGES {
        for key in SHOWN_BY_COMMANDS {
            let text = i18n::text(lang, key);
            assert_ne!(text, key, "{lang} {key}");
            assert!(!text.trim().is_empty(), "{lang} {key}");
            // "Video" and "Text" are the same word in some languages.
            if lang != "en" && !["picker_video", "picker_text_files"].contains(&key) {
                assert_ne!(text, i18n::text("en", key), "{lang} {key} is still English");
            }
            // A placeholder in English must be kept by every translation.
            for name in ["{hosts}", "{wanted}", "{title}", "{episode}", "{name}", "{try}", "{tries}"] {
                assert_eq!(i18n::text("en", key).contains(name), text.contains(name), "{lang} {key} {name}");
            }
        }
    }
}

#[test]
fn play_failure_headline_follows_the_interface_language() {
    use anix_lib::providers::manager::{explain_failure, explain_failure_in, FailureKind};
    assert_eq!(
        explain_failure(&FailureKind::NotListed, &Category::Sub),
        "No installed extension has this episode.",
        "the English text other code and logs see is unchanged"
    );
    assert_eq!(explain_failure_in("en", &FailureKind::NotListed, &Category::Dub), "No installed extension has this episode in dub.");
    assert_eq!(explain_failure_in("fr", &FailureKind::Removed, &Category::Sub), "Le site a supprimé cette vidéo.");
    let hosts = explain_failure_in("ja", &FailureKind::UnreadableHost("host-a.example".into()), &Category::Sub);
    assert!(hosts.contains("host-a.example") && !hosts.contains("{hosts}"), "{hosts}");
}

#[test]
fn failed_download_title_is_translated() {
    assert_eq!(
        i18n::fill("en", "download_failed", &[("title", "Frieren"), ("episode", "3")]),
        "Download failed: Frieren, episode 3"
    );
    assert_eq!(
        i18n::fill("de", "download_failed", &[("title", "Frieren"), ("episode", "3")]),
        "Download fehlgeschlagen: Frieren, Folge 3"
    );
}
