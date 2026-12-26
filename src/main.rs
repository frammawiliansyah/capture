mod capture;
mod doc;
mod editor;
mod output;
mod overlay;
mod record;
mod shell;

use cairo::{Context, Format, ImageSurface};
use gtk4::{self as gtk, gio, glib, prelude::*};
use std::{
    error::Error,
    fs::File,
    path::{Path, PathBuf},
};

const USAGE: &str = "capture <area|window|full> [--clip]
capture record
capture edit <file.png>

  area    select a region, then click the thumbnail to annotate
  window  choose through the GNOME picker
  full    capture the whole screen
  record  record the screen, or stop the running recording
  --clip  copy to the clipboard only, without writing a file";

fn load(path: &Path) -> Result<ImageSurface, Box<dyn Error>> {
    Ok(ImageSurface::create_from_png(&mut File::open(path)?)?)
}

/// Take a screenshot, load it into memory and delete the temporary file.
fn grab(interactive: bool) -> Result<Option<ImageSurface>, Box<dyn Error>> {
    shell::dismiss();
    let shot = if interactive {
        None
    } else {
        shell::screenshot()
    };
    let path = match shot {
        Some(p) => p,
        None => match capture::take(interactive)? {
            Some(p) => p,
            None => return Ok(None),
        },
    };
    let image = load(&path);
    let _ = std::fs::remove_file(&path);
    image.map(Some)
}

fn crop(src: &ImageSurface, r: doc::Rect) -> Result<ImageSurface, Box<dyn Error>> {
    let out = ImageSurface::create(Format::ARgb32, r.w as i32, r.h as i32)?;
    let cr = Context::new(&out)?;
    cr.set_source_surface(src, -r.x, -r.y)?;
    cr.paint()?;
    drop(cr);
    Ok(out)
}

fn report(r: Result<(), Box<dyn Error>>) {
    if let Err(e) = r {
        eprintln!("capture: {e}");
        output::notify(&format!("Failed: {e}"));
    }
}

fn copy_only(img: &ImageSurface) -> Result<(), Box<dyn Error>> {
    output::copy(img)?;
    output::notify("Copied to clipboard");
    Ok(())
}

/// Save and copy, then offer the thumbnail. Returns the file when no thumbnail
/// is available, so the caller can fall back to opening the editor.
fn keep(img: &ImageSurface) -> Result<Option<PathBuf>, Box<dyn Error>> {
    // Save first so a clipboard failure never loses the capture.
    let path = output::save(img)?;
    report(output::copy(img));
    Ok((!shell::thumbnail(&path)).then_some(path))
}

fn full_or_window(image: &ImageSurface, clip: bool) {
    report(if clip {
        copy_only(image)
    } else {
        keep(image).map(|unshown| {
            if let Some(p) = unshown {
                output::notify(&format!("Saved and copied: {}", p.display()))
            }
        })
    });
}

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let clip = args.iter().any(|a| a == "--clip");
    let mode = args.first().map(String::as_str).unwrap_or("");
    if !["area", "window", "full", "edit", "record"].contains(&mode)
        || (mode == "edit" && args.len() < 2)
    {
        eprintln!("{USAGE}");
        return glib::ExitCode::FAILURE;
    }

    if mode == "record" {
        return record::run();
    }

    let image = match mode {
        "edit" => load(Path::new(&args[1])).map(Some),
        m => grab(m == "window"),
    };
    let image = match image {
        Ok(Some(i)) => i,
        Ok(None) => return glib::ExitCode::SUCCESS,
        Err(e) => {
            report(Err(e));
            return glib::ExitCode::FAILURE;
        }
    };

    if mode == "full" || mode == "window" {
        full_or_window(&image, clip);
        return glib::ExitCode::SUCCESS;
    }

    // Only captures are updated in place; other images are saved as a new file.
    let target = (mode == "edit")
        .then(|| PathBuf::from(&args[1]))
        .filter(|p| p.parent() == Some(output::screenshot_dir().as_path()));

    gtk::init().expect("cannot open the display");
    let app = gtk::Application::builder()
        .application_id("dev.framma.Capture")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let mode = mode.to_string();
    app.connect_activate(move |app| {
        if mode == "edit" {
            return editor::open(app, doc::Doc::new(image.clone()), target.clone());
        }
        let (app2, shot) = (app.clone(), image.clone());
        // Held so the app survives between closing the overlay and finishing up.
        let guard = std::cell::RefCell::new(Some(app.hold()));
        overlay::select(app, &image, None, move |choice| {
            let overlay::Choice::Area { area: rect, .. } = choice else {
                guard.borrow_mut().take();
                return;
            };
            let (app, shot, guard) = (app2.clone(), shot.clone(), guard.take());
            // Let the overlay disappear before the thumbnail slides in.
            glib::timeout_add_local_once(std::time::Duration::from_millis(80), move || {
                report(crop(&shot, rect).and_then(|img| {
                    if clip {
                        return copy_only(&img);
                    }
                    if let Some(path) = keep(&img)? {
                        editor::open(&app, doc::Doc::new(img), Some(path));
                    }
                    Ok(())
                }));
                drop(guard);
            });
        });
    });
    app.run_with_args::<&str>(&[])
}
