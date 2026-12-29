#!/usr/bin/env bash
# One-command release of Notes Backdrop: the direct build (DMG + Sparkle appcast + Homebrew
# cask values) and, if its script exists, the Mac App Store package.
#
# Usage: packaging/release.sh <version> [--dry-run] [--no-appstore]
#
#   <version>      semver, e.g. 1.0.0 or 1.0.0-beta.2 (no leading "v")
#   --dry-run      build everything, but don't sign, notarize or upload. The version bump in
#                  crates/app/Cargo.toml and Cargo.lock is undone when the script exits, and
#                  the appcast is an unsigned test appcast.
#   --no-appstore  skip the App Store package (CI uses this; the App Store build needs
#                  different certificates).
#   --no-ci-check  release although CI hasn't passed on this commit (or can't be asked).
#   --prebuilt     don't compile: sign and package the "dist/Notes Backdrop.app" that
#                  build-app.sh made. For CI, where the build runs in a job without secrets.
#   --no-appcast   stop after the DMG; the feed is made separately (CI does this).
#   --bump-only    only set the version in crates/app/Cargo.toml and Cargo.lock, then stop
#                  (for releasing by tag: bump, commit, tag, push).
#
# If a real run fails, the version bump is undone too, so it can simply be run again.
#
# Real run needs (see docs/release-checklist.md, "One-time setup"):
#   the real SPARKLE_PUBLIC_ED_KEY in packaging/sparkle.env (checked first)
#   a "## [<version>]" section in CHANGELOG.md, a clean tree, HEAD on origin/main,
#   CI passed on HEAD, and a build number above every one in the published feed
#   VW_SIGN_IDENTITY                          "Developer ID Application: Name (TEAMID)"
#   VW_NOTARY_PROFILE, or VW_NOTARY_KEY_PATH + VW_NOTARY_KEY_ID + VW_NOTARY_ISSUER
#   a Sparkle key for make-appcast.sh: VW_SPARKLE_PRIVATE_KEY, VW_SPARKLE_KEY_FILE, or the
#   login Keychain (where sparkle-keys.sh puts it)
#   VW_PREVIOUS_APPCAST (optional): the current feed, if it can't be downloaded; or "none"
#   to start a new feed on purpose (first release only). Without it the feed history comes
#   from gh (logged in, able to see the repo) or a 200 from the feed URL; anything else stops.
#
# It uploads nothing. At the end it prints the git and `gh release` commands to run.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
PKG="$ROOT/packaging"
DIST="$ROOT/dist"
REPO="william-ricchiuti/notes-backdrop"
APP_TOML="crates/app/Cargo.toml"

usage() { sed -n '2,34p' "$0" | sed 's/^# \{0,1\}//'; }

VERSION=""
DRY_RUN=0
APPSTORE=1
CI_CHECK=1
PREBUILT=0
MAKE_APPCAST=1
BUMP_ONLY=0
for arg in "$@"; do
  case "$arg" in
    --dry-run) DRY_RUN=1 ;;
    --no-appstore) APPSTORE=0 ;;
    --no-ci-check) CI_CHECK=0 ;;
    --prebuilt) PREBUILT=1 ;;
    --no-appcast) MAKE_APPCAST=0 ;;
    --bump-only) BUMP_ONLY=1 ;;
    -h | --help) usage; exit 0 ;;
    -*) echo "error: unknown option $arg" >&2; usage >&2; exit 64 ;;
    *)
      if [[ -n "$VERSION" ]]; then echo "error: more than one version given" >&2; exit 64; fi
      VERSION="$arg"
      ;;
  esac
