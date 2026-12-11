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
#   it): where nothing can be read, his word is its check, and it leaves,
#   listed one step down; he puts it back in one act (Retracted).
# - It comes back unchanged: owed again among what he does, saying when,
#   never filed as said done. It goes again: its line returns, gone since
#   then, and that day holds across passes.
# - Unreadable, then gone from its stream: gone since it went.
# - A new item with a day that is not a day is a line on first sight,
#   marked unreadable; one with no id is counted withheld in the sweep.
# - A tracker item (the reader stand-in) let go, read again by a reading,
#   then gone again: its line returns.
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
left() { attention | jq -c ".left[] | select(.owed == \"$1\")"; }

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

echo "== He lets the seed potatoes go"
max finished "$item1" | tail -1
until_owed "[.lines[].owed] | index(\"$item1\") == null"
owed
check "[[ -z \$(line $item1) ]]" "it leaves by his word, the only check left for it"
check "[[ \$(left $item1 | jq -r .let_go) == true ]]" "listed one step down as let go by him"
max retracted "$item1" | tail -1
until_owed "[.lines[].owed] | index(\"$item1\") != null"
check "[[ \$(line $item1 | jq -r .known.stale.Unread.why) == NotFound ]]" "put back in one act: owed again, still gone from the old list"
gone1=$(line $item1 | jq -r .known.stale.Unread.since)
max finished "$item1" >/dev/null
until_owed "[.lines[].owed] | index(\"$item1\") == null"

echo
echo "== The seed potatoes come back to the garden stream, unchanged"
garden "$(item 1 "Order the seed potatoes"), $(item 2 "Fix the gate latch")"
until_owed "[.lines[] | select(.owed == \"$item1\") | .back != null] == [true]"
owed
check "[[ \$(line $item1 | jq -c '[.known.stale, .said_done, .ready]') == '[null,null,true]' ]]" "owed again, among what he does, not filed as said done"
check "[[ \$(line $item1 | jq -r '.back > $gone1') == true ]]" "saying it came back, and when"

echo
echo "== They go again"
garden "$(item 2 "Fix the gate latch")"
until_owed "[.lines[] | select(.owed == \"$item1\") | .known.stale.Unread.why] == [\"NotFound\"]"
gone2=$(line $item1 | jq -r .known.stale.Unread.since)
check "[[ $gone2 -gt $gone1 ]]" "the line returns, gone since this time, not the first"
sleep 3
check "[[ \$(line $item1 | jq -r .known.stale.Unread.since) == $gone2 ]]" "the gone day holds across passes"

echo
echo "== The shed stream stops parsing, then comes back without the hinges"
echo '{"id": "shed", "items": [' >"$uv/streams/shed.json"
until_owed "[.lines[] | select(.owed == \"$item5\") | .known.stale.Unread.why | keys[0]] == [\"Unreachable\"]"
unreadable=$(line $item5 | jq -r .known.stale.Unread.since)
sleep 2
jq -n '{id: "shed", title: "Shed", items: []}' >"$uv/streams/shed.json"
until_owed "[.lines[] | select(.owed == \"$item5\") | .known.stale.Unread.why] == [\"NotFound\"]"
check "[[ \$(line $item5 | jq -r .known.stale.Unread.since) -gt $unreadable ]]" "gone since it went, not since it was unreadable"

echo
echo "== A new item whose day is not a day, and one with no id"
garden "$(item 2 "Fix the gate latch"), $(item 3 "Prune the roses" | sed 's/}$/, due: "next tuesday"}/'), {kind: \"task\", title: \"Nameless\"}"
until_owed "[.lines[].owed] | index(\"underview.example/item:garden/3\") != null"
owed
check "[[ \$(line underview.example/item:garden/3 | jq -r '.known.stale.Unread.why.Malformed') == *due* ]]" "the roses are a line on first sight, marked unreadable with the fault"
withheld=$(curl -sk "https://127.0.0.1:$(port)/view" | jq -c '[.. | objects | select(has("withheld")) | .withheld[]?] | map(.asked)')
echo "  withheld: $withheld"
check "[[ \$withheld == *'no id'* ]]" "the nameless item is counted as withheld, not dropped unsaid"

echo
echo "== A tracker item goes, he lets it go, a reading shows it back, then it goes again"
t=tracker.example/item:7
tracker() { state "{reading: {thing: \"$t\", says: {name: \"7\", title: \"$1\", url: null, state: \"open\", whose: \"Max\", parties: [], failing: false, ended: null, due: null, not_before: null, details: []}, changed_at: null}}"; }
tracker "Return the ladder"
state "{sweep: {source: \"tracker.example\", read: [\"$t\"]}}"
until_owed "[.lines[].owed] | index(\"$t\") != null"
state "{sweep: {source: \"tracker.example\", read: [], unread: {\"$t\": \"NotFound\"}}}"
until_owed "[.lines[] | select(.owed == \"$t\") | .known.stale.Unread.why] == [\"NotFound\"]"
max finished "$t" >/dev/null
until_owed "[.lines[].owed] | index(\"$t\") == null"
tracker "Return the ladder to Ana"
sleep 1
state "{sweep: {source: \"tracker.example\", read: [], unread: {\"$t\": \"NotFound\"}}}"
until_owed "[.lines[].owed] | index(\"$t\") != null"
check "[[ -n \$(line $t) ]]" "read again then gone again: the line returns"
echo "PASS"
