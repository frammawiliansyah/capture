# Capture

A screenshot tool for GNOME on Wayland, modelled on the macOS screenshot experience.

- Select a region on a frozen screen
- A floating thumbnail appears in the bottom right corner; click it to annotate
- Arrow, box, ellipse, line, pen, highlight, text, pixelate and crop, with undo and redo
- Record an area or the whole screen, with optional microphone and system audio
- Every capture is saved to `~/Pictures/Screenshots` and copied to the clipboard

## Requirements

- GNOME Shell 46 on Wayland (for example Ubuntu 24.04)
- Rust 1.92 or newer, from [rustup.rs](https://rustup.rs). The Rust in the Ubuntu archive is too old.
- git

## Install

    git clone https://github.com/frammawiliansyah/capture.git
    cd capture
    ./install.sh

Then log out and back in once so GNOME Shell loads the extension.

The installer asks for `sudo` only if system packages are missing. It builds
Capture into `~/.local/bin`, installs the GNOME Shell extension and adds these
shortcuts:

| Shortcut | Action |
| --- | --- |
| Shift+Super+3 | Capture the whole screen |
| Shift+Super+4 | Capture a region |
| Shift+Super+5 | Record the screen |
| Ctrl+Shift+Super+3 | Whole screen to clipboard only |
| Ctrl+Shift+Super+4 | Region to clipboard only |

On Ubuntu it also turns off the Dock shortcuts for Shift+Super+3, 4 and 5.
A shortcut that is already used by another custom binding is left alone.
Run `./install.sh --no-shortcuts` to skip all of this.

To update, run `git pull && ./install.sh`, then log out and back in.

## Uninstall

    ./uninstall.sh

Your screenshots and recordings are kept.

## Usage

    capture area      select a region
    capture window    choose through the GNOME picker
    capture full      capture the whole screen
    capture record    open the recording bar, or stop the running recording
    capture edit FILE annotate an image

Add `--clip` to copy to the clipboard without writing a file.

Recordings are saved as WebM in `~/Videos/Screencasts`. Stop with the timer in the
top bar or by running `capture record` again. Recording needs the extension.

## Editor keys

| Key | Action |
| --- | --- |
| A R O L P H T B C | Choose a tool |
| Enter | Save and copy |
| Ctrl+C, Ctrl+S | Copy, save |
| Ctrl+Z, Ctrl+Shift+Z | Undo, redo |
| Esc | Cancel |

Pixelated text can sometimes be recovered. Crop secrets out when it matters.

Without the extension Capture still takes screenshots through the desktop
portal, with a screen flash and no thumbnail.

## Known limitations

- Only GNOME Shell 46 is supported.
- On multiple monitors with different scale factors, region selection may be off.

## Security note

GNOME does not let applications capture the screen silently. The extension offers that
to the Capture binary only, identified by the path of the calling process. Any program
able to replace `~/.local/bin/capture` could use it.

## License

[MIT](LICENSE)
