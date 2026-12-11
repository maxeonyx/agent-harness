#!/usr/bin/env bash
# Gold: what needs Max, in order. Seven scripted chats each ask Max
# something and wait on him. The page shows his queue as a numbered list
# at the top left, number 1 largest, each with how long it has waited, and
# the same gold numbers on the chats' nodes and on the marks at the screen's
# edge. The order is Max's, computed from facts: with no goals of his,
# oldest first. "4 more" opens the rest. Hovering an item lifts its
# node's number. A tap on number 1 opens that chat, as a tap on its node
# does; on a desktop the list moves to the top right, clear of the card. Screenshots wide and on a phone into
# demos/gold/shots.ignore (SHOTS=DIR for another). Scripted: no model call.
# Leaves the brain up.
set -euo pipefail
cd "$(dirname "$0")/../.."
b=gold
shots=${SHOTS:-$PWD/demos/gold/shots.ignore}
mkdir -p "$shots"
node dev/drive.mjs down --brain $b --wipe
node dev/drive.mjs up --brain $b
drive() { node dev/drive.mjs "$1" --brain $b "${@:2}"; }
page() { drive page "$@" 2>&1 | grep -v "WebGL"; }
dir=$PWD/.drive.ignore/$b/dir
mkdir -p "$dir"
ask() { drive chat chat "$dir" "$1
say $2"; }
finance=$(ask "Financial planning." "The two KiwiSaver funds side by side: which one?")
gift=$(ask "Dad's birthday." "Two gift picks with prices: the first or the second?")
photos=$(ask "The photo server's backup." "The off-site backup finished and a test restore passed. Look, then I close this.")
review=$(ask "A teammate's review." "Sam's PR waits on your review: 300 lines, the cache change.")
fonts=$(ask "The page's fonts." "Literata or Newsreader for the chat's body?")
boat=$(ask "The boat's hull." "Plywood or fibreglass for the hull?")
learn=$(ask "Learning Rust." "Today's exercise is ready: lifetimes in iterators.")
for c in $finance $gift $photos $review $fonts $boat $learn; do drive settle "$c" >/dev/null; done
echo "== seven chats wait on Max; what he owes, oldest first:"
port=$(cat .drive.ignore/$b/port)
curl -sk "https://127.0.0.1:$port/view" | jq -r '.rows[] | select(.Attention) | .Attention.lines[] | "\(.owed) \(.title)"'

shot() { page "$@"; }

for size in wide phone; do
  flag=(); [[ $size == phone ]] && flag=(--size phone)
  shot "${flag[@]}" wait "#gold .first" sleep 1500 shot "$shots/first-$size.png" \
    click "#gold .more" sleep 400 shot "$shots/all-$size.png"
done
echo "== hovering number 1 lifts its node's number too; the page in a dark system theme is the same page"
page wait "#gold .first" hover "#gold .first" sleep 400 shot "$shots/hover-wide.png"
page cdp Emulation.setEmulatedMedia '{"features":[{"name":"prefers-color-scheme","value":"dark"}]}' \
  wait "#gold .first" sleep 1500 shot "$shots/dark-wide.png"
page --size phone cdp Emulation.setEmulatedMedia '{"features":[{"name":"prefers-color-scheme","value":"dark"}]}' \
  wait "#gold .first" sleep 1500 shot "$shots/dark-phone.png"
echo "== a tap on number 1 opens its chat"
page --size phone wait "#gold .first" click "#gold .first" wait "#panel:not([hidden])" sleep 1200 \
  eval "location.hash" shot "$shots/opened-phone.png"
page wait "#gold .first" click "#gold .first" wait "#panel:not([hidden])" sleep 1200 \
  eval "location.hash" eval "document.querySelector('#gold').dataset.side" shot "$shots/opened-wide.png"
echo "shots in $shots"
echo "end it with: node dev/drive.mjs down --brain $b"
