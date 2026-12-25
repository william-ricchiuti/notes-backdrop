# shellcheck shell=bash
# Sourced by the tests here. Makes a throwaway repo holding the real packaging scripts, with
# stand-ins for the steps that need a Mac, certificates or the network. Runs on Linux and macOS.
# shellcheck disable=SC2034 # REPO, BIN and the rest are read by the tests
set -euo pipefail

SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
T="$(mktemp -d "${TMPDIR:-/tmp}/nb-test.XXXXXX")"
trap 'rm -rf "$T"' EXIT
REPO="$T/repo"
BIN="$T/bin"
LOG="$T/log"
FEED="$T/feed.xml"
FAILED=0
for v in $(env | sed -n 's/^\(VW_[A-Z_]*\)=.*/\1/p'); do unset "$v"; done
unset GH_TOKEN GITHUB_TOKEN

pass() { echo "ok    $1"; }
fail() {
  echo "FAIL  $1"
  sed 's/^/      | /' "$LOG" | tail -n 25
  FAILED=1
}
# run <what> <expected exit: 0 or 1> <text the output must hold> <command...>
run() {
  local what="$1" want="$2" text="$3" rc=0
  shift 3
  (cd "$REPO" && PATH="$BIN:$PATH" "$@") >"$LOG" 2>&1 || rc=$?
  ((rc == 0)) || rc=1
  if [[ "$rc" == "$want" ]] && grep -qF -- "$text" "$LOG"; then pass "$what"; else fail "$what (exit $rc, wanted $want and '$text')"; fi
}
check() {
  local what="$1"
  shift
  if "$@"; then pass "$what"; else fail "$what"; fi
}
finish_tests() {
  ((FAILED == 0)) || { echo "some tests failed"; exit 1; }
}
stub() { { echo '#!/bin/bash'; cat; } >"$1"; chmod +x "$1"; }

# feed <build>:<version>... writes the "published" feed, newest first.
feed() {
  local i
  {
    echo '<rss xmlns:sparkle="x"><channel>'
    for i in "$@"; do
      echo '<item>'
      echo "<sparkle:version>${i%%:*}</sparkle:version>"
      echo "<enclosure url=\"https://github.com/o/r/releases/download/v${i#*:}/Notes-Backdrop-${i#*:}.dmg\" sparkle:edSignature=\"sig\"/>"
      echo '</item>'
    done
    echo '</channel></rss>'
  } >"$FEED"
}

