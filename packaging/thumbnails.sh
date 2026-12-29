#!/bin/bash
# Redraws the settings window's preset and theme pictures with the app's own renderer,
# from a made-up graph (see crates/render/examples/thumbnails.rs), as JPEGs in
# crates/app/assets. Run it after changing how a look is drawn, and look at the result.
# Needs macOS (sips) or ImageMagick (convert). Label fonts are the machine's own, so
# the released pictures are best made on a Mac.
#
#   packaging/thumbnails.sh
set -euo pipefail
cd "$(dirname "$0")/.."
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
cargo run --release --locked -p vw-render --example thumbnails -- "$out"
for png in "$out"/presets/*.png "$out"/themes/*.png; do
  jpg="crates/app/assets/$(basename "$(dirname "$png")")/$(basename "$png" .png).jpg"
  if command -v sips >/dev/null; then
    sips -s format jpeg -s formatOptions 90 "$png" --out "$jpg" >/dev/null
  else
    convert "$png" -quality 90 "$jpg"
  fi
done
