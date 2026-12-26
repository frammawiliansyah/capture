//! Saving, clipboard and notifications.
use cairo::ImageSurface;
use gtk4::glib;
use std::{
    error::Error,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn png(s: &ImageSurface) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut buf = Vec::new();
    s.write_to_png(&mut buf)?;
    Ok(buf)
}

/// wl-copy keeps serving the clipboard after we exit, which a GTK app cannot do on Wayland.
pub fn copy(s: &ImageSurface) -> Result<(), Box<dyn Error>> {
    let data = png(s)?;
    let mut child = Command::new("wl-copy")
        .args(["--type", "image/png"])
        .stdin(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("wl-copy has no stdin")?
        .write_all(&data)?;
    if !child.wait()?.success() {
        return Err("wl-copy failed".into());
    }
    Ok(())
}

pub fn screenshot_dir() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Pictures)
        .unwrap_or_else(glib::home_dir)
        .join("Screenshots")
}

/// Replace an earlier capture. Writes beside it first so a failure keeps the original.
pub fn overwrite(s: &ImageSurface, path: &Path) -> Result<(), Box<dyn Error>> {
    let tmp = path.with_extension("png.part");
    fs::write(&tmp, png(s)?)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn save(s: &ImageSurface) -> Result<PathBuf, Box<dyn Error>> {
    let dir = screenshot_dir();
    fs::create_dir_all(&dir)?;
    let stamp = glib::DateTime::now_local()?.format("%Y-%m-%d at %H.%M.%S")?;
    let data = png(s)?;
    // create_new: never overwrite an earlier shot taken in the same second.
    for n in 1..100 {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!(" ({n})")
        };
        let path = dir.join(format!("Screenshot {stamp}{suffix}.png"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                f.write_all(&data)?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    Err("too many files with the same name".into())
}

pub fn notify(body: &str) {
    let _ = Command::new("notify-send")
        .args(["-a", "Capture", "-t", "2500", "Capture", body])
        .status();
}
