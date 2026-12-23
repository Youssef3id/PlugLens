#!/bin/bash
# Installs PlugLens for this user, with an icon in the app menu. No sudo needed.
#   bash scripts/install-app.sh            install or update
#   bash scripts/install-app.sh --remove   uninstall (your saved settings are kept)
set -euo pipefail
cd "$(dirname "$0")/.."
data="${XDG_DATA_HOME:-$HOME/.local/share}"
program="$HOME/.local/bin/pluglens"
icon="$data/icons/hicolor/scalable/apps/pluglens.svg"
icon_png="$data/icons/hicolor/256x256/apps/pluglens.png"
entry="$data/applications/pluglens.desktop"

refresh_menu() {
  # An outdated cache hides new icons from some menus.
  if [[ -e "$data/icons/hicolor/icon-theme.cache" ]]; then
    gtk-update-icon-cache -f -t "$data/icons/hicolor" >/dev/null 2>&1 || true
  fi
  update-desktop-database "$data/applications" 2>/dev/null || true
  kbuildsycoca6 >/dev/null 2>&1 || true
}

if [[ "${1:-}" == --remove ]]; then
  rm -f "$program" "$icon" "$icon_png" "$entry"
  refresh_menu
  echo "PlugLens was removed."
  exit 0
fi

cargo="$(command -v cargo || echo "$HOME/.cargo/bin/cargo")"
[[ -x "$cargo" ]] || { echo "Rust is missing. Install it with: sudo pacman -S rust" >&2; exit 1; }
"$cargo" build --release

install -Dm755 target/release/pluglens "$program"
install -Dm644 assets/pluglens.svg "$icon"
install -Dm644 assets/pluglens-256.png "$icon_png"
mkdir -p "$(dirname "$entry")"
cat > "$entry" <<EOF
[Desktop Entry]
Type=Application
Name=PlugLens
Comment=Use the iPhone as a webcam, with preview and camera controls
Exec="$program"
Icon=pluglens
Terminal=false
Categories=AudioVideo;Video;
Keywords=webcam;camera;iphone;
StartupWMClass=pluglens
EOF
refresh_menu

echo "Done. Open \"PlugLens\" from the app menu."
[[ -e /dev/video10 ]] || echo "The virtual webcam is missing: run 'sudo bash scripts/setup-system.sh', then reboot."
