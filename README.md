# Capture

A screenshot tool for GNOME on Wayland, modelled on the macOS screenshot experience.

- Select a region on a frozen screen
- A floating thumbnail appears in the bottom right corner; click it to annotate
- Arrow, box, ellipse, line, pen, highlight, text, pixelate and crop, with undo and redo
- Record an area or the whole screen, with optional microphone and system audio
- Every capture is saved to `~/Pictures/Screenshots` and copied to the clipboard

## Requirements

GNOME Shell 46, `libgtk-4-dev`, `wl-clipboard`, `libnotify-bin` and a Rust toolchain.

## Install

    ./install.sh

Log out and back in once so GNOME Shell loads the extension. Without the extension
Capture still works through the desktop portal, with a screen flash and no thumbnail.

## Usage

    capture area      select a region
    capture window    choose through the GNOME picker
    capture full      capture the whole screen
    capture record    open the recording bar, or stop the running recording
    capture edit FILE annotate an image

Add `--clip` to copy to the clipboard without writing a file.

To bind shortcuts, open Settings, Keyboard, Custom Shortcuts and use the full path,
for example `/home/you/.local/bin/capture area`. Ubuntu Dock already uses
Shift+Super+number, so free those first if you want them:

    gsettings set org.gnome.shell.extensions.dash-to-dock app-shift-hotkey-4 "[]"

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

## Security note

GNOME does not let applications capture the screen silently. The extension offers that
to the Capture binary only, identified by the path of the calling process. Any program
able to replace `~/.local/bin/capture` could use it.
