//! Client for the Capture GNOME Shell extension. Every call is best effort:
//! without the extension the app falls back to the desktop portal.
use gtk4::{gio, glib, prelude::*};
use std::path::{Path, PathBuf};

fn call(method: &str, args: Option<&glib::Variant>) -> Result<glib::Variant, glib::Error> {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?.call_sync(
        Some("org.gnome.Shell"),
        "/dev/framma/Capture",
        "dev.framma.Capture.Shell",
        method,
        args,
        None,
        gio::DBusCallFlags::NONE,
        10_000,
        gio::Cancellable::NONE,
    )
}

/// Full screen grab without the flash. None when the extension is not running.
pub fn screenshot() -> Option<PathBuf> {
    let reply = call("Screenshot", None).ok()?;
    reply.child_value(0).get::<String>().map(PathBuf::from)
}

/// Hide a visible thumbnail so it does not end up in the next shot.
pub fn dismiss() {
    let _ = call("Dismiss", None);
}

/// Returns false when no thumbnail could be shown.
pub fn thumbnail(path: &Path) -> bool {
    let Some(path) = path.to_str() else {
        return false;
    };
    call("ShowThumbnail", Some(&(path,).to_variant())).is_ok()
}

fn message(e: glib::Error) -> String {
    if e.matches(gio::DBusError::UnknownMethod) || e.matches(gio::DBusError::UnknownObject) {
        return "recording needs the Capture extension; log out and back in".into();
    }
    e.message().to_string()
}

/// Stops a running recording. Ok(false) when nothing was recording.
pub fn stop_recording() -> Result<bool, String> {
    let reply = call("StopRecording", None).map_err(message)?;
    Ok(reply.child_value(0).get::<bool>().unwrap_or(false))
}

/// Record a region given in desktop coordinates. `audio` is none, mic, system or both.
pub fn start_recording(area: (i32, i32, i32, i32), audio: &str) -> Result<(), String> {
    let (x, y, w, h) = area;
    call("StartRecording", Some(&(x, y, w, h, audio).to_variant()))
        .map(drop)
        .map_err(message)
}
