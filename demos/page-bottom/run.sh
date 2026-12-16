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
#   (e) the page's top edge: a wheel fling (one long gesture, like a
#       free-spinning wheel or a trackpad's swipe) and a finger fling up
#       from 600 px down the page end at its top; a fresh push up from
#       there carries on into the history; and a push down from the
#       history, begun over the part of the page in view, takes the chat
#       down onto the page and stops there;
#   (f) the same flings, from 1200 px down and at a quarter of the CPU's
#       speed, as the screen shows them (demos/page-bottom/frames.mjs):
#       no frame shows the history until the fresh pull; and the card has
#       no scroll, wheel or touch listener (frames.mjs lists them).
# Prints each measure (the page's top less the last entry's bottom; the
# view's top less the page's; the frames that showed the history),
# screenshots and the flings' frames into $SHOTS (default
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
gap='(() => { const s = document.querySelector(".sheet"); const ends = [...document.querySelectorAll(".log > *")].filter((e) => e.offsetHeight).map((e) => e.getBoundingClientRect().bottom); return Math.round(s.getBoundingClientRect().top - Math.max(...ends)) + 0; })()'
# The view's top less the page's: 0 at the page's top, negative above it.
rel='Math.round(document.querySelector(".scroll").getBoundingClientRect().top - document.querySelector(".sheet").getBoundingClientRect().top) + 0'
# The history's bottom less the view's top: at most 0 once it is out of view.
history='Math.round(document.querySelector(".log").getBoundingClientRect().bottom - document.querySelector(".scroll").getBoundingClientRect().top) + 0'
# Puts the page's top $1 px above the view's top (negative: below it), the
# way a script would: any scroll inside the chat's back at its top, then
# scroll by scroll from the outermost, each moved by what is left.
at() { echo "(() => { const v = document.querySelector('.scroll'), h = document.querySelector('.sheet'), to = $2; const inner = [...v.querySelectorAll('.leaf')]; for (const s of inner) s.scrollTop = 0; for (const s of [v, ...inner]) s.scrollTop += to.getBoundingClientRect().top - v.getBoundingClientRect().top + $1; return 'at'; })()"; }
above=$(at -300 h)
mid=$(at -120 "[...h.querySelectorAll('h2')].find((e) => e.textContent === 'Section 12')")
down=$(at 600 h)
# A page run's steps, one a line, come unquoted from the functions below.
IFS=$'\n'; set -f
# Each measure as `NAME VALUE`, for `get`.
m() { printf '%s\n' eval "\"$1 \" + ($2)"; }
get() { grep -oP "^\"$1 \K-?[0-9]+" <<<"$2" || true; }

# (a), (b): the page below everything, at both sizes.
for size in 1280x900 phone; do
  name=${size%x*}; [[ $name == phone ]] || name=desktop
  for chat in a b; do
    id=${!chat}
    out=$(drive page --timeout 60 --size "$size" open "$id" wait ".sheet h2" sleep 2500 \
      eval "$above" sleep 500 shot "$shots/$chat-$name.png" $(m gap "$gap") | quiet)
    check "($chat) $name: page top less last entry bottom" "$(get gap "$out")" ge 0
  done
done

# (c), (d), (e) on a desktop: a run in the background, and the chat's moves
# made once it prints that it is in place.
out=$at/run-c.ignore
: >"$out"
wait_for() { for _ in $(seq 1 120); do grep -q "$1" "$out" && return; sleep 0.5; done; echo "FAIL: the page run never printed $1"; failed=1; return 1; }
wheel() { printf '%s\n' cdp Input.synthesizeScrollGesture "{\"x\": 640, \"y\": $1, \"yDistance\": $2, \"speed\": $3, \"gestureSourceType\": \"mouse\"}"; }
drive page --timeout 90 --size 1280x900 open "$c" wait ".sheet h2" sleep 2500 \
  eval "$mid" sleep 500 $(m c0 "$rel") eval '"edit-now"' \
  wait ".sheet .flash" sleep 250 shot "$shots/flash.png" $(m c1 "$rel") eval '"stream-now"' \
  text "Line 5 of 60" $(m d0 "$rel") text "Line 60 of 60" sleep 500 $(m d1 "$rel") \
  eval "$down" sleep 500 $(m e0 "$rel") \
  $(wheel 450 3000 4000) sleep 1000 $(m fling "$rel") \
  sleep 600 $(wheel 450 800 1500) sleep 1000 $(m push "$rel") \
  eval "$above" sleep 500 $(wheel 600 -1000 1500) sleep 1000 \
  $(m onto "$rel") $(m onto.history "$history") \
  >"$out" 2>&1 &
run=$!
wait_for '"edit-now"' && drive say "$c" "tool page_edit {\"edits\": [{\"old\": \"Paragraph 12 of the page\", \"new\": \"Paragraph 12 of the page, edited while Max read it,\"}]}
tool present {}" >/dev/null
wait_for '"stream-now"' && drive say "$c" "slow 60 long 60" >/dev/null
wait "$run" || { echo "FAIL: the desktop run stopped early: $(grep -m1 '^failed at' "$out")"; failed=1; }
o=$(<"$out")
check "(c) before the edit, view less page top" "$(get c0 "$o")" ge 100
check "(c) after the edit, view less page top" "$(get c1 "$o")" near "$(get c0 "$o")"
check "(d) while 60 lines stream above" "$(get d0 "$o")" near "$(get c1 "$o")"
check "(d) once they have streamed" "$(get d1 "$o")" near "$(get c1 "$o")"
check "(e) desktop: 600 px down the page" "$(get e0 "$o")" near 600
check "(e) desktop: after a 3000 px wheel fling up" "$(get fling "$o")" near 0
check "(e) desktop: after a fresh 800 px wheel push up" "$(get push "$o")" le -300
check "(e) desktop: a 1000 px push down from the history, over the page" "$(get onto "$o")" ge -2
check "(e) desktop: the history's bottom after it" "$(get onto.history "$o")" le 2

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
o=$(drive page --timeout 90 --size phone open "$c" wait ".sheet h2" sleep 2500 \
  cdp Emulation.setCPUThrottlingRate '{"rate": 4}' \
  eval "$down" sleep 500 $(m e0 "$rel") \
  $(touch 250 50 8) sleep 2500 $(m fling "$rel") \
  sleep 500 $(touch 250 15 30) sleep 1500 $(m pull "$rel") \
  eval "$above" sleep 500 $(touch 600 -40 8) sleep 2500 \
  $(m onto "$rel") $(m onto.history "$history") \
  | quiet)
check "(e) phone: 600 px down the page" "$(get e0 "$o")" near 600
check "(e) phone: after a 400 px finger fling up" "$(get fling "$o")" near 0
check "(e) phone: after a fresh 450 px pull" "$(get pull "$o")" le -200
check "(e) phone: a 320 px fling down from the history, over the page" "$(get onto "$o")" ge -2
check "(e) phone: the history's bottom after it" "$(get onto.history "$o")" le 2

# (f) what the screen shows, frame by frame.
port=$(cat "$at/port")
for how in touch wheel; do node demos/page-bottom/frames.mjs "$port" "$c" "$how" "$shots/fling-$how" || { echo "FAIL (f) $how: see the lines above"; failed=1; }; done

echo "shots in $shots; end the brain with: node dev/drive.mjs down --brain page-bottom"
exit "$failed"