done
if [[ -z "$VERSION" ]]; then usage >&2; exit 64; fi
VERSION="${VERSION#v}"
if ! [[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "error: '$VERSION' is not a version like 1.0.0 or 1.0.0-beta.2" >&2
  exit 64
fi
TAG="v$VERSION"
DMG="$DIST/Notes-Backdrop-$VERSION.dmg"
APPCAST="$DIST/appcast.xml"
PRERELEASE=""
[[ "$VERSION" == *-* ]] && PRERELEASE="--prerelease"
# shellcheck source=sparkle.env
source "$PKG/sparkle.env"
# shellcheck source=feed.sh
source "$PKG/feed.sh"
# Only make-appcast.sh needs the Sparkle key. Take it out of the environment, so the build
# (dependencies' build scripts and proc macros) can't read it.
export -n VW_SPARKLE_PRIVATE_KEY 2>/dev/null || true
# The Sparkle feed lives on its own release (tag $SPARKLE_APPCAST_TAG), so its URL always
# exists, whatever the newest version release is (packaging/README.md, "Updates").
FEED_URL="https://github.com/$REPO/releases/download/$SPARKLE_APPCAST_TAG/appcast.xml"

step() { printf '\n==> [release] %s\n' "$*"; }
skip() { printf '    [dry-run] skipped: %s\n' "$*"; }
die() { echo "error: $*" >&2; exit 1; }
# This version's CHANGELOG section, up to the next "## [" heading or the trailing link
# definitions ("[1.0.0]: https://..."), which mean nothing in release notes.
changelog_section() {
  awk -v v="## [$VERSION]" 'index($0, v) == 1 {on=1; next} /^## \[/ || /^\[[^]]+\]: / {on=0} on' CHANGELOG.md
}
# A dry run reports what would stop a real one and carries on.
check_fail() {
  if ((DRY_RUN)); then echo "    warning (a real run stops here): $*"; else die "$*"; fi
}

SCRATCH="$(mktemp -d "${TMPDIR:-/tmp}/vw-release.XXXXXX")"
PREVIOUS_FEED="$SCRATCH/previous-appcast.xml"
BUMPED=0
# Undo the version bump after a dry run, and after a real run that failed: left in place, it
# would make the next try stop at "uncommitted changes".
finish() {
  local rc=$?
  if ((BUMPED && (DRY_RUN || rc != 0))); then
    cp "$SCRATCH/Cargo.toml.app" "$ROOT/$APP_TOML"
    cp "$SCRATCH/Cargo.lock" "$ROOT/Cargo.lock"
    echo "==> [release] restored $APP_TOML and Cargo.lock to $OLD_VERSION"
  fi
  rm -rf "$SCRATCH"
}
trap finish EXIT

if ((BUMP_ONLY && DRY_RUN)); then
  die "--bump-only and --dry-run don't go together"
fi
if ((BUMP_ONLY)); then
  echo "Notes Backdrop $VERSION: version bump only"
elif ((DRY_RUN)); then
  echo "Notes Backdrop $VERSION: DRY RUN (no signing, notarizing or uploading)"
else
  echo "Notes Backdrop $VERSION: release build"
fi

# ---------------------------------------------------------------------------------------
# 0. Preflight
# ---------------------------------------------------------------------------------------
step "preflight"
if ((!BUMP_ONLY)); then
  # First, before anything else: a release built with the placeholder key ships an app whose
  # updater is off for good (no later update can reach it).
  if [[ "$SPARKLE_PUBLIC_ED_KEY" == REPLACE_WITH_* ]]; then
    check_fail "SPARKLE_PUBLIC_ED_KEY in packaging/sparkle.env is still the placeholder; run packaging/sparkle-keys.sh and commit the public key (docs/release-checklist.md, A3)"
  else
    echo "    Sparkle public key: ${SPARKLE_PUBLIC_ED_KEY:0:8}..."
  fi
  for v in VW_SPARKLE_PUBLIC_KEY VW_SPARKLE_FEED_URL; do
    [[ -z "${!v:-}" ]] || check_fail "$v is set (a test override); a release must use packaging/sparkle.env"
  done
  if [[ "$SPARKLE_FEED_URL" != "$FEED_URL" ]]; then
    check_fail "SPARKLE_FEED_URL in packaging/sparkle.env is $SPARKLE_FEED_URL, but the appcast is published at $FEED_URL"
  fi
  # New builds, the appcast and the cask point at $REPO directly, so it has to exist under that
  # name (checked without following GitHub's redirects for renamed repositories).
  # Only a clear "no such repo" or "moved" is a reason to stop: GitHub also answers 403 or 429
  # when a shared address is over its anonymous limit.
  REPO_STATUS=""
  if command -v gh >/dev/null && gh auth status >/dev/null 2>&1; then
    # gh follows the redirect of a renamed repository, so compare the name it ends up with.
    if REPO_NAME="$(gh api "repos/$REPO" --jq .full_name 2>&1)"; then
      if [[ "$REPO_NAME" == "$REPO" ]]; then REPO_STATUS=200; else REPO_STATUS=301; fi
    elif [[ "$REPO_NAME" == *"HTTP 404"* ]]; then
      REPO_STATUS=404
    fi
  fi
  [[ -n "$REPO_STATUS" ]] ||
    REPO_STATUS="$(curl -s -o /dev/null -w '%{http_code}' "https://api.github.com/repos/$REPO" || true)"
  case "$REPO_STATUS" in
    200) echo "    GitHub repo $REPO exists" ;;
    301 | 404) check_fail "https://api.github.com/repos/$REPO answered $REPO_STATUS, not 200: rename the GitHub repo to $REPO first (Settings > General > Repository name)" ;;
    *) echo "    warning: couldn't check that the GitHub repo $REPO exists (GitHub answered ${REPO_STATUS:-nothing}); carrying on" ;;
  esac
  if ! grep -qF "## [$VERSION]" CHANGELOG.md; then
    check_fail "CHANGELOG.md has no '## [$VERSION]' section; move the Unreleased notes under it"
  elif [[ -z "$(changelog_section | tr -d '[:space:]')" ]]; then
    check_fail "CHANGELOG.md's '## [$VERSION]' section is empty; the release notes would be blank"
  else
    echo "    CHANGELOG.md has a [$VERSION] section"
  fi
