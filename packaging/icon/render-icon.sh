#!/usr/bin/env bash
# Renders packaging/icon/icon.svg (the app icon's source) to packaging/icon/icon-1024.png
# with a transparent background, using headless Google Chrome. Then run
# packaging/icon/make-appiconset.sh for the Xcode sizes; the build scripts make the .icns.
# Env: CHROME overrides the Chrome binary.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
[[ -x "$CHROME" ]] || { echo "error: Chrome not found at $CHROME (set CHROME)" >&2; exit 1; }
TMP="$(mktemp -d "${TMPDIR:-/tmp}/nb-icon.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
printf '<html><body style="margin:0;background:transparent">%s</body></html>' "$(cat "$HERE/icon.svg")" >"$TMP/icon.html"
"$CHROME" --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 \
  --default-background-color=00000000 --window-size=1024,1024 \
  --screenshot="$HERE/icon-1024.png" "file://$TMP/icon.html" >/dev/null 2>&1
sips -g pixelWidth -g pixelHeight -g hasAlpha "$HERE/icon-1024.png" | tail -3
echo "wrote $HERE/icon-1024.png"
