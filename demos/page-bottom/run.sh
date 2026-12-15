#!/usr/bin/env bash
# The page at the bottom of its chat. Three scripted chats each present a
# long page; then
#   (a) chat A works on after presenting: the page's top is below its last
#       entry, at desktop and phone size;
#   (b) chat B compacts after presenting, so the present lies in an earlier
#       context: the page is still below the last entry;
#   (c) chat C, read from the middle of its page, edits it: the view stays
#       where it was on the page, and the changed block flashes;
#   (d) chat C streams a long reply while Max reads its page: the view
#       stays where it was on the page;
#   (e) a wheel fling and a finger fling up from the middle of the page halt
#       at its top, and a fresh push up from there carries on into the
#       history.
# Prints each measure (the page's top less the last entry's bottom, and the
# view's top less the page's), screenshots into $SHOTS (default
# demos/page-bottom/shots.ignore), and fails if a measure is wrong. Runs on
# the test brain `page-bottom` (dev/drive.mjs) on the scripted model, and
# leaves it serving: `node dev/drive.mjs down --brain page-bottom` ends it.
set -euo pipefail
cd "$(dirname "$0")/../.."
at=.drive.ignore/page-bottom
drive() { node dev/drive.mjs "$1" --brain page-bottom "${@:2}"; }
# A page run's printed values, without the console's warnings.
quiet() { grep -vE 'warning \(rendering\)|^console, its last' || true; }
shots=${SHOTS:-demos/page-bottom/shots.ignore}
dir=target/page-bottom-demo
mkdir -p "$shots" "$dir"
drive up

body=$(for n in $(seq 1 24); do printf '## Section %s\n\nParagraph %s of the page: what the agent found, said at enough length that each section takes a few lines on a phone and a couple on a desktop, so the page runs well past one screen.\n\n' "$n" "$n"; done)
present="tool page_write $(jq -cn --arg body "$body" '{body: $body}')
tool present {}"
work='tool bash {"command": "seq 1 40"}
long 30'
chat() {
  local c
  c=$(drive chat chat "$dir" "$present")
  drive settle "$c" --timeout 120 >/dev/null
  echo "$c"
}
a=$(chat); drive say "$a" "$work" >/dev/null; drive settle "$a" --timeout 120 >/dev/null
b=$(chat)
drive say "$b" "tool compact_and_continue $(jq -cn --arg carry "Carried on from the page.
$work" '{carry: $carry, summary: "Compact"}')" >/dev/null
drive settle "$b" --timeout 120 >/dev/null
c=$(chat)
echo "chats: A $a, B $b, C $c"

failed=0
check() { # NAME VALUE TEST...
  local name=$1 v=$2; shift 2
  if [[ $v =~ ^-?[0-9]+$ ]] && "$@" "$v"; then echo "ok   $name: $v"; else echo "FAIL $name: $v"; failed=1; fi
}
ge() { (($2 >= $1)); }
le() { (($2 <= $1)); }
near() { (($2 >= $1 - 2 && $2 <= $1 + 2)); }
# The page's top less the bottom of the lowest thing the log draws.
gap='(() => { const s = document.querySelector(".sheet"); const ends = [...document.querySelectorAll(".log > :not(.sheet)")].filter((e) => e.offsetHeight).map((e) => e.getBoundingClientRect().bottom); return Math.round(s.getBoundingClientRect().top - Math.max(...ends)) + 0; })()'
# The view's top less the page's: 0 at the page's top, negative above it.
rel='Math.round(document.querySelector(".scroll").getBoundingClientRect().top - document.querySelector(".sheet").getBoundingClientRect().top) + 0'
# The page's top 300 px down the view, with what is above it.
above='(() => { const s = document.querySelector(".scroll"); s.scrollTop += document.querySelector(".sheet").getBoundingClientRect().top - s.getBoundingClientRect().top - 300; return "above"; })()'
# Section 12 near the top of the view.
mid='(() => { const s = document.querySelector(".scroll"), h = [...document.querySelectorAll(".sheet h2")].find((e) => e.textContent === "Section 12"); s.scrollTop += h.getBoundingClientRect().top - s.getBoundingClientRect().top - 120; return "mid"; })()'

# (a), (b): the page below everything, at both sizes.
for size in 1280x900 phone; do
  name=${size%x*}; [[ $name == phone ]] || name=desktop
  for chat in a b; do
    id=${!chat}
    v=$(drive page --timeout 60 --size "$size" open "$id" wait ".sheet h2" sleep 2500 \
      eval "$above" sleep 500 \
      shot "$shots/$chat-$name.png" eval "$gap" | quiet | grep -E '^-?[0-9]+$' || true)
    check "($chat) $name: page top less last entry bottom" "$v" ge 0
  done
