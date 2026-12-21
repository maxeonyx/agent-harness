#!/usr/bin/env bash
# demos/composed/run.sh DIR [--port PORT]
# T8's spike (docs/fast-page.md, "The map's layout: composed, not
# optimised"), on Max's map as T1 pinned it: DIR is pin.sh's directory
# (~/agent-harness-work/pin-look on mc-wsl-fd), private work data that
# stays outside every repo. Writes DIR/composed/:
#
#   replay.txt, replay-AREA.json
#                  each area's history replayed step by step with today's
#                  layout and the composition (replay.mjs): per append,
#                  finish and deepening of the past, what each cost and
#                  what moved
#   measures.txt   graph-upright's measure.mjs on the snapshot: A today's,
#                  B composed; the run stops there if B misses its bars
#   map-*.png      every area, today's (left) beside composed (right), on a
#                  desktop and a phone, whole, at its top and at its bottom
#                  (graph-upright's shots.mjs, drawn by this clone's page)
#   flip-*.png     not made here: one append's motion, before and after,
#                  from `replay.mjs ... --draw STEP AREA` and magick (STEP
#                  picked from replay-AREA.json)
#
# The pictures need a face serving this clone's page at PORT (default
# 4473): any harness-brain started with `--page crates/face-web/src/page`
# on a throwaway database. The run takes about an hour, one browser or
# layout at a time.
set -euo pipefail
dir=$(realpath "${1:?usage: run.sh DIR [--port PORT]}"); shift
port=4473
[ "${1:-}" = --port ] && port=$2
here=$(cd "$(dirname "$0")" && pwd)
repo=$(git -C "$here" rev-parse --show-toplevel)
# The areas and view of main's build, which draws the pin's pictures (T2's
# compare) from the layout input without the clock.
build=$dir/5a0430e
out=$dir/composed
mkdir -p "$out"
node "$here/replay.mjs" "$build/areas.json" "$repo/crates/face-web/src/page/layout.js" "$out" | tee "$out/replay.txt"
node "$repo/demos/graph-upright/measure.mjs" "$build/areas.json" "$repo/crates/face-web/src/page/layout.js" "$here/composed.js" | tee "$out/measures.txt"
cd "$repo/demos/graph-upright"
for size in desktop phone; do
  for at in whole top bottom; do
    a=()
    [ $at = whole ] || a=(--at $at)
    node shots.mjs "$build/view.json" "$(cat "$dir/clock")" "$port" "$out/map" --with "$here/composed.js" --labels "Today,Composed" --size $size "${a[@]}"
  done
done
echo "pictures and numbers in $out"
