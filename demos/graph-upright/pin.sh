#!/usr/bin/env bash
# demos/graph-upright/pin.sh DIR [PORT]
# Pins the look of Max's map: every area of it, measured and pictured on
# this clone's build, from one snapshot of his work data, so a later change
# to the look is shown against the same map. DIR holds his agents' output,
# private work data, so it lives outside every repo and never reaches
# GitHub. The pin is ~/agent-harness-work/pin-look/afe4613 on mc-wsl-fd:
# the snapshot of 17 Dec 2026, on main d6e3bfa plus these scripts.
#
#   DIR/work.sqlite  dev/snapshot of the work brain's database, and DIR/clock
#                    the time it was taken (ms): taken by the first run in
#                    DIR, read by every run after
#   DIR/BUILD/       what this clone's build (`git describe --always
#                    --dirty`) makes of it:
#     view.json      the snapshot's GET /view, from this build's brain
#                    serving it read-only and signed out (`--check
#                    --serve`), so nothing is sent on Max's login; about 5
#                    minutes, nearly all of it the fold
#     areas.json     every area's nodes as the map lays them out
#                    (capture.mjs), for run.sh and measure.mjs
#     measures.txt   measure.mjs on this build's layout.js
#     map-AREA-desktop.png, map-AREA-phone.png, map-AREA-bottom-…: every area whole,
#                    and its present at up to life size (shots.mjs)
#
# The page's clock stands at DIR/clock and every area is drawn unfolded
# (face.mjs), so a run on the same build draws the same pictures. A change
# to the look is shown by running this in its clone with the same DIR and
# setting DIR/BUILD's pictures beside the pin's. PORT (default 4461) is
# where the snapshot's brain serves while this runs; it ends with the run.
set -euo pipefail
dir=$(realpath "${1:?usage: pin.sh DIR [PORT]}")
port=${2:-4461}
here=$(cd "$(dirname "$0")" && pwd)
repo=$(git -C "$here" rev-parse --show-toplevel)
mkdir -p "$dir"
chmod 700 "$dir"
if [ ! -f "$dir/work.sqlite" ]; then
  # Under another name until whole, so a run cut short leaves no snapshot.
  rm -f "$dir/work.sqlite.part"
  "$repo/dev/snapshot" work "$dir/work.sqlite.part"
  date +%s%3N > "$dir/clock"
  mv "$dir/work.sqlite.part" "$dir/work.sqlite"
fi
clock=$(cat "$dir/clock")
out=$dir/$(git -C "$repo" describe --always --dirty)
mkdir -p "$out"
(cd "$repo" && cargo build -q --release -p harness-brain)
: > "$dir/nologin.sqlite"
"$repo/target/release/harness-brain" --check "$dir/work.sqlite" --serve --login "$dir/nologin.sqlite" --port "$port" > "$out/gate.log" 2>&1 &
brain=$!
trap 'kill $brain' EXIT
until grep -q "^gate: passed" "$out/gate.log"; do
  kill -0 $brain 2>/dev/null || { cat "$out/gate.log" >&2; exit 1; }
  sleep 2
done
curl -sf "http://127.0.0.1:$port/view" -o "$out/view.json"
node "$here/capture.mjs" "$out/view.json" "$clock" "$out/areas.json" "$port"
# Today's layout leans (measure.mjs's verdict), which is part of the look.
node "$here/measure.mjs" "$out/areas.json" "$repo/crates/face-web/src/page/layout.js" | tee "$out/measures.txt" || true
node "$here/shots.mjs" "$out/view.json" "$clock" "$port" "$out/map"
node "$here/shots.mjs" "$out/view.json" "$clock" "$port" "$out/map" --at bottom
echo "pinned in $out"