done

# (c), (d), (e) on a desktop: a run in the background, and the chat's moves
# made once it prints that it is in place.
out=$at/run-c.ignore
wait_for() { for _ in $(seq 1 120); do grep -q "$1" "$out" && return; sleep 0.5; done; echo "FAIL: the page run never printed $1"; failed=1; return 1; }
drive page --timeout 60 --size 1280x900 open "$c" wait ".sheet h2" sleep 2500 \
  eval "$mid" sleep 500 eval "$rel" eval '"edit-now"' \
  wait ".sheet .flash" sleep 250 shot "$shots/flash.png" eval "$rel" eval '"stream-now"' \
  text "Line 5 of 60" eval "$rel" text "Line 60 of 60" sleep 500 eval "$rel" \
  eval "$mid" sleep 500 eval "$rel" \
  cdp Input.synthesizeScrollGesture '{"x": 640, "y": 450, "yDistance": 3000, "speed": 4000, "gestureSourceType": "mouse"}' sleep 1000 eval "$rel" \
  sleep 600 cdp Input.synthesizeScrollGesture '{"x": 640, "y": 450, "yDistance": 800, "speed": 1500, "gestureSourceType": "mouse"}' sleep 1000 eval "$rel" \
  >"$out" 2>&1 &
run=$!
wait_for '"edit-now"' && drive say "$c" "tool page_edit {\"edits\": [{\"old\": \"Paragraph 12 of the page\", \"new\": \"Paragraph 12 of the page, edited while Max read it,\"}]}
tool present {}" >/dev/null
wait_for '"stream-now"' && drive say "$c" "slow 60 long 60" >/dev/null
wait "$run" || { echo "FAIL: the desktop run stopped early: $(grep -m1 '^failed at' "$out")"; failed=1; }
mapfile -t v < <(grep -E '^-?[0-9]+$' "$out")
cat "$out" | quiet | grep -E '^(-?[0-9]+|shot .*)$' || true
check "(c) before the edit, view less page top" "${v[0]:-}" ge 100
check "(c) after the edit, view less page top" "${v[1]:-}" near "${v[0]:-}"
check "(d) while 60 lines stream above" "${v[2]:-}" near "${v[1]:-}"
check "(d) once they have streamed" "${v[3]:-}" near "${v[1]:-}"
check "(e) mid-page before the wheel fling" "${v[4]:-}" ge 100
check "(e) after a 3000 px wheel fling up" "${v[5]:-}" near 0
check "(e) after a fresh 800 px wheel push up" "${v[6]:-}" le -300

# (e) on a phone: a finger's fling, then a fresh pull. Chromium's own
# touch gestures do not scroll a page under touch emulation, so each touch
# is its events: from Y0, N moves of STEP px each (down the screen is up
# the log), as the steps of a page run.
touch() {
  local y=$1
  printf '%s\n' cdp Input.dispatchTouchEvent "{\"type\": \"touchStart\", \"touchPoints\": [{\"x\": 195, \"y\": $y}]}"
  for _ in $(seq 1 "$3"); do
    y=$((y + $2))
    printf '%s\n' cdp Input.dispatchTouchEvent "{\"type\": \"touchMove\", \"touchPoints\": [{\"x\": 195, \"y\": $y}]}"
  done
  printf '%s\n' cdp Input.dispatchTouchEvent '{"type": "touchEnd", "touchPoints": []}'
}
# 600 px down the page.
down='(() => { const s = document.querySelector(".scroll"); s.scrollTop += document.querySelector(".sheet").getBoundingClientRect().top - s.getBoundingClientRect().top + 600; return "down"; })()'
mapfile -t fling < <(touch 250 50 8)
mapfile -t pull < <(touch 250 15 30)
v=()
mapfile -t v < <(drive page --timeout 60 --size phone open "$c" wait ".sheet h2" sleep 2500 \
  eval "$down" sleep 500 eval "$rel" "${fling[@]}" sleep 2500 eval "$rel" \
  sleep 500 "${pull[@]}" sleep 1500 eval "$rel" \
  | quiet | grep -E '^-?[0-9]+$')
check "(e) phone: 600 px down the page" "${v[0]:-}" near 600
check "(e) phone: after a 400 px finger fling up" "${v[1]:-}" near 0
check "(e) phone: after a fresh 450 px pull" "${v[2]:-}" le -200

echo "shots in $shots; end the brain with: node dev/drive.mjs down --brain page-bottom"
exit "$failed"
