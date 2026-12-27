#!/usr/bin/env bash
# Remove Capture for the current user. Saved screenshots and recordings are kept.
set -euo pipefail
cd "$(dirname "$0")"

python3 -I shortcuts.py remove

python3 -I - <<'PY'
import ast, subprocess
current = subprocess.check_output(
    ["gsettings", "get", "org.gnome.shell", "enabled-extensions"], text=True).strip()
items = [] if current.startswith("@as") else ast.literal_eval(current)
if "capture@framma.dev" in items:
    items.remove("capture@framma.dev")
    subprocess.check_call(["gsettings", "set", "org.gnome.shell", "enabled-extensions", str(items)])
PY

rm -rf "$HOME/.local/share/gnome-shell/extensions/capture@framma.dev"
cargo uninstall --root "$HOME/.local" capture 2>/dev/null || rm -f "$HOME/.local/bin/capture"

if command -v flatpak >/dev/null; then
    flatpak permission-remove screenshot screenshot capture 2>/dev/null || true
fi

echo "Removed. Log out and back in to unload the extension."