make_repo() {
  mkdir -p "$REPO/crates/app" "$BIN" "$T/sparkle/bin"
  cp -R "$SRC/packaging" "$REPO/packaging"
  # The one tool called by its full path.
  for f in release.sh make-appcast.sh; do
    sed 's|/usr/libexec/PlistBuddy|PlistBuddy|g' "$SRC/packaging/$f" >"$REPO/packaging/$f"
  done
  printf '[package]\nname = "notes-backdrop"\nversion = "1.0.0-beta.2"\n\n[features]\nupdater = []\n' >"$REPO/crates/app/Cargo.toml"
  echo 'lock' >"$REPO/Cargo.lock"
  printf '# Changelog\n\n## [1.0.0]\n\n- First stable version.\n\n## [1.0.0-beta.3]\n\n## [1.0.0-beta.2]\n\n- Old.\n' >"$REPO/CHANGELOG.md"
  echo 'dist/' >"$REPO/.gitignore"

  # The app is a folder whose Info.plist is key=value lines; the DMG is a copy of that file.
  stub "$REPO/packaging/build-app.sh" <<'S'
set -e
cd "$(dirname "$0")/.."
env >"${STUB_ENV:-/dev/null}"
. packaging/sparkle.env
. packaging/build-number.sh; vw_build_number "$PWD"
mkdir -p "dist/Notes Backdrop.app/Contents"
V="$(sed -n 's/^version = "\(.*\)"/\1/p' crates/app/Cargo.toml)"
printf '%s\n' "VWVersion=$V" "CFBundleVersion=$BUILD_NUMBER" "CFBundleShortVersionString=${V%%-*}" \
  "SUPublicEDKey=$SPARKLE_PUBLIC_ED_KEY" "SUFeedURL=$SPARKLE_FEED_URL" >"dist/Notes Backdrop.app/Contents/Info.plist"
echo "built"
S
  stub "$REPO/packaging/make-dmg.sh" <<'S'
V="$(sed -n 's/^VWVersion=//p' "$1/Contents/Info.plist")"
cp "$1/Contents/Info.plist" "$(dirname "$1")/Notes-Backdrop-$V.dmg"
S
  echo 'exit 0' | stub "$REPO/packaging/sign.sh"
  echo '[ -z "$STUB_NOTARY_FAILS" ]' | stub "$REPO/packaging/notarize.sh"
  echo 'exit 0' | stub "$REPO/packaging/notices.sh"
  echo "echo '$T/sparkle'" | stub "$REPO/packaging/fetch-sparkle.sh"
  # Adds one signed item on top, and records its arguments.
  stub "$T/sparkle/bin/generate_appcast" <<'S'
echo "$*" >"$STUB_ARGS"
W="${@: -1}"
[ "$1" = --ed-key-file ] && cat >/dev/null
cp "$W"/*.md "$STUB_ARGS.md" 2>/dev/null
CH=""; case "$*" in *"--channel beta"*) CH="<sparkle:channel>beta</sparkle:channel>";; esac
B="$(sed -n 's/^CFBundleVersion=//p' "$W"/*.dmg)"
{ echo '<rss xmlns:sparkle="x"><channel>'
  echo "<item><sparkle:version>$B</sparkle:version>$CH"
  echo "<enclosure url=\"$(basename "$W"/*.dmg)\" sparkle:edSignature=\"s\"/>"
  echo '</item>'
  [ -f "$W/appcast.xml" ] && grep -v -e '<rss' -e '</rss' "$W/appcast.xml"
  echo '</channel></rss>'; } >"$W/new"
mv "$W/new" "$W/appcast.xml"
S
  export STUB_ARGS="$T/generate-args" STUB_FEED="$FEED" STUB_NOTARY_FAILS=""

  stub "$BIN/PlistBuddy" <<'S'
sed -n "s/^${2#Print :}=//p" "$3"
S
  stub "$BIN/hdiutil" <<'S'
[ "$1" = attach ] || exit 0
while [ $# -gt 1 ]; do [ "$1" = -mountpoint ] && M="$2"; shift; done
mkdir -p "$M/Notes Backdrop.app/Contents" && cp "$1" "$M/Notes Backdrop.app/Contents/Info.plist"
S
  # `rmdir` of the mount point works on a Mac because detaching empties it.
  stub "$BIN/rmdir" <<'S'
rm -rf "$1"
S
  for t in lipo rustup cargo-about cargo xmllint; do echo 'exit 0' | stub "$BIN/$t"; done
  stub "$BIN/curl" <<'S'
case "$*" in *api.github.com*) printf '%s' "${STUB_API:-200}" ;; *) exit 22 ;; esac
S
  # gh: STUB_GH_OUT=1 means not logged in. STUB_RUNS maps "<workflow> <sha>" to a run line.
  : >"$T/runs"
  export STUB_RUNS="$T/runs"
  stub "$BIN/gh" <<'S'
case "$1 $2" in
  "auth status") [ -z "$STUB_GH_OUT" ] ;;
  "api repos/"*) [ -z "$STUB_RENAMED" ] && echo "${2#repos/}" || echo "someone/else" ;;
  "repo view" | "release view") echo '{}' ;;
  "release download") cp "$STUB_FEED" "${@: -1}" ;;
  "run list")
    [ ! -e "${STUB_RUNS_FAIL:-/nonexistent}" ] || exit 1
    while [ $# -gt 0 ]; do
      case "$1" in --workflow) W="$2" ;; --commit) C="$2" ;; esac
      shift
    done
    sed -n "s/^$W $C //p" "$STUB_RUNS" | head -n 1 ;;
esac
S
  git -C "$REPO" init -q -b main
  git -C "$REPO" config user.name t
  git -C "$REPO" config user.email t@example.com
  git -C "$REPO" config commit.gpgsign false
  git -C "$REPO" add -A
  git -C "$REPO" commit -qm one
  for i in 2 3 4 5; do git -C "$REPO" commit -q --allow-empty -m "$i"; done
  git -C "$REPO" update-ref refs/remotes/origin/main HEAD
  HEAD_SHA="$(git -C "$REPO" rev-parse HEAD)"
}
# ci <workflow> <commit> <status> <conclusion>
ci() { echo "$1 $2 $3 $4 https://example.com/run" >>"$STUB_RUNS"; }
ci_green() { : >"$STUB_RUNS"; ci ci.yml "$1" completed success; ci checks.yml "$1" completed success; }
