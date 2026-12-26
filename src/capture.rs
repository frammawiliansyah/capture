//! Screenshots through xdg-desktop-portal, the fallback when the extension is absent.
use gtk4::{gio, glib, prelude::*};
use std::{cell::RefCell, path::PathBuf, rc::Rc};

const PORTAL: &str = "org.freedesktop.portal.Desktop";

/// `interactive` opens GNOME's own picker (needed for window capture).
/// Ok(None) means the user cancelled. The returned file is owned by the caller.
pub fn take(interactive: bool) -> Result<Option<PathBuf>, glib::Error> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    let sender = bus
        .unique_name()
        .unwrap_or_default()
        .trim_start_matches(':')
        .replace('.', "_");
    let token = format!("capture{}", std::process::id());
    let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");

    let main_loop = glib::MainLoop::new(None, false);
    let result = Rc::new(RefCell::new(None));
    let (ml, out) = (main_loop.clone(), result.clone());
    #[allow(deprecated)]
    let sub = bus.signal_subscribe(
        Some(PORTAL),
        Some("org.freedesktop.portal.Request"),
        Some("Response"),
        Some(&path),
        None,
        gio::DBusSignalFlags::NONE,
        move |_, _, _, _, _, params| {
            let code: u32 = params.child_value(0).get().unwrap_or(2);
            let vars = glib::VariantDict::new(Some(&params.child_value(1)));
            let uri = vars.lookup::<String>("uri").ok().flatten();
            *out.borrow_mut() = Some((code, uri));
            ml.quit();
        },
    );

    let options = glib::VariantDict::new(None);
    options.insert("handle_token", &token);
    options.insert("interactive", interactive);
    let args = glib::Variant::tuple_from_iter(["".to_variant(), options.end()]);
    bus.call_sync(
        Some(PORTAL),
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Screenshot",
        "Screenshot",
        Some(&args),
        None,
        gio::DBusCallFlags::NONE,
        -1,
        gio::Cancellable::NONE,
    )?;
    main_loop.run();
    #[allow(deprecated)]
    bus.signal_unsubscribe(sub);

    let response = result.borrow_mut().take();
    match response {
        Some((0, Some(uri))) => Ok(gio::File::for_uri(&uri).path()),
        Some((1, _)) => Ok(None),
        _ => Err(glib::Error::new(
            gio::IOErrorEnum::Failed,
            "the desktop portal refused the screenshot request",
        )),
    }
}
