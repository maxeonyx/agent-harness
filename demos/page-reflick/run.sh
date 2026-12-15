#!/usr/bin/env bash
# A wheel that coasts, at the page's top edge. A scripted chat presents a
# long page; from 600 px down it, a headless Chromium sends wheel streams
# (CDP mouseWheel events, timed by sleeps; demos/page-reflick/streams.mjs):
#   (1) reflick: a free-spinning wheel's coast, one notch (-100) an event
#       at intervals growing from 8 to 80 ms, that reaches the page's top
#       mid-coast, then flicked again while it still coasts (intervals back
#       to 8 ms): the second flick carries on into the history;
#   (2) coast: one long coast, its notches on a USB receiver's 8 ms polls,
#       from 8 to 120 ms apart: it stops at the page's top;
#   (3) momentum: a trackpad's, 16 ms frames of a decaying speed: it stops
#       at the page's top.
# Prints the view's top less the page's after each (0 at the page's top,
# negative above it) and the intervals the page measured between the
# stream's events, and fails if one is wrong. Runs on the test brain
# `page-reflick` (dev/drive.mjs) on the scripted model, and leaves it
# serving: `node dev/drive.mjs down --brain page-reflick` ends it.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain page-reflick "${@:2}"; }
quiet() { grep -vE 'warning \(rendering\)|^console, its last' || true; }
dir=target/page-reflick-demo
mkdir -p "$dir"
drive up

body=$(for n in $(seq 1 24); do printf '## Section %s\n\nParagraph %s of the page: what the agent found, said at enough length that each section takes a few lines on a phone and a couple on a desktop, so the page runs well past one screen.\n\n' "$n" "$n"; done)
c=$(drive chat chat "$dir" "tool page_write $(jq -cn --arg body "$body" '{body: $body}')
tool present {}
long 40")
drive settle "$c" --timeout 120 >/dev/null
echo "chat $c"

failed=0
check() { # NAME VALUE TEST...
  local name=$1 v=$2; shift 2
  if [[ $v =~ ^-?[0-9]+$ ]] && "$@" "$v"; then echo "ok   $name: $v"; else echo "FAIL $name: $v"; failed=1; fi
}
le() { (($2 <= $1)); }
near() { (($2 >= $1 - 2 && $2 <= $1 + 2)); }
rel='Math.round(document.querySelector(".scroll").getBoundingClientRect().top - document.querySelector(".sheet").getBoundingClientRect().top) + 0'
# 600 px down the page, and a fresh record of the wheel's event times.
down='(() => { const s = document.querySelector(".scroll"); s.scrollTop += document.querySelector(".sheet").getBoundingClientRect().top - s.getBoundingClientRect().top + 600; window.wheels = []; return "down"; })()'
record='(addEventListener("wheel", (e) => window.wheels.push(e.timeStamp), { capture: true, passive: true }), "recording")'
gaps='"intervals " + window.wheels.slice(1).map((t, i) => Math.round(t - window.wheels[i])).join(" ")'

for s in ${STREAMS:-reflick coast momentum}; do
  mapfile -t steps < <(node demos/page-reflick/streams.mjs "$s")
  out=$(drive page --timeout 60 --size 1280x900 open "$c" wait ".sheet h2" sleep 2500 eval "$record" \
    eval "$down" sleep 500 eval "$rel" "${steps[@]}" sleep 1500 eval "$rel" eval "$gaps" | quiet)
  grep '^"intervals' <<<"$out" | tr -d '"' | sed "s/^/$s: /" || true
  mapfile -t v < <(grep -E '^-?[0-9]+$' <<<"$out")
  check "($s) 600 px down the page" "${v[0]:-}" near 600
  if [[ $s == reflick ]]; then check "($s) after the coast and the second flick" "${v[1]:-}" le -300
  else check "($s) after the stream" "${v[1]:-}" near 0; fi
done

echo "end the brain with: node dev/drive.mjs down --brain page-reflick"
exit "$failed"
