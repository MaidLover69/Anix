//! Whether this start is a second launch: another Anix already owns the single-instance plugin's
//! name on the session bus. The plugin (tauri-plugin-single-instance 2.4.5, without its `semver`
//! feature) owns `<identifier>.SingleInstance`. Asking the bus works in a Flatpak too, where every
//! `flatpak run` has its own process-id space and a marker's pid says nothing.

use std::sync::mpsc;
use std::time::Duration;

/// `identifier` of tauri.conf.json plus the plugin's suffix.
pub const SINGLE_INSTANCE_NAME: &str = "io.anix.app.SingleInstance";
const BUS_TIMEOUT: Duration = Duration::from_millis(1500);

/// A second launch only when the bus said the name has an owner; any error or silence means
/// "start normally".
pub fn is_second_launch(answer: Result<bool, String>) -> bool {
    answer.unwrap_or(false)
}

fn name_has_owner() -> Result<bool, String> {
    let connection = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
    let bus = zbus::blocking::fdo::DBusProxy::new(&connection).map_err(|e| e.to_string())?;
    let name = zbus::names::BusName::try_from(SINGLE_INSTANCE_NAME).map_err(|e| e.to_string())?;
    bus.name_has_owner(name).map_err(|e| e.to_string())
}

/// Whether this start hands over to a running Anix: never with a profile (it skips the
/// single-instance plugin). Asked once per process; `main` and `run` share the answer.
pub fn this_start() -> bool {
    static ANSWER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ANSWER.get_or_init(|| crate::profile::single_instance(crate::profile::active().as_deref()) && detect())
}

/// Asks the session bus, giving up after a short while.
pub fn detect() -> bool {
    let (send, receive) = mpsc::channel();
    let _ = std::thread::Builder::new().name("second-launch-check".into()).spawn(move || {
        let _ = send.send(name_has_owner());
    });
    is_second_launch(receive.recv_timeout(BUS_TIMEOUT).unwrap_or_else(|e| Err(e.to_string())))
}