fi
TOOLS=(hdiutil shasum git)
((PREBUILT)) || TOOLS+=(cargo rustup lipo)
for tool in "${TOOLS[@]}"; do
  command -v "$tool" >/dev/null || die "$tool not found"
done
DIRTY="$(git status --porcelain --untracked-files=no)"
if [[ -n "$DIRTY" ]]; then
  if ((DRY_RUN)); then
    echo "    warning: the working tree has uncommitted changes (fine for a dry run)"
  else
    die "the working tree has uncommitted changes; commit or stash them first"
  fi
fi
if ((!DRY_RUN && !BUMP_ONLY)); then
  [[ -n "${VW_SIGN_IDENTITY:-}" ]] || die "VW_SIGN_IDENTITY is not set (run packaging/sign.sh for help)"
  [[ -n "${VW_NOTARY_PROFILE:-}${VW_NOTARY_KEY_PATH:-}" ]] ||
    die "set VW_NOTARY_PROFILE (or VW_NOTARY_KEY_PATH/_ID/ISSUER); run packaging/notarize.sh for help"
  [[ -x "$PKG/make-appcast.sh" ]] || die "packaging/make-appcast.sh is missing; the Sparkle appcast can't be made"
  if git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
    echo "    note: tag $TAG already exists locally"
  fi
