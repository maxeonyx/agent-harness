#!/usr/bin/env bash
# Dictation pressed again at once: on the desktop, with a fake
# microphone (`page`'s, a tone) and the dictation endpoint on the home brain's
# login. In a chat waiting on Max, a click on its blob's microphone starts
# dictation; a click stops it and, while its last words are still coming,
# a second click starts it again, and it is listening a moment later; and
# a start and stop in one go, before the microphone has opened, leaves it
# off. Each line prints the status's words; it fails at the first that is
# wrong.
set -euo pipefail
cd "$(dirname "$0")/../.."
B=(--brain dictate-again)
node dev/drive.mjs down "${B[@]}" --wipe
node dev/drive.mjs up "${B[@]}"
dir=$PWD/.drive.ignore/dictate-again/wd
mkdir -p "$dir"
chat=$(node dev/drive.mjs chat "${B[@]}" chat "$dir" "hello")
node dev/drive.mjs settle "${B[@]}" "$chat"
# A real click on a point of the microphone's edge, as the tap areas'
# probe finds it.
read -r x y < <(node dev/drive.mjs page "${B[@]}" open "$chat" sleep 2500 eval "$(cat demos/loop-face/probe.js)" | grep '^"' | jq -r 'fromjson | .balls.max.in | "\(.[0]) \(.[1])"')
mic=(cdp Input.dispatchMouseEvent "{\"type\":\"mousePressed\",\"x\":$x,\"y\":$y,\"button\":\"left\",\"clickCount\":1}"
  cdp Input.dispatchMouseEvent "{\"type\":\"mouseReleased\",\"x\":$x,\"y\":$y,\"button\":\"left\",\"clickCount\":1}")
is() { echo "eval"; echo "(() => { const s = document.querySelector(\".compose .status\").title; if (s !== \"$1\") throw new Error(\"expected '$1', got '\" + s + \"'\"); return s; })()"; }
mapfile -t listening < <(is Listening)
mapfile -t again < <(is Finishing)
mapfile -t off < <(is "")
node dev/drive.mjs page "${B[@]}" open "$chat" sleep 2500 \
  "${mic[@]}" sleep 3000 "${listening[@]}" \
  "${mic[@]}" "${mic[@]}" "${again[@]}" sleep 3000 "${listening[@]}" \
  "${mic[@]}" sleep 3000 "${off[@]}" \
  "${mic[@]}" "${mic[@]}" sleep 3000 "${off[@]}"
node dev/drive.mjs down "${B[@]}"
