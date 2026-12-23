#!/bin/bash
# Puts a caption above real iPhone screenshots, in the two sizes the App Store asks for.
#   bash scripts/store-screenshots.sh shot1.png "First caption" shot2.png "Second caption"
# The pictures land in docs/store/screenshots. Keep captions under about 28 letters.
set -euo pipefail
(( $# >= 2 && $# % 2 == 0 )) || { sed -n '2,4p' "$0" >&2; exit 2; }
out="$(dirname "$0")/../docs/store/screenshots"
mkdir -p "$out"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
n=0
while (( $# )); do
  shot="$1" caption="$2"
  shift 2
  n=$((n + 1))
  [[ "$(file -b --mime-type "$shot")" == image/png ]] || { echo "$shot is not a PNG picture" >&2; exit 1; }
  text="$(sed 's/&/\&amp;/g; s/</\&lt;/g; s/>/\&gt;/g' <<<"$caption")"
  data="$(base64 -w0 "$shot")"
  for size in 1284x2778 1206x2622; do
    w=${size%x*} h=${size#*x}
    cat > "$work/page.svg" <<SVG
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="$w" height="$h">
  <rect width="100%" height="100%" fill="#f7f4ee"/>
  <text x="50%" y="$((h * 9 / 100))" text-anchor="middle" font-family="Inter, sans-serif" font-weight="700"
    font-size="$((w * 6 / 100))" fill="#14171f">$text</text>
  <image x="$((w / 10))" y="$((h * 14 / 100))" width="$((w * 8 / 10))" height="$((h * 82 / 100))"
    preserveAspectRatio="xMidYMin meet" xlink:href="data:image/png;base64,$data"/>
</svg>
SVG
    # The App Store refuses pictures with transparency, hence the solid background.
    rsvg-convert --unlimited -b '#f7f4ee' "$work/page.svg" -o "$out/$n-$size.png"
    echo "$out/$n-$size.png"
  done
done
