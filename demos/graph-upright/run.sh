#!/usr/bin/env bash
# demos/graph-upright/run.sh [VIEW]
# Lays out every area of Max's map twice, with main's layout.js and this
# clone's, and measures each against properties 1 and 2 of the graph's
# layout (width set by the widest section; no tilt) and against what must
# stay as good (straight lines, no wiggle, no shallow X, crossings, no
# line reaching past its ends): see measure.mjs.
# VIEW is a saved GET /view; without one it saves the home brain's, read-
# only. capture.mjs turns it into the nodes the map lays out, in a headless
# Chromium on the home brain's face, read-only; measure.mjs then runs in
# plain node, against areas-early.ignore.json too where it exists (an
# earlier capture, for how far nodes move as history grows). Prints a verdict on each layout; exits 1 if this clone's fails.
# Pictures, Now beside With change: node shots.mjs VIEW NOW WITH OUT AREA...
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(git -C "$here" rev-parse --show-toplevel)
view=${1:-$here/view.ignore.json}
if [ -z "${1:-}" ]; then
  curl -skf https://localhost:4320/view -o "$view"
  echo "Saved the home brain's /view to $view"
fi
node "$here/capture.mjs" "$view" "$here/areas.ignore.json"
git -C "$repo" fetch -q origin main
git -C "$repo" show origin/main:crates/face-web/src/page/layout.js > "$here/main.ignore.js"
cp "$repo/crates/face-web/src/page/layout.js" "$here/this.ignore.js"
echo "A: main ($(git -C "$repo" rev-parse --short origin/main)), B: this clone ($(git -C "$repo" rev-parse --short HEAD)$(git -C "$repo" diff --quiet -- crates/face-web/src/page/layout.js || echo +dirty))"
early=()
[ -f "$here/areas-early.ignore.json" ] && early=(--early "$here/areas-early.ignore.json")
node "$here/measure.mjs" "${early[@]}" "$here/areas.ignore.json" "$here/main.ignore.js" "$here/this.ignore.js"
