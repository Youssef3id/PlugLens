#!/bin/bash
# Builds the Android app and installs it on the phone on the cable, for testing.
#   bash scripts/android.sh             test build
#   bash scripts/android.sh --release   small and fast like in the store, signed with the test key
# On the phone: turn on USB debugging in the developer options, then allow this computer.
set -euo pipefail
cd "$(dirname "$0")/../android"
sdk="${ANDROID_HOME:-$HOME/Android/Sdk}"
[[ -d "$sdk/platforms" ]] || { echo "The Android SDK is missing in $sdk" >&2; exit 1; }
echo "sdk.dir=$sdk" > local.properties

if [[ "${1:-}" == --release ]]; then
  ./gradlew -q assembleRelease
  apk=app/build/outputs/apk/release/app-release-test.apk
  signer="$(ls -d "$sdk"/build-tools/*/ | sort -V | tail -1)apksigner"
  "$signer" sign --ks "$HOME/.android/debug.keystore" --ks-pass pass:android \
    --out "$apk" app/build/outputs/apk/release/app-release-unsigned.apk
else
  ./gradlew -q assembleDebug
  apk=app/build/outputs/apk/debug/app-debug.apk
fi

if ! adb get-state >/dev/null; then
  adb devices
  echo "Connect one phone with USB debugging on, and allow this computer on it." >&2
  exit 1
fi
adb install -r "$apk"
adb shell am start -n dev.pluglens.app/.MainActivity
