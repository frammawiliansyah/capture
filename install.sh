#!/usr/bin/env bash
# Build and install Capture for the current user.
set -euo pipefail
cd "$(dirname "$0")"

shortcuts=1
for arg in "$@"; do
    case $arg in
        --no-shortcuts) shortcuts=0 ;;
        *) echo "Usage: ./install.sh [--no-shortcuts]" >&2; exit 2 ;;
    esac
done

die() { echo "error: $*" >&2; exit 1; }

[ "$(id -u)" -ne 0 ] || die "run this as your normal user, not with sudo"

version=$(gnome-shell --version 2>/dev/null | grep -oE '[0-9]+' | head -n1 || true)
[ "$version" = 46 ] || die "GNOME Shell 46 is required (found: ${version:-none})"

packages=(build-essential pkg-config libgtk-4-dev wl-clipboard libnotify-bin
    gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-pipewire)
if command -v dpkg-query >/dev/null; then
    missing=()
    for package in "${packages[@]}"; do
        dpkg-query -W -f='${Status}' "$package" 2>/dev/null | grep -q 'ok installed' ||
            missing+=("$package")
    done
    if [ ${#missing[@]} -gt 0 ]; then
        echo "Installing missing packages: ${missing[*]}"
        sudo apt-get update
        sudo apt-get install -y "${missing[@]}"
    fi
else
    echo "Not a Debian based system. Make sure these are installed: ${packages[*]}"
fi

command -v cargo >/dev/null || die "Rust is required. Install it from https://rustup.rs"
rust=$(rustc --version | awk '{print $2}')
[ "$(printf '%s\n1.92.0\n' "$rust" | sort -V | head -n1)" = 1.92.0 ] ||
    die "Rust 1.92 or newer is required (found $rust). Run: rustup update"

cargo install --locked --path . --root "$HOME/.local" --force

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
    flatpak permission-set screenshot screenshot capture yes || true
fi

[ "$shortcuts" = 0 ] || python3 -I shortcuts.py add

echo "Installed. Log out and back in to load the GNOME Shell extension."
