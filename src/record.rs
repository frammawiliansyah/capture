//! The recording bar. The recording itself runs inside the GNOME Shell extension.
use crate::{
    output,
    overlay::{self, Choice},
    shell,
};
use gtk4::{self as gtk, gio, glib, prelude::*};
use std::{cell::RefCell, fs, rc::Rc, time::Duration};

fn settings() -> std::path::PathBuf {
    glib::user_config_dir().join("capture").join("audio")
}

fn fail(e: impl std::fmt::Display) {
    eprintln!("capture: {e}");
    output::notify(&format!("Failed: {e}"));
}

/// Round to whole, even sized desktop pixels, which video encoders prefer.
fn video_area(r: crate::doc::Rect) -> (i32, i32, i32, i32) {
    let even = |v: f64| (v.round() as i32) & !1;
    (
        r.x.round() as i32,
        r.y.round() as i32,
        even(r.w).max(16),
        even(r.h).max(16),
    )
}

pub fn run() -> glib::ExitCode {
    // The same shortcut stops a running recording.
    match shell::stop_recording() {
        Ok(true) => return glib::ExitCode::SUCCESS,
        Ok(false) => {}
        Err(e) => {
            fail(e);
            return glib::ExitCode::FAILURE;
        }
    }
    let shot = match crate::grab(false) {
        Ok(Some(s)) => s,
        Ok(None) => return glib::ExitCode::SUCCESS,
        Err(e) => {
            fail(e);
            return glib::ExitCode::FAILURE;
        }
    };

    gtk::init().expect("cannot open the display");
    let app = gtk::Application::builder()
        .application_id("dev.framma.Capture")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |app| {
        let saved = fs::read_to_string(settings()).unwrap_or_else(|_| "none".into());
        let audio = Rc::new(RefCell::new(saved.trim().to_string()));
        let guard = RefCell::new(Some(app.hold()));
        let choice_audio = audio.clone();
        overlay::select(app, &shot, Some(audio), move |choice| {
            let guard = guard.take();
            let audio = choice_audio.borrow().clone();
            // Give the overlay time to disappear before anything is captured.
            glib::timeout_add_local_once(Duration::from_millis(300), move || {
                match choice {
                    Choice::Area { desktop, .. } | Choice::Screen { desktop } => {
                        let _ = settings().parent().map(fs::create_dir_all);
                        let _ = fs::write(settings(), &audio);
                        if let Err(e) = shell::start_recording(video_area(desktop), &audio) {
                            fail(e);
                        }
                    }
                    Choice::Window => match crate::grab(true) {
                        Ok(Some(img)) => crate::full_or_window(&img, false),
                        Ok(None) => {}
                        Err(e) => fail(e),
                    },
                    Choice::Cancel => {}
                }
                drop(guard);
            });
        });
    });
    app.run_with_args::<&str>(&[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_area_is_even_and_not_degenerate() {
        let r = crate::doc::Rect {
            x: 10.4,
            y: 0.0,
            w: 301.0,
            h: 3.0,
        };
        assert_eq!(video_area(r), (10, 0, 300, 16));
    }
}
