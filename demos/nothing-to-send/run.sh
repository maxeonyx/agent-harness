#!/bin/sh
# The Send button's tip, on a fresh test brain on the scripted model (free):
# with nothing typed or staged it says "Nothing to send"; with words typed,
# "Stage (Enter)"; emptied again, "Nothing to send". Fails if one is wrong.
# The brain stays running; see README.md.
set -eu
cd "$(dirname "$0")/../.."
node dev/drive.mjs down --brain nothing-to-send --wipe
node dev/drive.mjs up --brain nothing-to-send
out=$(node dev/drive.mjs page --brain nothing-to-send chat chat "say Hello." reply sleep 500 \
  eval '"empty box: " + document.querySelector(".compose .send").title' \
  shot demos/nothing-to-send/empty.ignore.png \
  type ".compose textarea" "hi" sleep 2500 \
  eval '"typed text: " + document.querySelector(".compose .send").title' \
  shot demos/nothing-to-send/typed.ignore.png \
  eval 'const t = document.querySelector(".compose textarea"); t.value = ""; t.dispatchEvent(new Event("input", { bubbles: true }))' sleep 2500 \
  eval '"emptied: " + document.querySelector(".compose .send").title')
echo "$out"
echo "$out" | grep -q 'empty box: Nothing to send"' && echo "$out" | grep -q 'typed text: Stage (Enter)"' \
  && echo "$out" | grep -q 'emptied: Nothing to send"' || { echo "FAILED: a tip is wrong"; exit 1; }
echo "ok. shots: demos/nothing-to-send/empty.ignore.png, typed.ignore.png"
echo "end it with: node dev/drive.mjs down --brain nothing-to-send"
