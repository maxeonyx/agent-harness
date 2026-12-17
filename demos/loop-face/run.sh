#!/usr/bin/env bash
# Max's controls on a chat's loop, in the face, on the scripted test brain
# `loop-face`, driven in headless Chromium with real touches at phone size:
# - Stop: while a reply streams, the spinner shows a Stop ball beside its
#   microphone and no Interrupt (nothing of his is unread); no action row
#   and no Done anywhere. A tap 4 px outside the Stop ball's reach does
#   nothing; a tap on its edge leaves the chat stopped. A tap on the
#   microphone's edge starts dictation; 4 px outside it does not.
# - Interrupt: words he writes while a reply streams make an Interrupt
#   ball appear; a tap outside it leaves them unread, a tap on its edge
#   gets them heard now.
# - The task menu (a right click on the card's dot, at desktop size): the
#   stopped chat reads Stopped there with Abandon; a running one offers
#   Pause and Abandon, and once abandoned, End now.
# - Edit on his message while the reply to it streams stops the chat and
#   puts the message in the box.
# - ‹ on a message with two versions while a reply streams stops the chat
#   and, once stopped, moves it to the other version.
# - Edit on a chat's first message gives it that mandate.
# Each probe lays the tap areas it found over a screenshot (probe.js):
# shots in demos/loop-face/shots.ignore (or $SHOTS). Fails, saying where,
# if any check does. Free (scripted model), about 3 min; it leaves the
# brain up: `node dev/drive.mjs down --brain loop-face`.
set -euo pipefail
cd "$(dirname "$0")/../.."
B=loop-face at=.drive.ignore/loop-face shots=${SHOTS:-demos/loop-face/shots.ignore}
drive() { node dev/drive.mjs "$1" --brain "$B" "${@:2}"; }
drive down --wipe >/dev/null
drive up >/dev/null
cargo build --locked -q --release -p harness-brain --example act
port=$(cat "$at/port")
act() { target/release/examples/act "$port" "$@"; }
mkdir -p "$at/work" "$shots"
task() { curl -s "http://127.0.0.1:$port/view" | jq -c --arg id "$1" '.rows[] | objects | .Task? // empty | select(.id == $id)'; }
kind() { task "$1" | jq -r .waiting.kind; }
unread() { curl -s "http://127.0.0.1:$port/view" | jq --arg id "$1" '[.rows["detail:" + $id].Detail.pending[]? | select(.id != null)] | length'; }
fails=0
# A page run, once more if its Chromium failed to start.
page() {
  local out
  for _ in 1 2; do
    if out=$(drive page "$@" 2>&1); then printf '%s\n' "$out"; return; fi
    grep -q webSocketDebuggerUrl <<<"$out" || break
  done
  printf '%s\n' "$out"; return 1
}
has() { if grep -qE "$3" <<<"$2"; then echo "ok    $1: $2"; else echo "FAIL  $1: wanted /$3/, got $2"; fails=$((fails + 1)); fi; }
last() { grep '^"' | jq -r . | tail -1; }
check() { if [ "$2" = "$3" ]; then echo "ok    $1: $2"; else echo "FAIL  $1: wanted $3, got $2"; fails=$((fails + 1)); fi; }
# The tap areas of chat $2's spinner at size $1, as probe.js finds them.
probe() { page --size "$1" open "$2" sleep 2500 eval "$(cat demos/loop-face/probe.js)" shot "$3" | grep '^"' | jq -c fromjson; }
# A real touch at a point of a ball's probe ($3: in or out), in a fresh phone page on chat $1.
tap() {
  local x y
  x=$(jq -r ".balls.$2.$3[0] // 0" <<<"$probe") y=$(jq -r ".balls.$2.$3[1] // 0" <<<"$probe")
  page --size phone open "$1" sleep 2500 \
    cdp Input.dispatchTouchEvent "{\"type\":\"touchStart\",\"touchPoints\":[{\"x\":$x,\"y\":$y}]}" \
    cdp Input.dispatchTouchEvent '{"type":"touchEnd","touchPoints":[]}' sleep 300 \
    eval 'document.querySelector(".compose .status").title' "${@:4}" | grep '^"' | jq -r . || true
}
balls() { jq -r '.balls | keys | join(" ")' <<<"$probe"; }
across() { jq -r ".balls.$1 | \"\(.across) px across, \(.box[0])x\(.box[1]) box\"" <<<"$probe"; }

echo "== Stop, while a reply streams"
s=$(drive chat chat "$PWD/$at/work" "slow 200 long 900")
sleep 10
probe=$(probe phone "$s" "$shots/stop-probe-phone.png")
check "the spinner's balls" "$(balls)" "centre max model stop tools"
check "the old action row" "$(jq .row <<<"$probe")" false
check "a Done button" "$(jq .done <<<"$probe")" false
for b in stop max; do echo "      $b's tap area: $(across $b)"; done
tap "$s" stop out >/dev/null
check "after a tap 4 px outside Stop, it is" "$(kind "$s")" model
check "after a tap 4 px outside the microphone, its status" "$(tap "$s" max out)" ""
has "after a tap on the microphone's edge, its status" "$(tap "$s" max in sleep 800 shot "$shots/dictating-phone.png")" "^(Connecting|Listening)$"
page --size phone open "$s" sleep 2500 eval 'document.querySelector("#panel .scroll").scrollBy(0, -400)' sleep 1500 shot "$shots/docked-phone.png" >/dev/null
tap "$s" stop in sleep 1500 shot "$shots/stopped-phone.png" >/dev/null
check "after a tap on Stop's edge, it is" "$(kind "$s")" stopped

