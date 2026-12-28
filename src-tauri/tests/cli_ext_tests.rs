//! `anix --cli ext`: switching, adding and removing extension lists through the registry (a local
//! list under ANIX_DEV_PLUGIN_REPOS), the test search states, the verify hand-off and the
//! `anix://verify/<id>` refusals. No network, no window.

mod english_ui;
mod plugin_support;

use anix_lib::cli::args::Ext;
use anix_lib::cli::ext::{changes_the_list, has_desktop, refuse_while_running, health_line, run_with, test_all, test_exit, verify, verify_link};
use anix_lib::cli::out::{Out, EXIT_FAILED, EXIT_NEEDS_VERIFY, EXIT_NOT_FOUND, EXIT_NO_EXTENSION, EXIT_OK, EXIT_USAGE};
use anix_lib::commands::plugins::{check_extension, claim_verification, pending_site_for, site_to_verify};
use anix_lib::plugins::health::PluginHealth;
use anix_lib::plugins::registry::{PluginRegistry, RegistryOptions, DEV_REPOS_ENV};
use english_ui::english_ui;
use plugin_support::NoSession;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;

/// The dev switch is process-wide: tests that read or change it take turns.
static DEV_SWITCH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const JSON: Out = Out { json: true };

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("anix-ext-test-{}-{}-{}", name, std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn registry() -> (PluginRegistry, PathBuf) {
    let dir = scratch("registry");
    let options = RegistryOptions { session: Arc::new(NoSession), ..RegistryOptions::default() };
    (PluginRegistry::open(dir.join("plugins"), options), dir)
}

fn plugin_source(search_body: &str) -> String {
    format!("class Provider {{ getSettings() {{ return {{ episodeServers: ['a'], supportsDub: false }}; }} async search(opts) {{ {} }} }}", search_body)
}

/// A local list with four extensions: one that finds a title, one that finds nothing, one that
/// fails, and one that only has dubs.
fn local_list() -> (String, PathBuf) {
    let dir = scratch("list");
    let entries = [("works", "return [{ id: '1', title: 'One Piece', url: 'x', subOrDub: 'sub', year: 1999 }];"), ("empty", "return [];"), ("broken", "throw new Error('the site changed');"), ("dubs", "return opts.dub ? [{ id: '1', title: 'One Piece', url: 'x', subOrDub: 'dub', year: 1999 }] : [];")];
    let mut index = Vec::new();
    for (id, body) in entries {
        std::fs::create_dir_all(dir.join("src").join(id)).unwrap();
        std::fs::write(dir.join("src").join(id).join("provider.js"), plugin_source(body)).unwrap();
        let languages = if id == "dubs" { serde_json::json!({ "dub": ["hi"] }) } else { serde_json::json!({ "sub": ["en"] }) };
        index.push(serde_json::json!({
            "languages": languages, "id": id, "name": format!("Site {}", id), "version": "1.0.0", "type": "onlinestream-provider",
            "language": "javascript", "lang": "en", "payloadURI": "plugins/provider.js"
        }));
    }
    std::fs::write(dir.join("index.json"), serde_json::to_vec(&index).unwrap()).unwrap();
    (format!("file://{}", dir.display()), dir)
}

fn never(_: &str) -> Result<(), String> {
    panic!("Anix must not be asked");
}

#[tokio::test]
async fn a_local_list_is_refused_without_the_dev_switch_and_managed_with_it() {
    english_ui();
    let _turn = DEV_SWITCH.lock().await;
    let (registry, home) = registry();
    let (link, list) = local_list();

    // Without the switch the same check as Settings applies: only https.
    std::env::remove_var(DEV_REPOS_ENV);
    std::env::remove_var("ANILILI_DEV_PLUGIN_REPOS");
    assert_eq!(run_with(&registry, Ext::Add(link.clone()), JSON, &never).await, EXIT_FAILED);
    assert!(registry.list_repos().is_empty());

    // With it the list is added through the registry.
    std::env::set_var(DEV_REPOS_ENV, "1");
    assert_eq!(run_with(&registry, Ext::Add(link.clone()), JSON, &never).await, EXIT_OK);
    std::env::remove_var(DEV_REPOS_ENV);
    let ids: Vec<String> = registry.list_plugins().into_iter().map(|p| p.id).collect();
    assert_eq!(ids, ["works", "empty", "broken", "dubs"]);
    assert_eq!(run_with(&registry, Ext::Add(link.clone()), JSON, &never).await, EXIT_FAILED, "the same list twice is refused");

    // Off and on, and an unknown or unsafe id is a usage error.
    assert_eq!(run_with(&registry, Ext::Off("empty".into()), JSON, &never).await, EXIT_OK);
    assert!(!registry.list_plugins().iter().find(|p| p.id == "empty").unwrap().enabled);
    assert_eq!(run_with(&registry, Ext::On("empty".into()), JSON, &never).await, EXIT_OK);
    assert!(registry.list_plugins().iter().find(|p| p.id == "empty").unwrap().enabled);
    assert_eq!(run_with(&registry, Ext::On("nope".into()), JSON, &never).await, EXIT_USAGE);
    assert_eq!(run_with(&registry, Ext::Off("../x".into()), JSON, &never).await, EXIT_USAGE);
    assert_eq!(run_with(&registry, Ext::List, JSON, &never).await, EXIT_OK);

    // Remove by an unknown name finds nothing; by an extension's id it removes the list it came from.
    assert_eq!(run_with(&registry, Ext::Remove("file:///nowhere".into()), JSON, &never).await, EXIT_NOT_FOUND);
    assert_eq!(registry.list_repos().len(), 1);
    assert_eq!(run_with(&registry, Ext::Remove("works".into()), JSON, &never).await, EXIT_OK);
    assert!(registry.list_repos().is_empty() && registry.list_plugins().is_empty());
    let _ = std::fs::remove_dir_all(home);
    let _ = std::fs::remove_dir_all(list);
}

#[tokio::test]
async fn the_test_search_reports_each_extension_in_order_and_exits_by_whether_one_works() {
    english_ui();
    let _turn = DEV_SWITCH.lock().await;
    let (registry, home) = registry();
    let (link, list) = local_list();
    std::env::set_var(DEV_REPOS_ENV, "1");
    registry.add_repo(&link).await.unwrap();
    std::env::remove_var(DEV_REPOS_ENV);
    registry.load_all().await;

    let ids: Vec<String> = ["works", "empty", "broken", "dubs"].iter().map(|s| s.to_string()).collect();
    let results = test_all(&registry, &ids, 2).await;

    assert_eq!(results.iter().map(|h| (h.id.as_str(), h.status.as_str())).collect::<Vec<_>>(), [("works", "ok"), ("empty", "empty"), ("broken", "error"), ("dubs", "ok")]);
    assert!(results[2].error.as_deref().unwrap_or_default().contains("the site changed"));
    assert_eq!(test_exit(&results), EXIT_OK);
    assert_eq!(test_exit(&results[1..3]), EXIT_FAILED);
    assert_eq!(health_line("en", &results[1]), "empty: found nothing");
    assert!(health_line("en", &results[2]).starts_with("broken: error (") );

    assert_eq!(run_with(&registry, Ext::Test(Some("works".into())), JSON, &never).await, EXIT_OK);
    assert_eq!(run_with(&registry, Ext::Test(Some("broken".into())), JSON, &never).await, EXIT_FAILED);
    assert_eq!(run_with(&registry, Ext::Test(Some("missing".into())), JSON, &never).await, EXIT_USAGE);
    for id in ids {
        registry.set_enabled(&id, false).await.unwrap();
    }
    assert_eq!(run_with(&registry, Ext::Test(None), JSON, &never).await, EXIT_NO_EXTENSION);
    let _ = std::fs::remove_dir_all(home);
    let _ = std::fs::remove_dir_all(list);
}

#[test]
fn every_test_state_has_its_own_line() {
    english_ui();
    let state = |status: &str, error: Option<&str>| PluginHealth { id: "x".into(), status: status.into(), latency_ms: 120, results: 1, error: error.map(String::from), checked_at_ms: 0 };
    assert_eq!(health_line("en", &state("ok", None)), "x: working (120 ms)");
    assert_eq!(health_line("en", &state("empty", None)), "x: found nothing");
    assert_eq!(health_line("en", &state("timeout", None)), "x: not responding");
    assert_eq!(health_line("en", &state("verification", None)), "x: needs Verify (anix --cli ext verify x)");
    assert_eq!(health_line("en", &state("error", Some("HTTP 500"))), "x: error (HTTP 500)");
    assert_eq!(health_line("fr", &state("empty", None)), "x : n’a rien trouvé");
}

#[tokio::test]
async fn verify_hands_the_link_to_anix_only_for_an_installed_extension_with_a_desktop() {
    english_ui();
    let _turn = DEV_SWITCH.lock().await;
    let (registry, home) = registry();
    let (link, list) = local_list();
    std::env::set_var(DEV_REPOS_ENV, "1");
    registry.add_repo(&link).await.unwrap();
    std::env::remove_var(DEV_REPOS_ENV);

    let asked = RefCell::new(Vec::new());
    let stub = |url: &str| {
        asked.borrow_mut().push(url.to_string());
        Ok(())
    };
    // A desktop: the link is handed over, and the limit is said plainly.
    let lines = verify(&registry, "works", true, &stub).unwrap();
    assert_eq!(asked.borrow().as_slice(), ["anix://verify/works"]);
    assert_eq!(verify_link("works"), "anix://verify/works");
    assert!(lines.iter().any(|l| l.contains("cannot fetch") && l.contains("anix://anime/<id>")), "{:?}", lines);

    // No desktop session: nothing is started; the user is told what to do.
    let failure = verify(&registry, "works", false, &stub).unwrap_err();
    assert_eq!(failure.code, EXIT_NEEDS_VERIFY);
    assert_eq!(failure.message, "Open Anix and play once from Site works.");
    assert_eq!(asked.borrow().len(), 1);

    // Unknown and unsafe ids never reach Anix.
    for id in ["nope", "../etc/passwd", "a b", "https://evil.example", ""] {
        assert_eq!(verify(&registry, id, true, &stub).unwrap_err().code, EXIT_USAGE, "{}", id);
    }
    assert_eq!(asked.borrow().len(), 1);

    // A hand-off that fails is reported.
    let failure = verify(&registry, "works", true, &|_| Err("no such file".to_string())).unwrap_err();
    assert_eq!((failure.code, failure.message.as_str()), (EXIT_FAILED, "Could not start Anix: no such file"));
    let _ = std::fs::remove_dir_all(home);
    let _ = std::fs::remove_dir_all(list);
}

#[test]
fn a_desktop_session_is_a_wayland_or_x_display() {
    assert!(has_desktop(|n| (n == "WAYLAND_DISPLAY").then(|| "wayland-1".to_string())));
    assert!(has_desktop(|n| (n == "DISPLAY").then(|| ":0".to_string())));
    assert!(!has_desktop(|_| None));
    assert!(!has_desktop(|_| Some(String::new())));
}

#[tokio::test]
async fn the_verify_link_refuses_ids_that_are_not_installed_switched_on_extensions() {
    let _turn = DEV_SWITCH.lock().await;
    let (registry, home) = registry();
    for id in ["", "../x", "a/b", "a.b", &"a".repeat(65), "https://evil.example/x"] {
        assert_eq!(site_to_verify(&registry, id).await.unwrap_err(), "Verify link: unknown", "{}", id);
    }
    assert_eq!(site_to_verify(&registry, "nobody").await.unwrap_err(), "Verify link: unknown");
    assert_eq!(anix_lib::error::code_for_message("Verify link: unknown"), "VERIFY-UNKNOWN");

    let (link, list) = local_list();
    std::env::set_var(DEV_REPOS_ENV, "1");
    registry.add_repo(&link).await.unwrap();
    std::env::remove_var(DEV_REPOS_ENV);
    registry.set_enabled("empty", false).await.unwrap();
    assert_eq!(site_to_verify(&registry, "empty").await.unwrap_err(), "Verify link: off");
    assert_eq!(anix_lib::error::code_for_message("Verify link: off"), "VERIFY-OFF");
    // The first step of a link only checks: an installed, switched-on extension gives its name and nothing starts.
    assert_eq!(check_extension(&registry, "works").unwrap().name, "Site works");
    assert_eq!(check_extension(&registry, "empty").unwrap_err(), "Verify link: off");
    let _ = std::fs::remove_dir_all(home);
    let _ = std::fs::remove_dir_all(list);
}

#[test]
fn the_site_a_check_is_waiting_on_is_the_one_the_extension_met() {
    let pending = vec![("a.example".to_string(), vec!["one".to_string()]), ("b.example".to_string(), vec!["two".to_string(), "three".to_string()])];
    assert_eq!(pending_site_for(&pending, "three").as_deref(), Some("b.example"));
    assert_eq!(pending_site_for(&pending, "one").as_deref(), Some("a.example"));
    assert_eq!(pending_site_for(&pending, "four"), None);
    assert_eq!(pending_site_for(&[], "one"), None);
}

#[test]
fn a_second_verify_link_for_the_same_extension_is_refused_while_the_first_is_open() {
    let first = claim_verification("one-ext").unwrap();
    assert_eq!(claim_verification("one-ext").err().as_deref(), Some("Verify link: busy"));
    assert!(claim_verification("other-ext").is_ok(), "another extension is not blocked");
    drop(first);
    assert!(claim_verification("one-ext").is_ok(), "released when the first ends");
}

#[tokio::test]
async fn verify_refuses_a_switched_off_extension_and_sends_nothing() {
    english_ui();
    let _turn = DEV_SWITCH.lock().await;
    let (registry, home) = registry();
    let (link, list) = local_list();
    std::env::set_var(DEV_REPOS_ENV, "1");
    registry.add_repo(&link).await.unwrap();
    std::env::remove_var(DEV_REPOS_ENV);
    registry.set_enabled("empty", false).await.unwrap();
    let failure = verify(&registry, "empty", true, &never).unwrap_err();
    assert_eq!(failure.code, EXIT_USAGE);
    assert!(failure.message.contains("switched off"), "{}", failure.message);
    let _ = std::fs::remove_dir_all(home);
    let _ = std::fs::remove_dir_all(list);
}

#[test]
fn changes_to_the_list_are_refused_while_anix_runs_but_reading_and_testing_are_not() {
    english_ui();
    for command in [Ext::On("a".into()), Ext::Off("a".into()), Ext::Add("l".into()), Ext::Remove("l".into()), Ext::Refresh] {
        assert!(changes_the_list(&command));
        let refusal = refuse_while_running(&command, true).expect("refused while running");
        assert_eq!(refusal.code, EXIT_FAILED);
        assert!(refusal.message.contains("Close Anix"), "{}", refusal.message);
        assert!(refuse_while_running(&command, false).is_none());
    }
    for command in [Ext::List, Ext::Test(None), Ext::Verify("a".into())] {
        assert!(refuse_while_running(&command, true).is_none());
    }
}
