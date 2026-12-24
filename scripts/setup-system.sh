#!/bin/bash
# Installs the video libraries and the virtual webcam. Run with sudo.
# Knows Debian/Ubuntu, Arch, Fedora and openSUSE, and systems based on them.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with: sudo bash $0" >&2; exit 1; }

if command -v pacman >/dev/null; then
  # The webcam module is built for each installed kernel, which needs its headers.
  headers=()
  for base in /usr/lib/modules/*/pkgbase; do
    [[ -e "$base" ]] && headers+=("$(<"$base")-headers")
  done
  pacman -S --needed --noconfirm usbmuxd android-tools v4l2loopback-dkms "${headers[@]}" \
    gst-plugins-base gst-plugins-good gst-plugins-bad gst-libav gst-plugin-va
elif command -v apt-get >/dev/null; then
  apt-get update
  apt-get install -y usbmuxd adb v4l2loopback-dkms gstreamer1.0-plugins-base \
    gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-libav gstreamer1.0-x
  apt-get install -y "linux-headers-$(uname -r)" ||
    echo "Install the headers for your kernel if the webcam does not appear."
elif command -v dnf >/dev/null; then
  if ! dnf install -y usbmuxd android-tools akmod-v4l2loopback gstreamer1-plugins-base \
    gstreamer1-plugins-good gstreamer1-plugins-bad-free gstreamer1-plugin-libav; then
    echo "Fedora needs the RPM Fusion repositories for this: https://rpmfusion.org/Configuration" >&2
    exit 1
  fi
elif command -v zypper >/dev/null; then
  zypper --non-interactive install usbmuxd android-tools v4l2loopback-kmp-default gstreamer-plugins-base \
    gstreamer-plugins-good gstreamer-plugins-bad gstreamer-plugins-libav
else
  echo "Unknown system. Install usbmuxd, adb, v4l2loopback and the GStreamer plugins" >&2
  echo "(base, good, bad, libav) yourself, then run this again." >&2
  command -v usbmuxd >/dev/null && modinfo v4l2loopback >/dev/null 2>&1 || exit 1
fi

# Files from before the project was renamed.
rm -f /etc/modprobe.d/iphonecam.conf /etc/modules-load.d/iphonecam.conf

echo 'options v4l2loopback devices=1 video_nr=10 exclusive_caps=1 card_label="PlugLens Camera"' \
  > /etc/modprobe.d/pluglens.conf
echo v4l2loopback > /etc/modules-load.d/pluglens.conf

# Wi-Fi mode: let phones on home networks reach the app, which still checks their code.
if command -v ufw >/dev/null; then
  for network in 192.168.0.0/16 10.0.0.0/8 172.16.0.0/12; do
    ufw allow from "$network" to any port 7798 proto tcp comment PlugLens
  done
elif command -v firewall-cmd >/dev/null && firewall-cmd --state >/dev/null 2>&1; then
  firewall-cmd --permanent --add-port=7798/tcp && firewall-cmd --reload
fi

if { ! lsmod | grep -q '^v4l2loopback' || modprobe -r v4l2loopback; } && modprobe v4l2loopback; then
  echo "Done. The webcam is called: $(cat /sys/class/video4linux/video10/name)"
else
  echo "Done, but the webcam is not ready yet. Restart the PC."
  echo "If it is still missing then, Secure Boot may be blocking it:"
  echo "turn Secure Boot off, or enrol the key that DKMS made (mokutil --import)."
fi
