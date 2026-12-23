#!/bin/bash
# Runs xtool with the Swift toolchain installed in the home folder.
# compat/ holds libncurses.so.6, which Arch only ships as libncursesw.so.6.
set -euo pipefail
swift_root="$HOME/.local/share/swift-6.4.4"
export PATH="$swift_root/usr/bin:$PATH"
export LD_LIBRARY_PATH="$swift_root/compat${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
cd "$(dirname "$0")/../ios"
exec "$HOME/.local/bin/xtool" "$@"
