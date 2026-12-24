#!/bin/bash
# Installs the newest PlugLens release on this PC, or updates it.
#   curl -fsSL https://github.com/Youssef3id/PlugLens/releases/latest/download/install.sh | bash
#   bash install.sh --remove    uninstall
# It asks for your password, because the virtual webcam is a system driver.
set -euo pipefail
from="${PLUGLENS_FROM:-https://github.com/Youssef3id/PlugLens/releases/latest/download}"

main() {
  [[ $EUID -ne 0 ]] || { echo "Run this without sudo. It asks when it needs it." >&2; exit 1; }

  if [[ "${1:-}" == --remove ]]; then
    if command -v dpkg >/dev/null && dpkg -s pluglens >/dev/null 2>&1; then
      sudo apt-get purge -y pluglens
    else
      sudo rm -rf /usr/local/bin/pluglens /usr/local/share/pluglens /usr/local/share/licenses/pluglens \
        /usr/local/share/applications/pluglens.desktop \
        /usr/local/share/icons/hicolor/scalable/apps/pluglens.svg \
        /usr/local/share/icons/hicolor/256x256/apps/pluglens.png \
        /etc/modprobe.d/pluglens.conf /etc/modules-load.d/pluglens.conf
    fi
    echo "PlugLens was removed. The video libraries stay, because other programs may use them."
    exit 0
  fi

  [[ "$(uname -m)" == x86_64 ]] || { echo "There is no download for $(uname -m) yet. Build it: see the README." >&2; exit 1; }
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  # The package manager reads the file as another user.
  chmod 755 "$work"
  cd "$work"

  if command -v apt-get >/dev/null; then file=pluglens_amd64.deb; else file=pluglens-linux-x86_64.tar.gz; fi
  echo "Downloading PlugLens…"
  curl -fL --progress-bar -o "$file" "$from/$file"
  curl -fsSL -o SHA256SUMS "$from/SHA256SUMS"
  grep " $file\$" SHA256SUMS | sha256sum -c --quiet -

  if [[ "$file" == *.deb ]]; then
    sudo apt-get update
    sudo apt-get install -y "./$file"
    sudo apt-get install -y "linux-headers-$(uname -r)" || true
    # Loads the webcam now, and opens the firewall for Wi-Fi.
    sudo bash /usr/share/pluglens/setup-system.sh
  else
    sudo tar -xzf "$file" -C /usr/local --strip-components=1 --no-same-owner
    sudo bash /usr/local/share/pluglens/setup-system.sh
  fi
  echo
  echo "PlugLens is installed. Open it from the app menu."
}

# Only starts when the whole file has arrived.
main "$@"
