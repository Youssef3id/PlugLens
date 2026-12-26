#!/bin/bash
# Builds dist/PlugLens-Setup.exe. Runs in Git Bash on Windows; .github/workflows/ci.yml does it.
# Needs Rust, NSIS, and both GStreamer packages (runtime and development, MSVC x86_64).
#   GSTREAMER  their folder, for example /c/gstreamer/1.0/msvc_x86_64
#   CRT        a folder with Microsoft's vcruntime140.dll and msvcp140.dll
#   EXE        an already built pluglens.exe (optional)
set -euo pipefail
cd "$(dirname "$0")/.."
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
if [[ -z "${EXE:-}" ]]; then
  cargo build --release --locked
  EXE=target/release/pluglens.exe
fi
stage=dist/windows
rm -rf "$stage"
mkdir -p "$stage/bin" "$stage/lib/gstreamer-1.0"
cp "$EXE" "$stage/bin/pluglens.exe"
cp LICENSE assets/pluglens.ico "$stage/"
cp "$CRT"/{vcruntime140,vcruntime140_1,msvcp140}.dll "$stage/bin/"

# Only what PlugLens uses. GStreamer looks for plugins in ../lib next to its own library.
for plugin in app audioconvert audioresample autodetect coreelements d3d11 libav nvcodec pango \
  videoconvertscale videofilter videoparsersbad videotestsrc volume wasapi2 x264 x265; do
  cp "$GSTREAMER/lib/gstreamer-1.0/gst$plugin.dll" "$stage/lib/gstreamer-1.0/"
done

# And the libraries that these need, and the libraries that those need.
todo=("$stage"/bin/pluglens.exe "$stage"/lib/gstreamer-1.0/*.dll)
while ((${#todo[@]})); do
  next=()
  while read -r name; do
    if [[ -f "$GSTREAMER/bin/$name" && ! -f "$stage/bin/$name" ]]; then
      cp "$GSTREAMER/bin/$name" "$stage/bin/"
      next+=("$stage/bin/$name")
    fi
  done < <(grep -ahoE '[A-Za-z0-9_.+-]+\.dll' "${todo[@]}" | sort -u)
  todo=(${next[@]+"${next[@]}"})
done
du -sh "$stage"

makensis -V2 "-DVERSION=$version" packaging/windows.nsi
ls -lh dist/PlugLens-Setup.exe