fi
if ((!BUMP_ONLY)); then
  # CFBundleVersion is the commit count, which only rises along main (build-number.sh).
  # shellcheck source=build-number.sh
  source "$PKG/build-number.sh"
  if BUILD_ERR="$(vw_build_number "$ROOT" 2>&1)"; then
    vw_build_number "$ROOT"
    echo "    build number (CFBundleVersion): $BUILD_NUMBER"
  else
    printf '%s\n' "$BUILD_ERR" | sed 's/^/    /'
    check_fail "the build number can't be trusted (above)"
    # Dry run: build anyway, from whatever commit this is.
    export VW_BUILD_FROM_ANY_COMMIT=1
  fi
  # Both would end up in the app; build-app.sh takes them for local tests.
  for v in VW_BUILD_NUMBER VW_VERSION; do
    [[ -z "${!v:-}" ]] || check_fail "$v is set (a test override); unset it for a release"
  done
  # Sparkle offers an update only when its CFBundleVersion is higher than the installed one. A
  # lower number would never be offered to anyone; read the feed now, before the long build.
  if vw_fetch_feed "$REPO" "$SPARKLE_APPCAST_TAG" "$FEED_URL" "$PREVIOUS_FEED" 2>"$SCRATCH/feed-error"; then
    if [[ -f "$PREVIOUS_FEED" ]]; then
      PUBLISHED_BUILD="$(vw_feed_highest_build "$PREVIOUS_FEED")"
      if [[ -n "${BUILD_NUMBER:-}" ]] && ((BUILD_NUMBER <= PUBLISHED_BUILD)); then
        check_fail "build number $BUILD_NUMBER isn't higher than $PUBLISHED_BUILD, the highest in the published feed, so Sparkle would never offer this release. Release from an up-to-date main"
      else
        echo "    published feed: highest build number $PUBLISHED_BUILD"
      fi
    fi
  else
    check_fail "$(cat "$SCRATCH/feed-error")"
  fi
  # The tests don't run here, so CI has to have run them on this commit.
  if ((!CI_CHECK)); then
    echo "    warning: --no-ci-check: not asking whether CI passed on this commit"
  elif "$PKG/ci-green.sh"; then
    echo "    CI passed"
  else
    check_fail "CI hasn't passed on this commit (above). Wait for it or fix it; --no-ci-check releases anyway"
  fi
  if ((APPSTORE)) && [[ -s "$PKG/appstore/marketing-version" ]]; then
    echo "    App Store version: $(tr -d '[:space:]' <"$PKG/appstore/marketing-version") (raise it in packaging/appstore/marketing-version if the store already has it)"
  fi
  # Licence notices shipped in the app and the DMG (packaging/notices.sh). The version CI
  # installs (.github/workflows/*.yml, CARGO_ABOUT_VERSION); other versions may word the
  # output differently and fail the check.
  CARGO_ABOUT_VERSION=0.9.3
  if ((PREBUILT)); then
    echo "    licence notices: checked where the app was built"
  elif command -v cargo-about >/dev/null; then
    if "$PKG/notices.sh" --check; then
      echo "    THIRD-PARTY-NOTICES.txt is up to date"
    else
      check_fail "THIRD-PARTY-NOTICES.txt is out of date; run packaging/notices.sh and commit it"
    fi
  else
    # A real release must not ship notices that no longer match Cargo.lock.
    check_fail "cargo-about isn't installed, so THIRD-PARTY-NOTICES.txt can't be checked (cargo install --locked cargo-about --version $CARGO_ABOUT_VERSION --features cli)"
  fi
fi

# ---------------------------------------------------------------------------------------
# 1. Version bump
# ---------------------------------------------------------------------------------------
step "version $VERSION in $APP_TOML"
OLD_VERSION="$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$APP_TOML" | head -n 1)"
[[ -n "$OLD_VERSION" ]] || die "could not read the version from $APP_TOML"
if [[ "$OLD_VERSION" == "$VERSION" ]]; then
  echo "    already $VERSION"
else
  ((!PREBUILT)) || die "--prebuilt needs $APP_TOML to say $VERSION already (it says $OLD_VERSION)"
  cp "$APP_TOML" "$SCRATCH/Cargo.toml.app"
  cp Cargo.lock "$SCRATCH/Cargo.lock"
  BUMPED=1
  # Only the first `version =` line, which is [package].
  sed "1,/^version[[:space:]]*=/s/^version[[:space:]]*=.*/version = \"$VERSION\"/" "$SCRATCH/Cargo.toml.app" >"$APP_TOML"
  # Rewrite the workspace member's entry in Cargo.lock, nothing else.
  cargo update --offline --workspace >/dev/null 2>&1 || cargo update --workspace >/dev/null
  echo "    $OLD_VERSION -> $VERSION"
fi
if ((BUMP_ONLY)); then
  cat <<EOF

Next:
   git commit -am "chore(release): $VERSION"
   git tag -a $TAG -m "Notes Backdrop $VERSION"
   git push origin HEAD $TAG      # starts .github/workflows/release.yml
EOF
  exit 0
fi

# ---------------------------------------------------------------------------------------
# 2. Build the direct app (universal, with the Sparkle updater)
# ---------------------------------------------------------------------------------------
FEATURES=""
if awk '/^\[features\]/{f=1;next} /^\[/{f=0} f && /^updater[[:space:]]*=/{found=1} END{exit !found}' "$APP_TOML"; then
  FEATURES="updater"
