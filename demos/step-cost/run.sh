#!/usr/bin/env bash
# What one of the home brain's Steps costs a phone's main thread, with
# main's page and then this checkout's, against the same live view,
# read-only (measure.mjs's top comment says how). Watch the two blocks:
# a Step's share of CPU, the frames' share a second, and the split into
# derive, layout and drawMap. One headless Chromium at a time; about 2 min.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
main="$here/main.ignore"
rm -rf "$main" && mkdir -p "$main"
git -C "$repo" fetch -q origin main
git -C "$repo" archive origin/main crates/face-web/src/page | tar -x -C "$main"
for page in "$main/crates/face-web/src/page" "$repo/crates/face-web/src/page"; do
  NODE_NO_WARNINGS=1 node "$here/measure.mjs" --page "$page" "$@"
done
