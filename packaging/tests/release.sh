#!/usr/bin/env bash
# packaging/release.sh: what stops a release, what a failed one leaves behind, and what goes
# into the feed. Usage: packaging/tests/release.sh
# shellcheck source=lib.sh
source "$(dirname "$0")/lib.sh"
make_repo
export VW_SIGN_IDENTITY="Developer ID Application: Test (T)" VW_NOTARY_PROFILE=test
release() { rm -rf "$REPO/dist"; run "$@"; git -C "$REPO" checkout -q -- .; }
R=packaging/release.sh

# The repo has 5 commits, so this build is number 5.
feed 4:1.0.0-beta.2
ci_green "$HEAD_SHA"
VW_SPARKLE_PRIVATE_KEY=not-a-seed STUB_ENV="$T/build-env" release "a normal release works" 0 "all signed" $R 1.0.0
check "the Sparkle key isn't in the build's environment" test "$(grep -c SPARKLE_PRIVATE "$T/build-env")" = 0
check "the update window gets the changelog section" grep -q 'First stable version' "$STUB_ARGS.md"
check "1.0.0 stays on the default channel" test "$(grep -c -- --channel "$STUB_ARGS")" = 0

feed 5:1.0.0-beta.2
release "the same build number as the feed is refused" 1 "isn't higher than 5" $R 1.0.0
feed 138:1.0.0-beta.2 9:0.9.0
release "a lower build number is refused" 1 "isn't higher than 138" $R 1.0.0
feed 4:1.0.0-beta.2
VW_BUILD_NUMBER=9001 release "a build number from the shell is refused" 1 "VW_BUILD_NUMBER is set" $R 1.0.0
VW_VERSION=2.0.0 release "a version from the shell is refused" 1 "VW_VERSION is set" $R 1.0.0

: >"$STUB_RUNS"
release "no CI run stops it" 1 "ci.yml has no run" $R 1.0.0
ci ci.yml "$HEAD_SHA" completed failure
release "red CI stops it" 1 "ci.yml did not pass" $R 1.0.0
release "--no-ci-check overrides that" 0 "warning: --no-ci-check" $R 1.0.0 --no-ci-check
ci_green "$HEAD_SHA"

release "an empty changelog section is refused" 1 "section is empty" $R 1.0.0-beta.3
release "a missing changelog section is refused" 1 "has no '## [1.0.1]' section" $R 1.0.1

STUB_NOTARY_FAILS=1 run "a failed notarization stops it" 1 "restored crates/app/Cargo.toml" $R 1.0.0
check "and leaves a clean tree" test -z "$(git -C "$REPO" status --porcelain)"
release "so the retry works" 0 "all signed" $R 1.0.0
run "a finished release keeps the version bump" 0 "all signed" $R 1.0.0
check "in Cargo.toml" grep -q '^version = "1.0.0"$' "$REPO/crates/app/Cargo.toml"
git -C "$REPO" checkout -q -- .
run "--dry-run works without CI or credentials" 0 "DRY RUN" env -u VW_SIGN_IDENTITY -u VW_NOTARY_PROFILE $R 1.0.0 --dry-run --no-appstore
check "and leaves a clean tree" test -z "$(git -C "$REPO" status --porcelain)"

STUB_RENAMED=1 release "a renamed repo stops it" 1 "answered 301" $R 1.0.0
export STUB_GH_OUT=1
# Without gh the feed can't be read either (the curl stand-in fails), so it is given by hand.
export VW_PREVIOUS_APPCAST="$FEED"
STUB_API=403 release "GitHub's rate limit is only a warning" 0 "GitHub answered 403" $R 1.0.0 --no-ci-check
STUB_API=404 release "a missing repo stops it" 1 "answered 404" $R 1.0.0 --no-ci-check
STUB_API=301 release "a renamed repo stops it (no gh)" 1 "answered 301" $R 1.0.0 --no-ci-check
unset STUB_GH_OUT VW_PREVIOUS_APPCAST

# The two halves the workflow runs: build without secrets, then sign what was built.
sed 's/1.0.0-beta.2/1.0.0/' "$REPO/crates/app/Cargo.toml" >"$T/toml" && cp "$T/toml" "$REPO/crates/app/Cargo.toml"
git -C "$REPO" commit -qam bump
git -C "$REPO" update-ref refs/remotes/origin/main HEAD
ci_green "$(git -C "$REPO" rev-parse HEAD)"
run "--prebuilt needs a built app" 1 "run packaging/build-app.sh first" $R 1.0.0 --prebuilt --no-appcast --no-appstore
run "the build half" 0 "built" packaging/build-app.sh
echo 'exit 1' | stub "$BIN/cargo"
run "--prebuilt signs it without cargo" 0 "match this commit" $R 1.0.0 --prebuilt --no-appcast --no-appstore
check "and makes no feed" test ! -e "$REPO/dist/appcast.xml"
P="$REPO/dist/Notes Backdrop.app/Contents/Info.plist"
sed 's/^SUPublicEDKey=.*/SUPublicEDKey=other/' "$P" >"$T/p" && cp "$T/p" "$P"
run "--prebuilt refuses an app with another update key" 1 "has SUPublicEDKey 'other'" $R 1.0.0 --prebuilt --no-appcast --no-appstore
finish_tests
