#!/usr/bin/env bash
# demos/graph-upright/pin.sh DIR [--port PORT] [--size desktop|phone] [AREA...]
# Pins the look of Max's map: every area of it, measured and pictured on
# this clone's build, from one snapshot of his work data, so a later change
# to the look is shown against the same map. DIR holds his agents' output,
# private work data, so it lives outside every repo and never reaches
# GitHub. The pin is ~/agent-harness-work/pin-look/afe4613 on mc-wsl-fd
# (DIR/pin links to it): the snapshot of 17 Dec 2026, on main d6e3bfa plus
# these scripts. Its owner deletes DIR with safe-rm once the later of T9
# and T12 (docs/fast-page.md) lands.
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
#                    and its present at up to life size (shots.mjs); and
#                    map-AREA-folded-desktop.png: whole, as the page
#                    itself folds it at DIR/clock
#     compare.txt    compare.sh against the pin, and beside-*.png where
#                    a picture differs from the pin's
#
# The page's clock stands at DIR/clock and every area is drawn unfolded
# (face.mjs), so a run on the same build draws the same pictures. A change
# to the look is shown by running this in its clone with the same DIR:
# compare.sh then says whether this build made the same map of the snapshot
# and which pictures differ from the pin's, setting each beside it. AREA
# (the start of its name) and --size draw only those areas and sizes, for a
# change that touches only them; the data and measures are always whole.
# The brain reads this clone's roles, since the snapshot's build may be
# gone. PORT (default 4461) is where the snapshot's brain serves while this runs;
# it ends with the run.
set -euo pipefail
dir=$(realpath "${1:?usage: pin.sh DIR [--port PORT] [--size desktop|phone] [AREA...]}")
shift
port=4461 size=() areas=()
while [ $# -gt 0 ]; do
  case $1 in
    --port) port=$2; shift 2 ;;
    --size) size=(--size "$2"); shift 2 ;;
    *) areas+=("$1"); shift ;;
  esac
done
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
"$repo/target/release/harness-brain" --check "$dir/work.sqlite" --serve --login "$dir/nologin.sqlite" --roles "$repo/roles" --port "$port" > "$out/gate.log" 2>&1 &
brain=$!
trap 'kill $brain' EXIT
until grep -q "^gate: passed" "$out/gate.log"; do
  kill -0 $brain 2>/dev/null || { cat "$out/gate.log" >&2; exit 1; }
  sleep 2
done
# The gate passes before the face has its first view, which is null till then.
until curl -sf "http://127.0.0.1:$port/view" -o "$out/view.json" && [ "$(head -c 4 "$out/view.json")" != null ]; do sleep 2; done
node "$here/capture.mjs" "$out/view.json" "$clock" "$out/areas.json" "$port"
# Today's layout leans (measure.mjs's verdict), which is part of the look.
node "$here/measure.mjs" "$out/areas.json" "$repo/crates/face-web/src/page/layout.js" | tee "$out/measures.txt" || true
shots() { node "$here/shots.mjs" "$out/view.json" "$clock" "$port" "$out/map" "$@" ${areas[@]+"${areas[@]}"}; }
shots ${size[@]+"${size[@]}"}
shots ${size[@]+"${size[@]}"} --at bottom
[ "${size[1]:-desktop}" = desktop ] && shots --size desktop --folded
echo "pictured in $out"
if [ -e "$dir/pin" ] && [ "$(realpath "$dir/pin")" != "$out" ]; then
  "$here/compare.sh" "$dir/pin" "$out" | tee "$out/compare.txt"
fi
