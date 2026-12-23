#!/bin/bash
# System packages and the virtual webcam device. Run with sudo, then reboot if it asks.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with: sudo bash $0" >&2; exit 1; }

pacman -S --needed --noconfirm usbmuxd dkms v4l2loopback-dkms v4l2loopback-utils gst-plugins-good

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
fi

echo; dkms status
if { ! lsmod | grep -q '^v4l2loopback' || modprobe -r v4l2loopback; } && modprobe v4l2loopback; then
  echo "Done. The webcam is called: $(cat /sys/class/video4linux/video10/name)"
else
  echo "Done. Reboot to finish, because the webcam is in use or the kernel was updated."
fi
