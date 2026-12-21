#!/usr/bin/env bash
# The chat's docked blob shows what a click does. First the sheet
# (sheet.mjs: the blob in each state, from main and from this tree, under
# a mouse on each ball, with and without the walls between their regions,
# and what its drawing costs with no mouse). Then a scripted chat with a
# long reply, scrolled up so its blob docks on the line above the entry
# box, on the scripted test brain `blob-hover`:
# - desktop: the blob's centre is 10 px above the line; a mouse on the
#   centre turns it to a down arrow and a hint names "Scroll to the
#   bottom", on the microphone "Dictate"; a click on the centre scrolls to
#   the bottom;
# - phone (412x915): a tap on the microphone just below the line, on the
#   entry box's side, starts dictation and goes to the bottom, with no
#   hover first, and its key then reads "Stop dictating".
# Shots in demos/blob-hover/shots.ignore. Fails, saying where, if a check
# does. Free (scripted model), about 2 min. The brain stays up, so you can
# hover it yourself: the link it prints, then the chat's link.
set -euo pipefail
cd "$(dirname "$0")/../.."
B=blob-hover shots=demos/blob-hover/shots.ignore
drive() { node dev/drive.mjs "$1" --brain "$B" "${@:2}"; }
node demos/blob-hover/sheet.mjs --out "$shots"
drive down --wipe >/dev/null
drive up
dir=$PWD/.drive.ignore/$B/wd
mkdir -p "$dir"
chat=$(drive chat chat "$dir" "long 400")
drive settle "$chat" --timeout 60 >/dev/null
fails=0
check() { if [ "$2" = "$3" ]; then echo "ok: $1 $2"; else echo "FAIL: $1 $2, not $3"; fails=$((fails + 1)); fi; }
# The last line a page run printed, unquoted.
last() { grep -v 'GL Driver' | grep '^"' | tail -1 | jq -r .; }
S='document.querySelector(".pane > .scroll")'
up="$S.scrollBy(0, -500)"
left="String(Math.round($S.scrollHeight - $S.scrollTop - $S.clientHeight))"
# Where the docked blob's centre and microphone take a mouse, found by
# moving one over every other pixel of the dock (as demos/loop-face's
# probe does), and how far the blob's middle sits above the line.
find='JSON.stringify((() => {
  const panel = document.querySelector("#panel"), d = document.querySelector(".pane > .dock").getBoundingClientRect();
  const at = {};
  for (let y = Math.round(d.top); y < d.bottom; y += 2) for (let x = Math.round(d.left); x < d.right; x += 2) {
    panel.dispatchEvent(new PointerEvent("pointermove", { clientX: x, clientY: y, pointerType: "mouse", bubbles: true }));
    const b = panel.dataset.ball;
    if (b) (at[b] ??= []).push([x, y]);
  }
  panel.dispatchEvent(new PointerEvent("pointerleave", { pointerType: "mouse" }));
  const mid = (ps) => ps.reduce(([sx, sy], [x, y]) => [sx + x / ps.length, sy + y / ps.length], [0, 0]).map(Math.round);
  const line = document.querySelector(".pane > .scroll").getBoundingClientRect().bottom;
  return { centre: mid(at.centre), mic: mid(at.max), above: Math.round(line - (d.top + d.bottom) / 2) };
})())'
desk=$(drive page open "$chat" sleep 1000 eval "$up" sleep 800 eval "$find" | last)
phone=$(drive page --size 412x915@2.625 open "$chat" sleep 1000 eval "$up" sleep 800 eval "$find" | last)
echo "desktop: $desk"; echo "phone: $phone"
check "on the desktop the docked blob's middle is above the line by" "$(jq -r .above <<<"$desk")" 10
check "on the phone the docked blob's middle is above the line by" "$(jq -r .above <<<"$phone")" 10
move() { printf '{"type":"mouseMoved","x":%s,"y":%s}' $(jq -r ".$1 | .[0], .[1]" <<<"$desk"); }
press() { printf '{"type":"mouse%s","x":%s,"y":%s,"button":"left","clickCount":1}' "$1" $(jq -r '.centre | .[0], .[1]' <<<"$desk"); }
hint='JSON.stringify([document.querySelector("#panel").dataset.ball, document.querySelector("#hint").hidden ? "" : document.querySelector("#hint").textContent])'
out=$(drive page open "$chat" sleep 1000 eval "$up" sleep 800 \
  cdp Input.dispatchMouseEvent "$(move centre)" sleep 700 shot "$PWD/$shots/desktop-centre.png" eval "$hint" \
  cdp Input.dispatchMouseEvent "$(move mic)" sleep 300 shot "$PWD/$shots/desktop-mic.png" eval "$hint" \
  cdp Input.dispatchMouseEvent "$(move centre)" sleep 300 cdp Input.dispatchMouseEvent "$(press Pressed)" cdp Input.dispatchMouseEvent "$(press Released)" sleep 1500 eval "$left" \
  | grep -v 'GL Driver' | grep '^"' | jq -r .)
check "a mouse on the centre:" "$(sed -n 1p <<<"$out")" '["centre","Scroll to the bottom"]'
check "a mouse on the microphone:" "$(sed -n 2p <<<"$out")" '["max","Dictate"]'
check "after a click on the centre, px left below the view:" "$(sed -n 3p <<<"$out")" 0
mic=$(jq -c '.mic' <<<"$phone")
touch=$(jq -nc --argjson m "$mic" '{type: "touchStart", touchPoints: [{x: $m[0], y: ($m[1] + 6)}]}')
keys='JSON.stringify([...document.querySelectorAll(".pane > .keys button")].map((b) => b.textContent))'
out=$(drive page --size 412x915@2.625 open "$chat" sleep 1000 eval "$up" sleep 800 \
  cdp Input.dispatchTouchEvent "$touch" cdp Input.dispatchTouchEvent '{"type":"touchEnd","touchPoints":[]}' sleep 2000 \
  shot "$PWD/$shots/phone-dictating.png" eval "$keys" eval "$left" \
  | grep -v 'GL Driver' | grep '^"' | jq -r .)
check "on the phone, after a tap 6 px below the microphone's middle, the keys" "$(sed -n 1p <<<"$out")" '["Scroll to the bottom","Stop dictating"]'
check "and px left below the view:" "$(sed -n 2p <<<"$out")" 0
echo "shots: $shots"
echo "the chat: #$chat; end it with: node dev/drive.mjs down --brain $B"
[ "$fails" = 0 ] || { echo "$fails checks failed"; exit 1; }
