#!/usr/bin/env bash
# Gone from the old list is never done, on the scratch brain
# `old-list-gone`: underview's streams (a scratch directory of synthetic
# items) read by code, as in demos/underview-reads.sh. Free: no model is
# called.
# - An item vanishes from a stream that reads whole: its line stays, marked
#   gone from the old list since then, and in the last row though it
#   served his first goal.
# - A stream file stops parsing: its item's line stays, marked unreadable,
#   not gone; the other stream's lines are untouched. Fixed, it reads again.
# - He lets the gone item go (Finished, as the page's "Let them go" says
#   it): where nothing can be read, his word is its check, and it leaves.
brain=old-list-gone
source "$(dirname "$0")/owed-lib.sh"
uv=$PWD/$at/underview
mkdir -p "$uv/streams"
item() { echo "{id: \"$1\", kind: \"task\", title: \"$2\", move: \"max\"}"; }
garden() { jq -n "{id: \"garden\", title: \"Garden\", items: [$1]}" >"$uv/streams/garden.json"; }
shed() { jq -n "{id: \"shed\", title: \"Shed\", items: [$(item 5 "Oil the hinges")]}" >"$uv/streams/shed.json"; }
garden "$(item 1 "Order the seed potatoes"), $(item 2 "Fix the gate latch")"
shed
underview=$(jq -cn --arg dir "$uv" '{dir: $dir, source: "underview.example", every: 1000, zone: "+13:00"}')
drive up scripted --limbs "$PWD/$at/limbs" --offer "reader=$reader" --offer "underview=$underview" >/dev/null
item1=underview.example/item:garden/1
item5=underview.example/item:shed/5
line() { attention | jq -c ".lines[] | select(.owed == \"$1\")"; }

until_owed '.lines | length == 3'
garden_goal=$(max goal "Grow the garden" | tail -1 | cut -d' ' -f2)
max order "$garden_goal" >/dev/null
max serves "$item1" "$garden_goal" >/dev/null
until_owed "[.lines[] | select(.owed == \"$item1\") | .place.goal] == [0]"
echo "== What Max owes, read from the old list; the seed potatoes serve his first goal"
owed

echo
echo "== The seed potatoes vanish from the garden stream, which reads whole"
garden "$(item 2 "Fix the gate latch")"
until_owed "[.lines[] | select(.owed == \"$item1\") | .known.stale.Unread.why] == [\"NotFound\"]"
owed
check "[[ -n \$(line $item1) ]]" "the seed potatoes are still a line he owes: gone is not done"
check "[[ \$(line $item1 | jq -r '.known.stale.Unread.since > 0 and .place == \"unplaced\"') == true ]]" "marked gone from the old list since when, in the last row"

echo
echo "== The shed stream stops parsing"
echo '{"id": "shed", "items": [' >"$uv/streams/shed.json"
until_owed "[.lines[] | select(.owed == \"$item5\") | .known.stale.Unread.why | keys[0]] == [\"Unreachable\"]"
owed
check "[[ \$(line $item5 | jq -r '.known.stale.Unread.why.Unreachable') == *shed.json* ]]" "the hinges stay, marked unreadable with the file's fault, not gone"
check "[[ \$(line underview.example/item:garden/2 | jq -r '.known.stale') == null ]]" "the gate latch, in a stream that reads, is untouched"
shed
until_owed "[.lines[] | select(.owed == \"$item5\") | .known.stale] == [null]"
echo "  the shed stream parses again: the hinges read fresh"

echo
echo "== He lets the seed potatoes go"
max finished "$item1" | tail -1
until_owed "[.lines[].owed] | index(\"$item1\") == null"
owed
check "[[ -z \$(line $item1) ]]" "it leaves by his word, the only check left for it"
echo "PASS"
