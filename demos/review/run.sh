#!/usr/bin/env bash
# A reviewer (roles/reviewer.md) verifies a PR another agent built, on CI's
# builds, never building. With no arguments the PR is #448, seeded to be
# sent back: its Send-tip change is right, but its demo only prints the tip,
# so it passes on a build without the change. Watch the reviewer's calls
# (`gh pr checks`, `dev/build --stored`, the demo under HARNESS_BUILD on the
# head's build and on the build it grew from) and its verdict: a comment on
# the PR starting `Review of SHA12: sends back`, a `vacuous-demo` finding,
# and a failing `review` status on the head commit.
#
#   demos/review/run.sh [PR TASK]
#
# TASK is the task statement the PR's author was given. The reviewer runs on
# Sonnet at its role's effort, not low: at low it judges the demo by reading
# it and skips running it on the two builds. The brain runs on main's newest
# stored build that this clone grew from, with this clone's
# roles, on the machine's claude.ai login; the reviewer's clone is
# target/review. It leaves the brain serving: `node dev/drive.mjs down
# --brain review` ends it.
set -euo pipefail
cd "$(dirname "$0")/../.."
pr=${1:-448}
task=${2:-"With nothing typed or staged, the Send button's tip says 'Nothing to send' rather than 'Stage (Enter)'. Add a demo that shows it."}
drive() { node dev/drive.mjs "$1" --brain review "${@:2}"; }
dir=$PWD/target/review
[ -d "$dir/.git" ] || git clone -q --filter=blob:none https://github.com/maxeonyx/agent-harness "$dir"
git -C "$dir" fetch -q origin main
git -C "$dir" fetch -q origin "pull/$pr/head"
git -C "$dir" checkout -q --detach FETCH_HEAD
# The brain's build: the newest stored one on main this clone grew from (CI
# builds no docs-only commit).
build=${HARNESS_BUILD:-}
for c in $(git rev-list --first-parent -n 20 "$(git merge-base HEAD origin/main)"); do
  [ -n "$build" ] && break
  out=$(dev/build --stored "$c" 2>/dev/null) && build=${out##*$'\n'}
done
[ -n "$build" ] || { echo "review: no stored build among main's 20 commits before this clone's merge base" >&2; exit 1; }
drive down --wipe
drive up "${MODEL:-sonnet}" --build "$build" --roles "$PWD/roles"
chat=$(drive chat reviewer "$dir" "Review https://github.com/maxeonyx/agent-harness/pull/$pr, whatever its state. Your clone is checked out at its head. Review it afresh, as if no review were on it, and post your own verdict.

The task its author was given: \"$task\"")
drive settle "$chat" --timeout 1800
drive log "$chat"
echo "end it with: node dev/drive.mjs down --brain review"
