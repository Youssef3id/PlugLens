#!/bin/bash
# Puts PlugLens on the iPhone on the cable, signed with your own Apple ID. No Mac needed.
#   bash iphone.sh              install, update or renew (a free Apple ID needs this every 7 days)
#   bash iphone.sh FILE.ipa     the same with a file that you built yourself
# It uses xtool (https://github.com/xtool-org/xtool). Your Apple ID goes to xtool and Apple only.
set -euo pipefail
from="${PLUGLENS_FROM:-https://github.com/Youssef3id/PlugLens/releases/latest/download}"
home="${XDG_DATA_HOME:-$HOME/.local/share}/pluglens"

main() {
  [[ $EUID -ne 0 ]] || { echo "Run this without sudo." >&2; exit 1; }
  command -v usbmuxd >/dev/null || [[ -x /usr/sbin/usbmuxd ]] ||
    { echo "Install PlugLens on the PC first: it brings usbmuxd, which talks to the iPhone." >&2; exit 1; }
  mkdir -p "$home"

  xtool="$home/xtool"
  if [[ ! -x "$xtool" ]]; then
    echo "Downloading xtool…"
    curl -fL --progress-bar -o "$xtool.new" \
      "https://github.com/xtool-org/xtool/releases/latest/download/xtool-$(uname -m).AppImage"
    chmod +x "$xtool.new"
    mv "$xtool.new" "$xtool"
  fi
  # Runs without FUSE, which many systems no longer have.
  export APPIMAGE_EXTRACT_AND_RUN=1

  ipa="${1:-}"
  if [[ -z "$ipa" ]]; then
    ipa="$home/PlugLens.ipa"
    echo "Downloading PlugLens for the iPhone…"
    curl -fL --progress-bar -o "$ipa" "$from/PlugLens.ipa"
    curl -fsSL "$from/SHA256SUMS" | grep ' PlugLens.ipa$' | (cd "$home" && sha256sum -c --quiet -)
  fi

  if ! "$xtool" auth status 2>/dev/null | grep -qi "logged in"; then
    echo "Sign in with your Apple ID. With a free one, choose \"Password\"."
    "$xtool" auth login < /dev/tty
  fi

  echo "Unlock the iPhone, tap Trust, and close PlugLens on it if it is open."
  "$xtool" install --usb "$ipa"
  cat <<'NEXT'

Installed. The first time, do this on the iPhone:
  1. Settings > General > VPN & Device Management > your Apple ID > Trust
  2. iOS 16 and newer: Settings > Privacy & Security > Developer Mode > on, then restart
NEXT
}

main "$@"
