//! A second launch is recognised only from a clear answer of the session bus.

use anix_lib::system::second_launch::{is_second_launch, SINGLE_INSTANCE_NAME};

#[test]
fn a_name_with_an_owner_is_a_second_launch() {
    assert!(is_second_launch(Ok(true)));
}

#[test]
fn no_owner_or_a_bus_error_is_a_normal_start() {
    assert!(!is_second_launch(Ok(false)));
    assert!(!is_second_launch(Err("no session bus".into())));
}

#[test]
fn the_name_matches_the_plugin_for_this_identifier() {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let identifier = conf["identifier"].as_str().unwrap();
    assert_eq!(SINGLE_INSTANCE_NAME, format!("{identifier}.SingleInstance"));
}
