#!/usr/bin/env bash
# At most one thing is taken, on the scratch brain `one-taken`, with the
# reader stand-in in place of GitHub (demos/owed-lib.sh). Free: no model
# is called.
# - Max owes reviews of #51 and #52, and a reply to a chat.
# - Two of his faces take up #51 and #52 at the same moment: the brain
#   includes both, in the order they reach it, and the later one is what is
#   taken; both faces then see that one, so the other face shows its take
#   moved.
# - He takes up the chat's reply: it replaces the take.
# - #52 leaves (he reviewed it in GitHub's page): taking it again is
#   refused, and so is saying a chat is done (his words are its check).
# - He takes #51, and Ana merges it underneath him: it stays what he has
#   taken, listed as left with "merged" by Ana and when, and no code takes
#   the next line for him.
# The line telling people what won't fit is left out (without_tell):
# demos/tell-before-leave.sh is its demo.
brain=one-taken
source "$(dirname "$0")/owed-lib.sh"
without_tell
up
ana=$(gh ana-example)
t0=1796700000000
read_pr 51 "$(pr 51 "Split the fold" "review requested" '"Max"' "[$ana]" $((t0 + 1000)))" $((t0 + 1000))
read_pr 52 "$(pr 52 "Name the grant" "review requested" '"Max"' "[$ana]" $((t0 + 2000)))" $((t0 + 2000))
dir=$PWD/$at/dir
mkdir -p "$dir"
chat=$(drive chat chat "$dir" "Fonts.
say Literata or Newsreader for the body?")
drive settle "$chat" >/dev/null
until_owed '.lines | length == 3'
echo "== What Max owes"
owed

echo
echo "== Two faces take up #51 and #52 at once"
max took "$(thing 51)" >"$at/a.out" 2>&1 &
a=$!
max took "$(thing 52)" >"$at/b.out" 2>&1 &
b=$!
wait $a $b
echo "  face A: $(tail -1 "$at/a.out")"
echo "  face B: $(tail -1 "$at/b.out")"
until_owed '.taken != null'
owed
taken=$(attention | jq -r .taken)
check "[[ '$taken' == '$(thing 51)' || '$taken' == '$(thing 52)' ]]" "one of them is taken, and both faces see which: $taken"

echo
echo "== He takes up the chat's reply"
max took "reply:$chat" | tail -1
until_owed ".taken == \"reply:$chat\""
owed

echo
echo "== Ana's #52 leaves: he reviewed it in GitHub's page"
read_pr 52 "$(pr 52 "Name the grant" approved "{Person: $ana}")" $((t0 + 9000))
until_owed '.lines | length == 2'
owed
again=$(max took "$(thing 52)" | tail -1 || true)
echo "  taking #52 again: $again"
check "[[ '$again' == *'does not owe it now'* ]]" "taking what he no longer owes is refused"
check "[[ \$(attention | jq -r .taken) == 'reply:$chat' ]]" "the chat's reply is still what he has taken"
done=$(max finished "reply:$chat" | tail -1 || true)
echo "  saying the chat is done at the face: $done"
check "[[ '$done' == refused:* ]]" "a chat is not finished from the face: his words are its check"

echo
echo "== He takes #51; Ana merges it underneath him"
max took "$(thing 51)" | tail -1
until_owed ".taken == \"$(thing 51)\""
merged="[{who: $ana, relation: \"merged\", since: $((t0 + 12000))}]"
read_pr 51 "$(pr 51 "Split the fold" merged '"Nobody"' '[]' null '{Done: null}' | sed "s/parties: \[\]/parties: $merged/")" $((t0 + 12000))
until_owed '.lines | length == 1'
owed
attention | jq -r '.left[] | "  left: \(.owed)  \(.known.says.state) by \(.by.who.name) at \(.by.since)"'
check "[[ \$(attention | jq -r .taken) == '$(thing 51)' ]]" "#51 is still what he has taken, though it left: his page says how"
check "[[ \$(attention | jq -r '.left[0] | \"\\(.owed) \\(.known.says.state) \\(.by.who.name) \\(.by.since)\"') == '$(thing 51) merged ana-example $((t0 + 12000))' ]]" "it is listed as left: merged, by Ana, and when"
check "[[ \$(attention | jq -r '.taken as \$t | [.lines[].owed] | index(\$t)') == null ]]" "no line is taken for him: the next waits for him to take it"
echo "PASS"
