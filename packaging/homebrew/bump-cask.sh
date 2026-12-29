#!/usr/bin/env bash
# Write the cask for a release into a clone of the tap repo: this repo's template
# (notes-backdrop.rb, minus its header comment) with the release's version and sha256.
#
# Usage: packaging/homebrew/bump-cask.sh <version> <dmg> [tap-dir]
#   version  e.g. 1.0.0-beta.2 (a leading "v" is dropped)
#   dmg      the notarized, stapled DMG, whose sha256 goes in the cask
#   tap-dir  a clone of william-ricchiuti/homebrew-tap (default: $VW_TAP_DIR, else
#            ~/dev/homebrew-tap). Replaces <tap-dir>/Casks/notes-backdrop.rb.
#
# Once the cask is at a stable version, a pre-release (a version with a "-") is left out:
# everyone with the cask would get it. Nothing changes and the exit code is 0.
#
# It edits one file and doesn't commit or push. Then, in the tap:
#   brew style Casks/notes-backdrop.rb
#   git commit -am "notes-backdrop <version>" && git push
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
TEMPLATE="$HERE/notes-backdrop.rb"

if [[ $# -lt 2 || $# -gt 3 ]]; then
  sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//' >&2
  exit 64
fi
VERSION="${1#v}"
DMG="$2"
TAP="${3:-${VW_TAP_DIR:-$HOME/dev/homebrew-tap}}"

if ! [[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "error: '$VERSION' is not a version like 1.0.0 or 1.0.0-beta.2" >&2
  exit 64
fi
[[ -f "$DMG" ]] || { echo "error: $DMG not found" >&2; exit 1; }
[[ -d "$TAP" ]] || { echo "error: tap directory $TAP not found (clone william-ricchiuti/homebrew-tap)" >&2; exit 1; }

EXPECTED="Notes-Backdrop-$VERSION.dmg"
if [[ "$(basename "$DMG")" != "$EXPECTED" ]]; then
  echo "warning: $(basename "$DMG") isn't named $EXPECTED, which is what the cask downloads" >&2
fi

CASK="$TAP/Casks/notes-backdrop.rb"
mkdir -p "$TAP/Casks"
if [[ "$VERSION" == *-* && -f "$CASK" ]]; then
  CURRENT="$(sed -n 's/^  version "\([^"]*\)".*/\1/p' "$CASK" | head -n 1)"
  if [[ -n "$CURRENT" && "$CURRENT" != *-* ]]; then
    echo "==> the cask is at $CURRENT and $VERSION is a pre-release: left alone"
    exit 0
  fi
fi

SHA256="$(shasum -a 256 "$DMG" | cut -d' ' -f1)"
# Only the cask's own two-space-indented `version` and `sha256` lines.
sed -E -e '/^cask /,$!d' \
  -e "s/^  version \"[^\"]*\"/  version \"$VERSION\"/" \
  -e "s/^  sha256 \"[^\"]*\"/  sha256 \"$SHA256\"/" \
  "$TEMPLATE" >"$CASK"

grep -q "^  version \"$VERSION\"" "$CASK" || { echo "error: version line not updated in $CASK" >&2; exit 1; }
grep -q "^  sha256 \"$SHA256\"" "$CASK" || { echo "error: sha256 line not updated in $CASK" >&2; exit 1; }
echo "==> $CASK: version $VERSION, sha256 $SHA256"
