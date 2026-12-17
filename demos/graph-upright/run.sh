#!/usr/bin/env bash
# demos/graph-upright/run.sh AREAS
# Lays out every area of Max's map twice, with main's layout.js and this
# clone's, and measures each against properties 1 and 2 of the graph's
# layout (width set by the widest section; no tilt) and against what must
# stay as good (straight lines, no wiggle, no shallow X, crossings, no
# line reaching past its ends): see measure.mjs.
# AREAS is the map's nodes from a pinned snapshot of Max's work data
# (pin.sh's DIR/BUILD/areas.json); measure.mjs runs in plain node, against
# areas-early.ignore.json too where it exists (an earlier capture, for how
# far nodes move as history grows). Prints a verdict on each layout; exits
# 1 if this clone's fails.
# Pictures, Now beside With change: node shots.mjs (its top comment).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(git -C "$here" rev-parse --show-toplevel)
areas=${1:?usage: run.sh AREAS (pin.sh makes it)}
git -C "$repo" fetch -q origin main
git -C "$repo" show origin/main:crates/face-web/src/page/layout.js > "$here/main.ignore.js"
cp "$repo/crates/face-web/src/page/layout.js" "$here/this.ignore.js"
echo "A: main ($(git -C "$repo" rev-parse --short origin/main)), B: this clone ($(git -C "$repo" rev-parse --short HEAD)$(git -C "$repo" diff --quiet -- crates/face-web/src/page/layout.js || echo +dirty))"
early=()
[ -f "$here/areas-early.ignore.json" ] && early=(--early "$here/areas-early.ignore.json")
node "$here/measure.mjs" "${early[@]}" "$areas" "$here/main.ignore.js" "$here/this.ignore.js"
