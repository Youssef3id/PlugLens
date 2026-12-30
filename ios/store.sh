#!/bin/bash
# Makes the Xcode project of the App Store version. Needs a Mac with xcodegen.
set -euo pipefail
cd "$(dirname "$0")"
cp Info.plist Support/Store-Info.plist
/usr/libexec/PlistBuddy -c "Merge Support/Ads.plist" Support/Store-Info.plist
xcodegen generate --spec store.yml
