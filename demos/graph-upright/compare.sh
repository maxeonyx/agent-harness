#!/usr/bin/env bash
# demos/graph-upright/compare.sh PIN RUN
# Compares a run of pin.sh (RUN, a DIR/BUILD) with the pin (PIN, DIR/pin).
# First the data: whether RUN's build made the same map of the snapshot
# (areas.json, every node the map lays out) and the same rows (view.json,
# all but the build's name and the usage bar's, which the brain may or may
# not have by the capture and which the pictures hide). A build that folds
# or derives the rows differently draws a different map, so its pictures
# differ for that reason as well as for its look.
# Then each picture both hold: the same when under 0.1% of its pixels
# differ by more than 1% (two runs of one build differ by about one pixel,
# anti-aliasing); otherwise RUN/beside-NAME is the pin's on the left, Pin,
# beside RUN's, This build. Pictures the pin lacks are listed.
# Exits 1 when the map or any picture differs. Needs jq and ImageMagick's
# magick (nix shell nixpkgs#imagemagick).
set -uo pipefail
command -v magick > /dev/null || { echo "compare.sh needs ImageMagick's magick on PATH" >&2; exit 2; }
pin=${1:?usage: compare.sh PIN RUN} run=${2:?usage: compare.sh PIN RUN}
differs=0
if cmp -s "$pin/areas.json" "$run/areas.json"; then
  echo "map: the same nodes as the pin's"
else
  echo "map: DIFFERS from the pin's (areas.json): pictures differ for that too"
  differs=1
fi
rows='del(.rows.harness, .rows.usage)'
if cmp -s <(jq -S "$rows" "$pin/view.json") <(jq -S "$rows" "$run/view.json"); then
  echo "rows: the same as the pin's"
else
  echo "rows: differ from the pin's (view.json, the build's name and usage aside)"
fi
for p in "$pin"/*.png; do
  name=$(basename "$p")
  [ -f "$run/$name" ] || continue
  total=$(magick identify -format "%[fx:w*h]" "$p")
  bad=$(magick compare -metric AE -fuzz 1% "$p" "$run/$name" null: 2>&1 | cut -d' ' -f1 || true)
  if awk -v b="$bad" -v t="$total" 'BEGIN { exit !(b < t / 1000) }'; then
    echo "same     $name ($bad px)"
  else
    echo "DIFFERS  $name ($bad of $total px): beside-$name"
    labelled=(-gravity north -background white -splice 0x56 -pointsize 28 -annotate +0+10)
    magick \( "$p" "${labelled[@]}" Pin \) \( "$run/$name" "${labelled[@]}" "This build" \) +append "$run/beside-$name"
    differs=1
  fi
done
for f in "$run"/*.png; do
  name=$(basename "$f")
  case $name in beside-*) ;; *) [ -f "$pin/$name" ] || echo "new      $name" ;; esac
done
exit $differs
