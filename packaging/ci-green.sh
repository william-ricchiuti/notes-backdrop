#!/usr/bin/env bash
# Did CI pass on the code being released? Exits 0 only when the newest run of each workflow
# below (ci.yml, checks.yml) finished with success.
#
# Usage: packaging/ci-green.sh [--wait <minutes>] [<commit>]     (default: HEAD, no waiting)
# Needs: gh, logged in.
#
# ci.yml skips pushes that only touch docs, so for a commit without a run of its own this
# looks at its parents, for as long as nothing CI would test changed in between.
set -euo pipefail

cd "$(dirname "$0")/.."
REPO="william-ricchiuti/notes-backdrop"
WAIT=0
COMMIT=HEAD
while [[ $# -gt 0 ]]; do
  case "$1" in
    --wait) WAIT="$2"; shift 2 ;;
    -h | --help) sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    -*) echo "error: unknown option $1" >&2; exit 64 ;;
    *) COMMIT="$1"; shift ;;
  esac
done
COMMIT="$(git rev-parse --verify "$COMMIT^{commit}")"
command -v gh >/dev/null || { echo "gh isn't installed, so CI's result can't be read" >&2; exit 1; }

# "<status> <conclusion> <url>" of the newest run that wasn't cancelled, or nothing.
newest_run() {
  gh run list --repo "$REPO" --workflow "$1" --commit "$2" --limit 20 \
    --json status,conclusion,url \
    --jq '[.[] | select(.conclusion != "cancelled")][0] // empty | "\(.status) \(.conclusion) \(.url)"'
}

# Same paths as ci.yml's filter.
same_code() {
  git diff --quiet "$1" "$COMMIT" -- . \
    ':(exclude,glob)*.md' ':(exclude,glob)packaging/**/*.md' ':(exclude)docs' ':(exclude)obsidian-plugin'
}

# Prints the verdict for one workflow; returns 0 passed, 1 failed, 2 still running, 3 no run
# found or GitHub not reachable.
verdict() {
  local wf="$1" c run
  for c in $(git rev-list --first-parent -n 30 "$COMMIT"); do
    if [[ "$c" != "$COMMIT" ]] && ! { [[ "$wf" == ci.yml ]] && same_code "$c"; }; then break; fi
    run="$(newest_run "$wf" "$c")" || { echo "$wf: gh couldn't list the runs"; return 3; }
    [[ -n "$run" ]] || continue
    case "$run" in
      "completed success "*) echo "$wf passed on ${c:0:8}"; return 0 ;;
      "completed "*) echo "$wf did not pass on ${c:0:8}: $run"; return 1 ;;
      *) echo "$wf is still running on ${c:0:8}: ${run##* }"; return 2 ;;
    esac
  done
  echo "$wf has no run for ${COMMIT:0:8} (push it to main, or start one: gh workflow run $wf)"
  return 3
}

DEADLINE=$((SECONDS + WAIT * 60))
for wf in ci.yml checks.yml; do
  while :; do
    rc=0
    text="$(verdict "$wf")" || rc=$?
    # A run that is going, or not listed yet just after a push, is worth waiting for. So is
    # GitHub after a failed request.
    if ((rc < 2 || SECONDS >= DEADLINE)); then break; fi
    sleep "${VW_CI_POLL_SECONDS:-30}"
  done
  echo "    $text"
  ((rc == 0)) || exit 1
done