else
  if ((DRY_RUN)); then
    echo "    warning: $APP_TOML has no 'updater' feature yet; building without Sparkle"
  else
    die "$APP_TOML has no 'updater' feature; the direct build must include Sparkle"
  fi
fi
APP="$DIST/Notes Backdrop.app"
if ((PREBUILT)); then
  step "use the app already built in dist/"
  [[ -f "$APP/Contents/Info.plist" ]] || die "$APP not found; run packaging/build-app.sh first"
  # Sign only what this commit says it is.
  while read -r key want; do
    got="$(/usr/libexec/PlistBuddy -c "Print :$key" "$APP/Contents/Info.plist" 2>/dev/null || true)"
    [[ "$got" == "$want" ]] || die "$APP has $key '$got', not '$want'"
  done <<EOF
VWVersion $VERSION
CFBundleVersion ${BUILD_NUMBER:-}
SUFeedURL $SPARKLE_FEED_URL
SUPublicEDKey $SPARKLE_PUBLIC_ED_KEY
EOF
  echo "    version, build number, feed and key match this commit"
else
  step "build the direct app (features: ${FEATURES:-default})"
  VW_FEATURES="$FEATURES" "$PKG/build-app.sh"
fi

# ---------------------------------------------------------------------------------------
# 3. Sign
# ---------------------------------------------------------------------------------------
step "sign the app"
if ((DRY_RUN)); then
  skip "packaging/sign.sh (Developer ID, hardened runtime)"
else
  "$PKG/sign.sh" "$APP"
fi
BUILD="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$APP/Contents/Info.plist")"

# ---------------------------------------------------------------------------------------
# 3b. Notarize and staple the app itself, so the copy in /Applications (from the DMG,
#     Homebrew or a Sparkle update) carries its own ticket and passes Gatekeeper offline.
# ---------------------------------------------------------------------------------------
step "notarize and staple the app"
if ((DRY_RUN)); then
  skip "packaging/notarize.sh \"$APP\" (zip, notarytool submit --wait, staple the .app)"
else
  "$PKG/notarize.sh" "$APP"
fi

# ---------------------------------------------------------------------------------------
# 4. DMG (make-dmg.sh signs it when VW_SIGN_IDENTITY is set)
# ---------------------------------------------------------------------------------------
step "make the DMG"
if ((DRY_RUN)); then
  env -u VW_SIGN_IDENTITY "$PKG/make-dmg.sh" "$APP"
else
  "$PKG/make-dmg.sh" "$APP"
fi
[[ -f "$DMG" ]] || die "expected $DMG"

# ---------------------------------------------------------------------------------------
# 5. Notarize and staple
# ---------------------------------------------------------------------------------------
step "notarize and staple the DMG"
if ((DRY_RUN)); then
  skip "packaging/notarize.sh $DMG"
else
  "$PKG/notarize.sh" "$DMG"
fi

NOTES="$DIST/release-notes-$VERSION.md"
changelog_section >"$NOTES"
grep -q '[^[:space:]]' "$NOTES" || echo "Notes Backdrop $VERSION" >"$NOTES"

# The checksum is taken after stapling: stapling changes the file.
SHA256="$(shasum -a 256 "$DMG" | cut -d' ' -f1)"
DMG_BYTES="$(wc -c <"$DMG" | tr -d ' ')"

# ---------------------------------------------------------------------------------------
# 6. Sparkle appcast
# ---------------------------------------------------------------------------------------
# Interface (agreed in packaging/README.md):
#   packaging/make-appcast.sh <dmg> <version> [--out <file>] [--unsigned]
step "Sparkle appcast"
write_test_appcast() {
  # Stand-in for a dry run before make-appcast.sh exists. NOT for publishing: no EdDSA
  # signature, so Sparkle would refuse the update.
  local short build url
  short="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP/Contents/Info.plist")"
  build="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$APP/Contents/Info.plist")"
  url="https://github.com/$REPO/releases/download/$TAG/Notes-Backdrop-$VERSION.dmg"
  cat >"$APPCAST" <<XML
