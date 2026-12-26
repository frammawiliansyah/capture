#!/usr/bin/env bash
# Build and install Capture for the current user. Requires Rust and libgtk-4-dev.
set -euo pipefail
cd "$(dirname "$0")"

cargo install --path . --root "$HOME/.local" --force

ext="$HOME/.local/share/gnome-shell/extensions/capture@framma.dev"
mkdir -p "$ext"
cp extension/capture@framma.dev/* "$ext/"

# Enable the extension without dropping the ones already enabled.
python3 -I - <<'PY'
import ast, subprocess
def get(key):
    return subprocess.check_output(["gsettings", "get", "org.gnome.shell", key], text=True).strip()
current = get("enabled-extensions")
items = [] if current.startswith("@as") else ast.literal_eval(current)
if "capture@framma.dev" not in items:
    items.append("capture@framma.dev")
    subprocess.check_call(["gsettings", "set", "org.gnome.shell", "enabled-extensions", str(items)])
PY
gsettings set org.gnome.shell disable-user-extensions false

# Portal fallback: allow screenshots without a prompt.
if command -v flatpak >/dev/null; then
    flatpak permission-set screenshot screenshot capture yes
fi

echo "Installed. Log out and back in to load the GNOME Shell extension."
