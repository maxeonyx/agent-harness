#!/usr/bin/env bash
# A chat hands a chore in real pages to a browser agent, on the test brain
# `browser`: README.md says what happens. Every role runs on Sonnet at low
# effort (MODEL=... for another, LOGIN=DB for another login).
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain browser "${@:2}"; }
at=.drive.ignore/browser
dir=$PWD/target/browser-demo
rm -rf "$dir"
mkdir -p "$dir"
site=$PWD/demos/browser/site
sed -e "s|RECEIPTS|file://$site/receipts.html|" -e "s|CLAIM|file://$site/claim.html|" \
  demos/browser/mandate.md > "$dir/mandate.md"
trap 'drive down' EXIT
drive down --wipe
drive up "${MODEL:-sonnet/low}" ${LOGIN:+--login "$LOGIN"}
port=$(cat "$at/port")
c() { curl -sS "http://127.0.0.1:$port$1"; }
root='.rows[] | .Task // empty | select(.owner == null)'
waits_on_max() { [ "$(c /view 2>/dev/null | jq -r "$root | .waiting.kind")" = max ]; }

echo "== Max asks a chat, in the chat role:"
cat "$dir/mandate.md"
echo
chat=$(drive chat chat "$dir" "$(cat "$dir/mandate.md")")
until waits_on_max; do sleep 1; done
grep -E 'browser|tab|passed|spawn|responded' "$at/brain.log" | cut -c1-170
echo
# The browser the limb launched, whose profile is in the browser set's state,
# or the one the machine keeps.
browser=$(ls -d "$at"/state/harness/limbs/*/browser/profile 2>/dev/null \
  || jq -r .attach "${XDG_CONFIG_HOME:-$HOME/.config}/agent-harness/browser.json")
echo
echo "== What the browser shows, read over DevTools"
node demos/browser/look.mjs "$browser"

echo
echo "== Handed to Max: the tab, still open"
handed=$(c /view | jq -c "$root | .handed[]")
echo "$handed" | jq -r '"  \(.id)  \(.tool) `\(.name // "")`"' 2>/dev/null || echo "$handed"
call=$(echo "$handed" | jq -r 'select(.tool == "tab") | .id' | head -1)
echo
echo "== Max has checked it and closes the tab: Stop on the call"
"$(drive bin act)" "$port" stop "$call"
until [ -z "$(c /view | jq -c "$root | .handed[]")" ]; do sleep 0.5; done
node demos/browser/look.mjs "$browser"
echo
echo "== Max says the work is done, and the chat writes its result"
"$(drive bin act)" "$port" done "$chat"
until grep -q 'the task is done' "$at/brain.log"; do sleep 0.5; done
sleep 0.5
sed -n '/the task is done/,$p' "$at/brain.log"