echo
echo "== Interrupt, while a reply streams and Max's words wait"
i=$(drive chat chat "$PWD/$at/work" "slow 200 long 900")
sleep 10
probe=$(probe phone "$i" "$shots/no-interrupt-probe-phone.png")
check "with nothing of his unread, the balls" "$(balls)" "centre max model stop tools"
act say "$i" "say Heard at once." >/dev/null
sleep 1
probe=$(probe phone "$i" "$shots/interrupt-probe-phone.png")
check "with his words unread, the balls" "$(balls)" "centre interrupt max model stop tools"
echo "      interrupt's tap area: $(across interrupt)"
tap "$i" interrupt out >/dev/null
check "after a tap 4 px outside Interrupt, his unread words" "$(unread "$i")" 1
tap "$i" interrupt in sleep 1500 shot "$shots/interrupted-phone.png" >/dev/null
drive settle "$i" >/dev/null
check "after a tap on Interrupt's edge, his unread words" "$(unread "$i")" 0
check "and its reply" "$(drive log "$i" | grep -c 'Heard at once' || true)" 2
has "and its next request says" "$(drive log "$i" --full | grep -o 'interrupted you to be heard now' | head -1)" 'interrupted you to be heard now'
drive log "$i" | grep -v "^    Line" | tail -6

echo
echo "== The task menu (right click on the card's dot)"
menu() { page open "$1" sleep 2000 eval '(() => { const m = document.querySelector("#panel .bar .mini"), r = m.getBoundingClientRect(); m.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, clientX: r.left + 4, clientY: r.top + 4 })); return "" })()' sleep 500 "${@:2}"; }
tip='[...document.querySelectorAll("#tip .words .now, #tip .act.row")].map((e) => e.textContent.trim()).join(" | ")'
has "the stopped chat's menu" "$(menu "$s" eval "$tip" shot "$shots/menu-stopped.png" | last)" '^Stopped.* \| Abandon$'
p=$(drive chat chat "$PWD/$at/work" "slow 200 long 900")
sleep 3
has "a running chat's menu" "$(menu "$p" eval "$tip" shot "$shots/menu-running.png" | last)" '^Writing.* \| Pause \| Abandon$'
press='document.querySelector("#tip .act.row[aria-label=Abandon]").click()'
has "once abandoned, its menu" "$(menu "$p" eval "$press" eval "$press" sleep 1500 eval "$tip" shot "$shots/menu-abandoning.png" | last)" '\| End now$'

echo
echo "== Edit while a reply streams"
e=$(drive chat chat "$PWD/$at/work" "say Hi.")
drive settle "$e" >/dev/null
drive say "$e" "slow 200 long 900" >/dev/null
sleep 3
box=$(page open "$e" sleep 2000 eval '[...document.querySelectorAll(".log .moves .mv")].at(-1).click()' sleep 1500 eval 'document.querySelector(".compose textarea").value' shot "$shots/edit.png" | last)
check "after Edit on his message, it is" "$(kind "$e")" stopped
check "and the box holds" "$box" "slow 200 long 900"

echo "== Another version while a reply streams"
v=$(drive chat chat "$PWD/$at/work" "say One.")
drive settle "$v" >/dev/null
drive say "$v" "say Two." >/dev/null
drive settle "$v" >/dev/null
# His second message edited: it has two versions, the edit's the newer.
page open "$v" sleep 2000 eval '[...document.querySelectorAll(".log .moves .mv")].at(-1).click()' sleep 800 \
  eval 'const t = document.querySelector(".compose textarea"); t.value = "say Deux."; t.dispatchEvent(new Event("input", { bubbles: true }))' key Enter sleep 500 key Enter sleep 2000 >/dev/null
drive settle "$v" >/dev/null
drive say "$v" "slow 200 long 900" >/dev/null
sleep 3
versions=$(page open "$v" sleep 2000 eval '[...document.querySelectorAll(".versions .mv")].find((b) => b.title === "The version before").click()' \
  sleep 5000 eval '[...document.querySelectorAll(".versions")].map((v) => v.textContent).join(" ")' shot "$shots/version.png" | last)
check "after ‹ on his edited message, it is" "$(kind "$v")" max
check "on the version" "$versions" "‹1/2›"
has "and its newest reply" "$(drive log "$v" | grep '^agent:' | tail -1)" "^agent: Two[.]$"

echo "== Edit the first message"
f=$(drive chat chat "$PWD/$at/work" "say Ready.")
drive settle "$f" >/dev/null
page open "$f" sleep 2000 eval '[...document.querySelectorAll(".log .moves .mv")].at(0).click()' sleep 800 \
  eval 'const t = document.querySelector(".compose textarea"); t.value = "say Edited."; t.dispatchEvent(new Event("input", { bubbles: true }))' key Enter sleep 500 key Enter sleep 2000 >/dev/null
drive settle "$f" >/dev/null
has "its mandate, as the model reads it" "$(drive log "$f" | grep '^max:' | head -1)" "^max: say Edited[.]$"
has "and the reply" "$(drive log "$f" | grep '^agent:' | tail -1)" "^agent: Edited[.]$"

echo
echo "shots: $shots"
echo "end it with: node dev/drive.mjs down --brain loop-face"
[ "$fails" = 0 ] || { echo "$fails checks failed"; exit 1; }
echo "every check passed"
