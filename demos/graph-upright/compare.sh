#!/usr/bin/env bash
# demos/graph-upright/compare.sh PIN RUN
# Compares a run of pin.sh (RUN, a DIR/BUILD) with the pin (PIN, DIR/pin).
# First the data: whether RUN's build made the same map of the snapshot
# (view.json, all but the build's name, and areas.json). A build that
# folds or derives the rows differently draws a different map, so its
# pictures differ for that reason as well as for its look.
# Then each picture both hold: the same when under 0.1% of its pixels
# differ by more than 1% (two runs of one build differ by about one pixel,
# anti-aliasing); otherwise RUN/beside-NAME is the pin's on the left, Pin,
# beside RUN's, This build. Pictures only one of them holds are listed.
# Exits 1 when the data or any picture differs. Needs jq and ImageMagick.
set -uo pipefail
pin=${1:?usage: compare.sh PIN RUN} run=${2:?usage: compare.sh PIN RUN}
differs=0
same() { cmp -s <(jq -S "del(.rows.harness)" "$pin/view.json") <(jq -S "del(.rows.harness)" "$run/view.json"); }
if same && cmp -s "$pin/areas.json" "$run/areas.json"; then
  echo "data: the same map of the snapshot"
else
  echo "data: DIFFERS from the pin's (view.json or areas.json): pictures differ for that too"
  differs=1
fi
for p in "$pin"/*.png; do
  name=$(basename "$p")
  [ -f "$run/$name" ] || continue
  total=$(magick identify -format "%[fx:w*h]" "$p")
  bad=$(magick compare -metric AE -fuzz 1% "$p" "$run/$name" null: 2>&1 | cut -d' ' -f1)
  if awk -v b="$bad" -v t="$total" 'BEGIN { exit !(b < t / 1000) }'; then
    echo "same     $name ($bad px)"
  else
    echo "DIFFERS  $name ($bad of $total px): beside-$name"
    labelled=(-gravity north -background white -splice 0x56 -pointsize 28 -annotate +0+10)
    magick \( "$p" "${labelled[@]}" Pin \) \( "$run/$name" "${labelled[@]}" "This build" \) +append "$run/beside-$name"
    differs=1
  fi
done
for f in "$pin"/*.png "$run"/*.png; do
  name=$(basename "$f")
  case $name in beside-*) continue ;; esac
  [ -f "$pin/$name" ] && [ -f "$run/$name" ] || echo "only in $(dirname "$f"): $name"
done
exit $differs
