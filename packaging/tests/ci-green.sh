#!/usr/bin/env bash
# packaging/ci-green.sh: whose CI run counts for a commit. Usage: packaging/tests/ci-green.sh
# shellcheck source=lib.sh
source "$(dirname "$0")/lib.sh"
make_repo
G=packaging/ci-green.sh
CODE="$HEAD_SHA"
commit() { git -C "$REPO" add -A && git -C "$REPO" commit -qm "$1" && HEAD_SHA="$(git -C "$REPO" rev-parse HEAD)"; }

ci_green "$CODE"
run "passed" 0 "ci.yml passed" $G
: >"$STUB_RUNS"; ci ci.yml "$CODE" completed success; ci checks.yml "$CODE" completed failure
run "the Linux checks count too" 1 "checks.yml did not pass" $G
: >"$STUB_RUNS"; ci ci.yml "$CODE" in_progress ""
run "still running" 1 "still running" $G

echo more >>"$REPO/CHANGELOG.md"
commit "docs only"
: >"$STUB_RUNS"; ci ci.yml "$CODE" completed success; ci checks.yml "$HEAD_SHA" completed success
run "a docs-only commit uses its parent's run" 0 "ci.yml passed on ${CODE:0:8}" $G
: >"$STUB_RUNS"; ci ci.yml "$CODE" completed failure; ci checks.yml "$HEAD_SHA" completed success
run "also when that failed" 1 "ci.yml did not pass" $G
echo code >"$REPO/crates/app/x.rs"
commit "code"
ci_green "$CODE"
run "a code commit doesn't" 1 "ci.yml has no run for ${HEAD_SHA:0:8}" $G

(sleep 2; ci_green "$HEAD_SHA") &
VW_CI_POLL_SECONDS=1 run "--wait waits for a run to appear" 0 "ci.yml passed" $G --wait 1
wait
export STUB_RUNS_FAIL="$T/github-down"
: >"$STUB_RUNS_FAIL"
run "GitHub not answering isn't a pass" 1 "couldn't list the runs" $G
(sleep 2; rm "$STUB_RUNS_FAIL") &
VW_CI_POLL_SECONDS=1 run "--wait carries on after a failed request" 0 "ci.yml passed" $G --wait 1
wait
finish_tests
