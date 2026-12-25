#!/usr/bin/env bash
# packaging/make-appcast.sh: which channel a version goes on, and build numbers going back.
# Usage: packaging/tests/appcast.sh
# shellcheck source=lib.sh
source "$(dirname "$0")/lib.sh"
make_repo
export VW_SPARKLE_PRIVATE_KEY=not-a-seed
OUT="$T/out.xml"
# dmg <version> <build>
dmg() {
  DMG="$T/Notes-Backdrop-$1.dmg"
  printf '%s\n' "VWVersion=$1" "CFBundleVersion=$2" "SUPublicEDKey=k" >"$DMG"
}
channel() { grep -c -- '--channel beta' "$STUB_ARGS" || true; }
make() { cp "$FEED" "$OUT"; run "$1" "$2" "$3" packaging/make-appcast.sh "$DMG" --out "$OUT"; }

feed 138:1.0.0-beta.2
dmg 1.0.0-beta.3 150
make "a beta before the first stable version" 0 "$OUT"
check "reaches everyone on a beta (default channel)" test "$(channel)" = 0
dmg 1.0.0 160
make "the first stable version" 0 "$OUT"
check "reaches everyone on a beta (default channel)" test "$(channel)" = 0

feed 160:1.0.0 138:1.0.0-beta.2
dmg 1.1.0-beta.1 170
make "a beta after a stable version" 0 'channel "beta"'
check "goes on the beta channel" grep -q '<sparkle:channel>beta<' "$OUT"
check "and the older items stay" grep -q '>138<' "$OUT"
dmg 1.1.0 180
make "the next stable version" 0 "$OUT"
check "goes on the default channel" test "$(channel)" = 0

dmg 1.0.1 159
make "a build number below the feed's" 1 "is lower than 160"
check "leaves the feed alone" cmp -s "$FEED" "$OUT"

# shellcheck source=../feed.sh
source "$SRC/packaging/feed.sh"
echo '<enclosure sparkle:version="41"/><sparkle:version>7</sparkle:version>' >"$FEED"
check "build numbers written as attributes count too" test "$(vw_feed_highest_build "$FEED")" = 41
echo '<rss/>' >"$FEED"
check "an empty feed is 0" test "$(vw_feed_highest_build "$FEED")" = 0
feed 138:1.0.0-beta.2
check "a version is found by its whole name" vw_feed_has_version "$FEED" 1.0.0-beta.2
check "and not by its start" test "$(vw_feed_has_version "$FEED" 1.0.0 && echo yes)" = ""
cat >"$FEED" <<'XML'
<rss><channel><item>
<description sparkle:format="markdown"><![CDATA[Get [1.0.0](https://github.com/o/r/releases/download/v1.0.0/x.dmg)]]></description>
<enclosure url="https://github.com/o/r/releases/download/v1.1.0-beta.1/x.dmg" sparkle:edSignature="s"/>
</item></channel></rss>
XML
check "a link in the release notes isn't an offered version" test "$(vw_feed_versions "$FEED")" = 1.1.0-beta.1
check "and doesn't make a feed of betas a stable one" test "$(vw_feed_has_stable "$FEED" && echo yes)" = ""
finish_tests