<?xml version="1.0" encoding="utf-8"?>
<!-- TEST APPCAST from a release.sh dry run: unsigned, do not publish. -->
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>Notes Backdrop</title>
    <item>
      <title>Version $VERSION</title>
      <pubDate>$(LC_ALL=C date -u '+%a, %d %b %Y %H:%M:%S +0000')</pubDate>
      <sparkle:version>$build</sparkle:version>
      <sparkle:shortVersionString>$short</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>13.0</sparkle:minimumSystemVersion>
      <enclosure url="$url" length="$DMG_BYTES" type="application/octet-stream"/>
    </item>
  </channel>
</rss>
XML
}
# make-appcast.sh adds the new item on top of whatever is already at --out, so never start
# from a leftover file: a real run starts from the published feed (its signed items are the
# update history) or, for the very first release, from nothing.
rm -f "$APPCAST"
if ((!MAKE_APPCAST)); then
  echo "    skipped (--no-appcast)"
elif [[ -x "$PKG/make-appcast.sh" ]]; then
  if ((DRY_RUN)); then
    echo "    dry run: a new, unsigned feed holding just this version"
    "$PKG/make-appcast.sh" "$DMG" "$VERSION" --out "$APPCAST" --unsigned
  else
    [[ ! -f "$PREVIOUS_FEED" ]] || cp "$PREVIOUS_FEED" "$APPCAST"
    VW_SPARKLE_PRIVATE_KEY="${VW_SPARKLE_PRIVATE_KEY:-}" \
      "$PKG/make-appcast.sh" "$DMG" "$VERSION" --out "$APPCAST" --notes "$NOTES"
  fi
else
  # Only reachable in a dry run; the preflight stops a real run.
  echo "    packaging/make-appcast.sh not found; writing an unsigned TEST appcast"
  write_test_appcast
fi
if ((MAKE_APPCAST)); then
  [[ -f "$APPCAST" ]] || die "expected $APPCAST"
  if command -v xmllint >/dev/null; then
    xmllint --noout "$APPCAST"
  fi
  # Every <item>, old and new, must carry an EdDSA signature: Sparkle refuses an unsigned one.
  read -r ITEMS UNSIGNED_ITEMS < <(vw_feed_count_items "$APPCAST")
  if ((ITEMS == 0)); then
    die "$APPCAST has no <item>"
  elif ((UNSIGNED_ITEMS == 0)); then
    echo "    appcast: $ITEMS item(s), all signed (sparkle:edSignature)"
  elif ((DRY_RUN)); then
    echo "    appcast: $UNSIGNED_ITEMS of $ITEMS item(s) UNSIGNED (expected for a dry run)"
  else
    die "$APPCAST: $UNSIGNED_ITEMS of $ITEMS <item>s have no sparkle:edSignature"
  fi
fi

# ---------------------------------------------------------------------------------------
# 7. Mac App Store package
# ---------------------------------------------------------------------------------------
# The App Store session owns packaging/appstore/. Interface (packaging/README.md):
#   packaging/appstore/build.sh [--dry-run]
#   -> dist/appstore/Notes-Backdrop-<short>-<build>.pkg, its path on the last stdout line.
#   Exit 2 means "not set up" (no VW_TEAM_ID / identities / profile): skipped, not a failure.
APPSTORE_SCRIPT="$PKG/appstore/build.sh"
APPSTORE_PKG=""
step "Mac App Store package"
if ((!APPSTORE)); then
  echo "    skipped (--no-appstore)"
elif [[ -x "$APPSTORE_SCRIPT" ]]; then
  APPSTORE_LOG="$DIST/appstore-build.log"
  mkdir -p "$DIST"
  # Progress shows as it runs; stdout is also kept so the last line gives the pkg path.
  set +e
  if ((DRY_RUN)); then
    "$APPSTORE_SCRIPT" --dry-run | tee "$APPSTORE_LOG"
  else
    "$APPSTORE_SCRIPT" | tee "$APPSTORE_LOG"
  fi
  APPSTORE_RC=${PIPESTATUS[0]}
  set -e
  case "$APPSTORE_RC" in
    0)
      APPSTORE_PKG="$(tail -n 1 "$APPSTORE_LOG")"
      [[ -f "$APPSTORE_PKG" ]] || die "App Store build said it wrote '$APPSTORE_PKG', which doesn't exist"
      ;;
    2) echo "    App Store step skipped: not set up (see packaging/appstore/README.md)" ;;
    *) die "packaging/appstore/build.sh failed (exit $APPSTORE_RC)" ;;
  esac
