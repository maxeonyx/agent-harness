#!/usr/bin/env bash
# What CI says about a commit, and its build, fetched and run.
#
#   demos/ci/run.sh [COMMIT]    (default: origin/main)
#
# Prints the commit's `check` and `build` jobs and its `main-green` status,
# each with its conclusion and time, then downloads the build CI kept for it
# (the artifact harness-<commit>) and runs its harness-brain --version, which
# names the same commit. A docs-only commit has no build to fetch. Needs gh,
# logged in; reads only.
set -euo pipefail

repo=maxeonyx/agent-harness
commit=$(git rev-parse "${1:-origin/main}")
short=${commit:0:12}
echo "CI on $short ($(git log -1 --format=%s "$commit"))"

echo
echo "Checks:"
gh api "repos/$repo/commits/$commit/check-runs" --jq '.check_runs[]
  | "  \(.name): \(.conclusion // .status)\(if .completed_at then ((.completed_at | fromdate) - (.started_at | fromdate)) as $s | ", \($s / 60 | floor) min \($s % 60) s" else "" end)  \(.html_url)"'
gh api "repos/$repo/commits/$commit/statuses" --jq 'group_by(.context)[] | max_by(.created_at)
  | "  \(.context): \(.state), \(.description)"'

echo
dir=$(mktemp -d "${XDG_CACHE_HOME:-$HOME/.cache}/harness-ci-demo.XXXXXX")
trap 'rm -r "$dir"' EXIT
run=$(gh api "repos/$repo/actions/runs?head_sha=$commit" --jq '[.workflow_runs[] | select(.path == ".github/workflows/check.yml")] | first | .id // empty')
if [ -z "$run" ]; then
  echo "No run of check for $short."
  exit 1
fi
if ! gh run download "$run" --repo "$repo" --name "harness-$short" --dir "$dir" 2> "$dir/err"; then
  echo "No build kept for $short ($(cat "$dir/err")): a docs-only change, or the run hasn't finished."
  exit 1
fi
tar -xzf "$dir/harness-$short.tar.gz" -C "$dir"
echo "The build CI kept, harness-$short:"
ls "$dir/bin" | sed 's/^/  bin\//'
echo "  roles/: $(ls "$dir/roles" | wc -l) files"
echo "  bin/harness-brain --version: $("$dir/bin/harness-brain" --version)"
