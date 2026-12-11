#!/usr/bin/env bash
# Underview's streams, read by code into the record: an item that is
# Max's move is a line he owes; one about a pull request is that pull
# request's line, and GitHub's reading decides it once there is one; an
# item that leaves its stream leaves what he owes by itself. The streams
# are a scratch directory of synthetic items; the reader never writes to
# it. Scripted model, no cost.
brain=underview-reads
source "$(dirname "$0")/owed-lib.sh"
uv=$PWD/$at/underview
mkdir -p "$uv/streams"
item() { echo "{id: \"$1\", kind: \"task\", title: \"$2\", move: $3, url: ${4:-null}, updated: \"2026-12-0${5:-1}T09:00:00+13:00\"}"; }
streams() { jq -n "{id: \"garden\", title: \"Garden\", items: [$1]}" >"$uv/streams/garden.json"; }
streams "$(item 1 "Order the seed potatoes" '"max"' null 1), $(item 2 "Fix the gate latch" '"ana"' null 2), $(item 3 "Review the irrigation change" '"max"' '"https://github.com/Octo-Org/widgets/pull/40"' 3)"
echo '{}' >"$uv/item-state.json"
underview=$(jq -cn --arg dir "$uv" '{dir: $dir, source: "underview.example", every: 1000, zone: "+13:00"}')
drive up scripted --limbs "$PWD/$at/limbs" --offer "reader=$reader" --offer "underview=$underview" >/dev/null
item1=underview.example/item:garden/1

until_owed '.lines | length == 2'
echo "== What Max owes, read from the streams"
owed
check "[[ \$(attention | jq -r '[.lines[].owed] | index(\"underview.example/item:garden/2\")') == null ]]" "the gate latch is Ana's move, not his"
check "[[ \$(attention | jq -r '[.lines[].owed] | index(\"$(thing 40)\")') != null ]]" "the irrigation item is pull request #40's line"

echo
echo "== GitHub reads #40: Ana's move now, so it leaves, whatever the stream says"
read_pr 40 "$(pr 40 "Irrigation change" "changes requested" "{Person: $(gh ana)}")"
until_owed '.lines | length == 1'
owed
check "[[ \$(attention | jq -r '.lines[0].owed') == '$item1' ]]" "only the seed potatoes are left"

echo
echo "== The seed potatoes leave their stream; the gate latch becomes his"
streams "$(item 2 "Fix the gate latch" '"max"' null 4), $(item 3 "Review the irrigation change" '"max"' '"https://github.com/Octo-Org/widgets/pull/40"' 3)"
until_owed '[.lines[].owed] == ["underview.example/item:garden/2"]'
owed
check "[[ \$(attention | jq -r '[.lines[].owed] | index(\"$item1\")') == null ]]" "the seed potatoes left by themselves, with nobody saying done"
