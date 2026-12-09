//! Keeps every Anix webview from asking for the camera or microphone. Anix needs neither, and
//! a request would show the desktop's camera permission dialog. WebKitGTK's media stream and
//! WebRTC support are turned off, and any media permission request that still arrives is denied.

use tauri::{AppHandle, Manager, WebviewWindow};

/// Whether a WebKit permission request (by its GObject type name) is for camera, microphone
/// or the list of capture devices.
pub fn is_media_request(type_name: &str) -> bool {
    matches!(type_name, "WebKitUserMediaPermissionRequest" | "WebKitDeviceInfoPermissionRequest")
}

/// Turns media stream and WebRTC off in a `WebKitSettings` object.
#[cfg(target_os = "linux")]
pub fn disable_media(settings: &gtk::glib::Object) {
    use gtk::glib::prelude::ObjectExt;
    for name in ["enable-media-stream", "enable-webrtc"] {
        // Older WebKitGTK versions lack some properties; setting a missing one would panic.
        if settings.find_property(name).is_some() {
            settings.set_property(name, false);
        }
    }
}

/// Applies the settings and the deny handler to a window's webview.
#[cfg(target_os = "linux")]
pub fn apply(window: &WebviewWindow) {
    use gtk::glib::prelude::*;
    let result = window.with_webview(|webview| {
        let view = webview.inner();
        // The view's "settings" property is write-only: reading it panics. Ask WebKit instead.
        match view_settings(view.upcast_ref::<gtk::glib::Object>()) {
            Some(settings) => disable_media(&settings),
            None => tracing::warn!("WebKit settings not found; media stream left as is"),
        }
        view.connect_local("permission-request", false, |args| {
            let request = args.get(1)?.get::<gtk::glib::Object>().ok()?;
            if !is_media_request(request.type_().name()) {
                return Some(false.to_value());
            }
            deny(&request);
            Some(true.to_value())
        });
    });
    if let Err(e) = result {
        tracing::warn!("Camera access could not be switched off for a webview: {}", e);
    }
}

/// Same for the window with this label, if it exists.
#[cfg(target_os = "linux")]
pub fn apply_to_label(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        apply(&window);
    }
}

#[cfg(not(target_os = "linux"))]
pub fn apply(_window: &WebviewWindow) {}

#[cfg(not(target_os = "linux"))]
pub fn apply_to_label(_app: &AppHandle, _label: &str) {}

/// The view's `WebKitSettings`, through `webkit_web_view_get_settings` (transfer none).
#[cfg(target_os = "linux")]
pub fn view_settings(view: &gtk::glib::Object) -> Option<gtk::glib::Object> {
    use gtk::glib::translate::{from_glib_none, ToGlibPtr};
    type GetFn = unsafe extern "C" fn(*mut gtk::glib::gobject_ffi::GObject) -> *mut gtk::glib::gobject_ffi::GObject;
    let name = std::ffi::CString::new("webkit_web_view_get_settings").ok()?;
    // SAFETY: the symbol takes a WebKitWebView and returns a borrowed WebKitSettings pointer,
    // which from_glib_none takes a new reference to. Only called with the webview wry gives us.
    unsafe {
        let ptr = libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr());
        if ptr.is_null() {
            return None;
        }
        let get = std::mem::transmute::<*mut libc::c_void, GetFn>(ptr);
        let settings = get(ToGlibPtr::<*mut gtk::glib::gobject_ffi::GObject>::to_glib_none(view).0);
        (!settings.is_null()).then(|| from_glib_none(settings))
    }
}

/// Calls `webkit_permission_request_deny`, looked up in the loaded WebKitGTK so no WebKit
/// bindings crate is needed.
#[cfg(target_os = "linux")]
fn deny(request: &gtk::glib::Object) {
    use gtk::glib::translate::ToGlibPtr;
    type DenyFn = unsafe extern "C" fn(*mut gtk::glib::gobject_ffi::GObject);
    let Ok(name) = std::ffi::CString::new("webkit_permission_request_deny") else { return };
    // SAFETY: looks a symbol up in the libraries already loaded; it takes the request object.
    unsafe {
        let ptr = libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr());
        if ptr.is_null() {
            tracing::warn!("A media permission request could not be denied explicitly");
            return;
        }
        let deny = std::mem::transmute::<*mut libc::c_void, DenyFn>(ptr);
        deny(ToGlibPtr::<*mut gtk::glib::gobject_ffi::GObject>::to_glib_none(request).0);
    }
}
