#!/bin/bash
# Builds dist/pluglens_VERSION_amd64.deb and a .tar.gz for other systems.
# It builds inside Ubuntu 22.04, because a program built there also runs on newer systems.
set -euo pipefail
cd "$(dirname "$0")/.."
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
mkdir -p dist

podman build -q -t pluglens-build - <<'IMAGE'
FROM docker.io/library/ubuntu:22.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
  build-essential pkg-config curl ca-certificates libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal
IMAGE

# The source is read-only; compiled files are kept in a volume so the next build is quick.
podman run --rm -v "$PWD:/src:ro" -v "$PWD/dist:/dist" -v pluglens-target:/target \
  -v pluglens-cargo:/root/.cargo/registry -e VERSION="$version" pluglens-build bash -euc '
  cd /src
  export PATH=/root/.cargo/bin:$PATH CARGO_TARGET_DIR=/target CARGO_HTTP_MULTIPLEXING=false
  cargo build --release --locked
  root=$(mktemp -d); chmod 755 "$root"
  install -Dm755 /target/release/pluglens "$root/usr/bin/pluglens"
  strip "$root/usr/bin/pluglens"
  install -Dm644 packaging/pluglens.desktop "$root/usr/share/applications/pluglens.desktop"
  install -Dm644 assets/pluglens.svg "$root/usr/share/icons/hicolor/scalable/apps/pluglens.svg"
  install -Dm644 assets/pluglens-256.png "$root/usr/share/icons/hicolor/256x256/apps/pluglens.png"
  install -Dm755 scripts/setup-system.sh "$root/usr/share/pluglens/setup-system.sh"
  install -Dm644 LICENSE "$root/usr/share/licenses/pluglens/LICENSE"
  tar -C "$root" --owner=0 --group=0 -czf "/dist/pluglens-$VERSION-linux-x86_64.tar.gz" usr

  install -d "$root/etc/modprobe.d" "$root/etc/modules-load.d" "$root/DEBIAN"
  echo "options v4l2loopback devices=1 video_nr=10 exclusive_caps=1 card_label=\"PlugLens Camera\"" \
    > "$root/etc/modprobe.d/pluglens.conf"
  echo v4l2loopback > "$root/etc/modules-load.d/pluglens.conf"
  printf "/etc/modprobe.d/pluglens.conf\n/etc/modules-load.d/pluglens.conf\n" > "$root/DEBIAN/conffiles"
  cat > "$root/DEBIAN/control" <<CONTROL
Package: pluglens
Version: $VERSION
Architecture: amd64
Maintainer: PlugLens <noreply@pluglens.invalid>
Section: video
Priority: optional
Depends: libc6 (>= 2.35), libgstreamer1.0-0 (>= 1.20), libgstreamer-plugins-base1.0-0, gstreamer1.0-plugins-base, gstreamer1.0-plugins-good, gstreamer1.0-plugins-bad, gstreamer1.0-libav, gstreamer1.0-x, usbmuxd, v4l2loopback-dkms, libegl1, libgl1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libwayland-egl1, libwayland-cursor0, libx11-6, libx11-xcb1, libxcursor1, libxi6
Recommends: adb
Description: Use an iPhone or Android phone as a high-quality webcam
 Up to 4K at 60 fps by USB cable or encrypted Wi-Fi, with a live preview
 and full control of the camera from the PC.
CONTROL
  cat > "$root/DEBIAN/postinst" <<"POSTINST"
#!/bin/sh
set -e
if ! modprobe v4l2loopback 2>/dev/null || [ ! -e /dev/video10 ]; then
  echo "PlugLens: restart the PC to finish setting up the webcam."
fi
POSTINST
  chmod 755 "$root/DEBIAN/postinst"
  dpkg-deb --build --root-owner-group "$root" "/dist/pluglens_${VERSION}_amd64.deb"
'
ls -lh dist
