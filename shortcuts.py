#!/usr/bin/env python3
"""Add or remove the Capture keyboard shortcuts without touching other bindings."""
import ast
import os
import subprocess
import sys

MEDIA = "org.gnome.settings-daemon.plugins.media-keys"
BASE = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/"
BINARY = os.path.expanduser("~/.local/bin/capture")
SHORTCUTS = [
    ("capture-full", "<Shift><Super>3", "full"),
    ("capture-area", "<Shift><Super>4", "area"),
    ("capture-record", "<Shift><Super>5", "record"),
    ("capture-full-clip", "<Primary><Shift><Super>3", "full --clip"),
    ("capture-area-clip", "<Primary><Shift><Super>4", "area --clip"),
]


def gsettings(*args):
    return subprocess.check_output(["gsettings", *args], text=True).strip()


def value(schema, key):
    text = gsettings("get", schema, key)
    if text.startswith("@as"):
        return []
    return ast.literal_eval(text)


def entry(path):
    return f"{MEDIA}.custom-keybinding:{path}"


def add():
    paths = value(MEDIA, "custom-keybindings")
    taken = {value(entry(p), "binding"): value(entry(p), "command") for p in paths}
    for name, binding, mode in SHORTCUTS:
        command = f"{BINARY} {mode}"
        if binding in taken:
            if taken[binding] != command:
                print(f"Skipped {binding}: already used by {taken[binding]}")
            continue
        path = f"{BASE}{name}/"
        gsettings("set", entry(path), "name", f"Capture {mode}")
        gsettings("set", entry(path), "command", command)
        gsettings("set", entry(path), "binding", binding)
        if path not in paths:
            paths.append(path)
    gsettings("set", MEDIA, "custom-keybindings", str(paths))

    # Ubuntu Dock claims Shift+Super+number.
    dock = "org.gnome.shell.extensions.dash-to-dock"
    if dock in gsettings("list-schemas").split():
        for number in (3, 4, 5):
            gsettings("set", dock, f"app-shift-hotkey-{number}", "[]")


def remove():
    keep = []
    for path in value(MEDIA, "custom-keybindings"):
        if value(entry(path), "command").startswith(f"{BINARY} "):
            gsettings("reset-recursively", entry(path))
        else:
            keep.append(path)
    gsettings("set", MEDIA, "custom-keybindings", str(keep))
    dock = "org.gnome.shell.extensions.dash-to-dock"
    if dock in gsettings("list-schemas").split():
        for number in (3, 4, 5):
            gsettings("reset", dock, f"app-shift-hotkey-{number}")


if __name__ == "__main__":
    {"add": add, "remove": remove}[sys.argv[1]]()
