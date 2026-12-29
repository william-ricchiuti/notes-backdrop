# shellcheck shell=bash
# Sourced by release.sh, make-appcast.sh and the release workflow: reading the published
# Sparkle feed (appcast.xml on the fixed `appcast` release) and checking a new build against it.

# The highest CFBundleVersion in a feed, or 0. Sparkle has written it both as an element and
# as an attribute of <enclosure>.
vw_feed_highest_build() {
  local n
  n="$(grep -oE 'sparkle:version(>|=")[[:space:]]*[0-9]+' "$1" | grep -oE '[0-9]+$' | sort -n | tail -n 1)" || true
  echo "${n:-0}"
}

# The version tags a feed's downloads point to, one per line, without the "v". Only download
# addresses: the release notes in the feed may link to other versions.
vw_feed_versions() {
  grep -oE ' url="[^"]*/releases/download/v[^/"]+' "$1" | sed 's|.*/v||' || true
}

# True if the feed offers this version.
vw_feed_has_version() { vw_feed_versions "$1" | grep -qxF -- "$2"; }

# True if the feed offers a version that isn't a beta.
vw_feed_has_stable() { vw_feed_versions "$1" | grep -qv -- '-'; }

# "<items> <items without an EdDSA signature>". Sparkle refuses an unsigned item.
vw_feed_count_items() {
  awk '
    /<item[ >]/ {n++; inside=1; signed=0}
    inside && /sparkle:edSignature=/ {signed=1}
    /<\/item>/ {if (inside && !signed) bad++; inside=0}
    END {print n+0, bad+0}' "$1"
}

# vw_fetch_feed <repo> <appcast tag> <feed url> <out file>
# Writes the published feed to <out file>. Leaves no file when there is no feed yet. Returns 1,
# with the reason on stderr, when it can't tell. VW_PREVIOUS_APPCAST: a file to use instead,
# or "none" to start a new feed on purpose.
vw_fetch_feed() {
  local repo="$1" tag="$2" url="$3" out="$4" why code
  rm -f "$out"
  if [[ "${VW_PREVIOUS_APPCAST:-}" == none ]]; then
    echo "    VW_PREVIOUS_APPCAST=none: starting a new feed (only right for the very first release)"
    return 0
  fi
  if [[ -n "${VW_PREVIOUS_APPCAST:-}" ]]; then
    [[ -f "$VW_PREVIOUS_APPCAST" ]] || { echo "VW_PREVIOUS_APPCAST=$VW_PREVIOUS_APPCAST doesn't exist" >&2; return 1; }
    cp "$VW_PREVIOUS_APPCAST" "$out"
    echo "    starting from VW_PREVIOUS_APPCAST ($VW_PREVIOUS_APPCAST)"
    return 0
  fi
  # Starting a new feed once the `appcast` release exists would publish a one-item feed and
  # drop every older version's item, so a new feed is only started when gh can see the repo
  # and says the release isn't there. Anything less certain stops the run.
  if command -v gh >/dev/null && gh auth status >/dev/null 2>&1; then
    # Works while the repo is private, too. gh reports "release not found" for any 404,
    # including a repo the token can't see, so check the repo first.
    if ! why="$(gh repo view "$repo" --json name 2>&1)"; then
      echo "gh can't see $repo ($why); log in with access to it, or set VW_PREVIOUS_APPCAST to the current feed" >&2
      return 1
    fi
    if why="$(gh release view "$tag" --repo "$repo" --json tagName 2>&1)"; then
      if ! gh release download "$tag" --repo "$repo" --pattern appcast.xml --output "$out"; then
        echo "release $tag exists but its appcast.xml couldn't be downloaded; set VW_PREVIOUS_APPCAST to the current feed" >&2
        return 1
      fi
      echo "    published feed read (release $tag)"
    elif grep -qi 'release not found' <<<"$why"; then
      echo "    no $tag release yet: this is the first release, starting a new feed"
    else
      echo "couldn't look up release $tag ($why); set VW_PREVIOUS_APPCAST to the current feed" >&2
      return 1
    fi
    return 0
  fi
  # No usable gh: only a downloaded feed is good enough. A 404 here can't tell "no feed yet"
  # from "no access" (a private repo answers 404), so it stops the run too.
  code="$(curl -sSL -o "$out" -w '%{http_code}' "$url" || true)"
  case "$code" in
    200) echo "    published feed read ($url)"; return 0 ;;
    404) echo "$url: 404, and gh isn't installed or logged in, so it can't be told whether the feed is missing or just not visible. Log in with gh, set VW_PREVIOUS_APPCAST to the current feed, or, for the very first release only, VW_PREVIOUS_APPCAST=none" >&2 ;;
    *) echo "couldn't download $url (HTTP ${code:-none}); set VW_PREVIOUS_APPCAST to the current feed" >&2 ;;
  esac
  rm -f "$out"
  return 1
}
