#!/usr/bin/env bash
# What Max owes, in an order computed from facts alone, on scratch brains
# with the reader stand-in in place of GitHub and a tracker
# (demos/owed-lib.sh). Free: no model is called.
# - A review asked of his team is not asked of him: not owed.
# - A review asked of him by name, Ana blocked on it, comes first, before
#   older things nobody waits on, and before a chat waiting on him (an
#   agent waiting is not a person waiting).
# - A tracker item assigned to him about pull request #34, which GitHub has
#   not been read for, is that pull request: one line, keyed by #34. Once
#   GitHub's reading of #34 says it is someone else's move, it leaves,
#   whatever the tracker says.
# - A placer agent proposes what a thing serves: it shows as a proposal,
#   and nothing moves. No fact an agent can state ranks or places.
# - The same readings, arriving in the opposite order on a second brain,
#   give the same order.
t0=1796700000000
ana='{source: "github.com", name: "ana-example"}'
team='{source: "github.com", name: "octo-org/reviewers"}'

# The readings, in the order given: each a function stating one pass.
r31() { read_pr 31 "$(pr 31 "Bump the parser" "review requested" "{Outside: $team}" '[]' $((t0 + 1000)))" $((t0 + 1000)); }
r32() { read_pr 32 "$(pr 32 "Retry the sweep" "review requested" '"Max"' "[$ana]" $((t0 + 9000)))" $((t0 + 9000)); }
r33() { read_pr 33 "$(pr 33 "Cache the plan" approved '"Max"' '[]' $((t0 + 2000)))" $((t0 + 2000)); }
r7() {
  state "{reading: {thing: \"tracker.example/item:work/7\", says: {name: \"7\", title: \"Land the reader rename\", url: null,
    state: \"open\", whose: \"Max\", parties: [], failing: false, ended: null, due: null, not_before: null, details: [],
    about: {source: \"github.com\", kind: \"pr\", name: \"octo-org/widgets#34\"}, since: $((t0 + 3000))}, changed_at: null}}"
  state '{sweep: {source: "tracker.example", read: ["tracker.example/item:work/7"]}}'
}
things() { attention | jq -c '[.lines[] | select(.thing) | .thing]'; }

# The line telling people what won't fit is left out (without_tell):
# demos/tell-before-leave.sh is its demo.
brain=order-from-facts
source "$(dirname "$0")/owed-lib.sh"
without_tell
up
r31
r32
r33
r7
dir=$PWD/$at/dir
mkdir -p "$dir"
chat=$(drive chat chat "$dir" "Fonts.
say Literata or Newsreader for the body?")
drive settle "$chat" >/dev/null
until_owed '.lines | length == 4'
echo "== What Max owes"
owed
check "[[ \$(attention | jq -r '[.lines[].owed] | index(\"$(thing 31)\")') == null ]]" "#31, asked of his team, is not his"
check "[[ \$(attention | jq -r '.lines[0].owed') == '$(thing 32)' ]]" "#32 is first: Ana waits on him by name"
check "[[ \$(attention | jq -r '.lines[-1].owed') == 'reply:$chat' ]]" "the chat waits after the things he owes, oldest first"
check "[[ \$(attention | jq -r '[.lines[].owed] | index(\"tracker.example/item:work/7\")') == null ]]" "the tracker's item is #34's line, not one of its own"
first=$(things)

echo
echo "== A placer agent proposes that the chat serves his goal"
goal=$(max goal "Ship the reader" | tail -1 | cut -d' ' -f2)
placer=$(drive chat placer - "Place.
tool serves {\"owed\": \"reply:$chat\", \"goal\": \"$goal\"}
say Placed.")
drive settle "$placer" >/dev/null
until_owed '.proposals | length == 1'
owed
attention | jq -r '.proposals[] | "  proposed by \(.by): \(.plan | tostring)"'
check "[[ \$(attention | jq -c \"[.lines[] | select(.task == \\\"$chat\\\") | .serves]\") == '[null]' ]]" "the chat serves no goal until he accepts"
check "[[ '$(things)' == '$first' ]]" "nothing moved"

echo
echo "== GitHub is read for #34: it is Ben's move, whatever the tracker says"
read_pr 34 "$(pr 34 "Rename the reader" "changes requested" '{Person: {source: "github.com", name: "ben-example"}}')" $((t0 + 4000))
until_owed "[.lines[].owed] | index(\"$(thing 34)\") == null"
owed
drive down >/dev/null

echo
echo "== The same readings, the other way round, on a second brain"
brain=order-from-facts-2
source "$(dirname "$0")/owed-lib.sh"
without_tell
up
r7
r33
r32
r31
until_owed '.lines | length == 3'
owed
check "[[ '$(things)' == '$first' ]]" "the same order: $(things)"
