//! Webviews must not be able to ask for the camera or microphone.
#![cfg(target_os = "linux")]

use anix_lib::system::webview_privacy::{disable_media, is_media_request};
use gtk::glib::{self, prelude::*, translate::from_glib_full};

#[test]
fn denies_camera_and_microphone_requests() {
    assert!(is_media_request("WebKitUserMediaPermissionRequest"));
    assert!(is_media_request("WebKitDeviceInfoPermissionRequest"));
}

#[test]
fn leaves_other_requests_to_the_default() {
    assert!(!is_media_request("WebKitGeolocationPermissionRequest"));
    assert!(!is_media_request("WebKitNotificationPermissionRequest"));
}

#[test]
fn turns_off_media_stream_and_webrtc_in_the_settings() {
    // WebKitSettings needs no display; skip when this build does not link WebKitGTK.
    let sym = std::ffi::CString::new("webkit_settings_new").unwrap();
    let ptr = unsafe { libc::dlsym(libc::RTLD_DEFAULT, sym.as_ptr()) };
    if ptr.is_null() {
        return;
    }
    let new: unsafe extern "C" fn() -> *mut glib::gobject_ffi::GObject = unsafe { std::mem::transmute(ptr) };
    let settings: glib::Object = unsafe { from_glib_full(new()) };
    disable_media(&settings);
    assert!(!settings.property::<bool>("enable-media-stream"));
    assert!(!settings.property::<bool>("enable-webrtc"));
}