else
  echo "    HOOK NOT CONNECTED: $APPSTORE_SCRIPT is not on this branch yet, so no App Store build."
fi

# ---------------------------------------------------------------------------------------
# 8. What to run next
# ---------------------------------------------------------------------------------------
cat <<EOF

==> [release] done$( ((DRY_RUN)) && echo ' (DRY RUN: unsigned, not notarized, nothing uploaded)')
    version  $VERSION, CFBundleVersion (build number) $BUILD
    DMG      $DMG
             sha256 $SHA256  ($DMG_BYTES bytes)
    appcast  $APPCAST
    notes    $NOTES${APPSTORE_PKG:+
    pkg      $APPSTORE_PKG}
EOF

# In CI the workflow does the rest.
((MAKE_APPCAST)) || exit 0

if [[ -n "$PRERELEASE" ]] && grep -q '<sparkle:channel>' "$APPCAST"; then
  cat <<EOF

    Note: this feed holds a beta on Sparkle's "beta" channel (make-appcast.sh puts betas there
    once a stable version is out). Copies of the app that don't ask for that channel aren't
    offered it; people get it from the GitHub page.
EOF
elif [[ -n "$PRERELEASE" ]]; then
  cat <<EOF

    Note: $VERSION is marked a GitHub pre-release. The Sparkle feed is the fixed
    $SPARKLE_APPCAST_TAG release, not releases/latest, so step 3 below still offers it to
    Sparkle users. Skip step 3 to hold a release back from auto-update.
EOF
fi

if ((DRY_RUN)); then
  cat <<EOF

A real run would end by printing these commands (don't run them for a dry-run build):
EOF
fi

cat <<EOF

1. Commit and push the bump (no tag yet):

   git commit -am "chore(release): $VERSION"
   git push origin HEAD

2. Publish the GitHub Release with the DMG. --target makes GitHub create the tag only after
   the file is up; if that starts .github/workflows/release.yml, the workflow sees the DMG
   is already there and stops. Don't push the tag before this step.

   gh release create $TAG \\
     "$DMG" \\
     --repo $REPO \\
     --target "\$(git rev-parse HEAD)" \\
     --title "Notes Backdrop $VERSION" \\
     --notes-file "$NOTES"${PRERELEASE:+ \\
     $PRERELEASE}

   git fetch --tags

3. Publish the Sparkle feed, after the DMG it points to is up. The feed is appcast.xml on
   the fixed release $SPARKLE_APPCAST_TAG (created once, marked pre-release so it is never
   "latest"). --clobber replaces the previous feed, whose items this one already holds.

   gh release view $SPARKLE_APPCAST_TAG --repo $REPO >/dev/null 2>&1 ||
     gh release create $SPARKLE_APPCAST_TAG --repo $REPO --prerelease --latest=false \\
       --target "\$(git rev-parse HEAD)" --title "Sparkle update feed" \\
       --notes "appcast.xml for Notes Backdrop's automatic updates. Not a release; don't delete it."
   curl -fsIL -o /dev/null https://github.com/$REPO/releases/download/$TAG/$(basename "$DMG") &&
     gh release upload $SPARKLE_APPCAST_TAG "$APPCAST" --repo $REPO --clobber
   curl -fsSL $FEED_URL | grep -c '<item'   # the feed is live

4. Bump the Homebrew cask in the tap (a clone of william-ricchiuti/homebrew-tap):

   packaging/homebrew/bump-cask.sh $VERSION "$DMG" ~/dev/homebrew-tap
   (then commit and push in the tap; see docs/release-checklist.md)
EOF
if [[ -n "$APPSTORE_PKG" ]]; then
  cat <<EOF

5. Upload the App Store package with Transporter, or with xcrun altool --upload-app
   (steps in packaging/appstore/README.md, "Each release"):

   $APPSTORE_PKG
EOF
fi
