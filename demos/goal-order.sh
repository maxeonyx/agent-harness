#!/usr/bin/env bash
# His goals in order, and what an agent may do to them, on the scratch
# brain `goal-order`, with the reader stand-in in place of GitHub
# (demos/owed-lib.sh). Free: no model is called (his chats run on the
# scripted model).
# - He states two goals and orders them; #41 serves the first, #42 the
#   second: #41 comes first, though #42 is older.
# - His chat agent proposes dropping his first goal, that #42 serves his
#   first goal, that #43 waits on a pull request nobody has read, and an
#   order citing "Thanks, looks fine.": nothing he sees moves, and each
#   shows as the agent's proposal, the order beside those words.
# - Another chat proposes an order citing words he said to the first
#   chat, or citing nothing: refused.
# - He declines the order on "Thanks, looks fine."; says "The leave comes
#   before the reader." and the chat proposes that order: still nothing
#   moves until he accepts it, and then #42 comes first.
# - #41 cannot be done before #43: #43 takes #41's place, and #41 waits.
#   #43 waiting on #41 would close a cycle: refused.
# - Two chats propose what #43 serves: both stand, each with its author.
#   The one the first chat replaced is listed one step down as replaced.
#   His decline of it is taken, and the newer ones stay open. Once #42
#   merges, the proposal about it is listed as about a thing he no longer
#   owes, not open.
brain=goal-order
source "$(dirname "$0")/owed-lib.sh"
up
t0=1796700000000
read_pr 41 "$(pr 41 "Rename the reader" approved '"Max"' '[]' $((t0 + 5000)))" $((t0 + 5000))
read_pr 42 "$(pr 42 "Write the handover" approved '"Max"' '[]' $((t0 + 1000)))" $((t0 + 1000))
read_pr 43 "$(pr 43 "Split the limb" approved '"Max"' '[]' $((t0 + 9000)))" $((t0 + 9000))
until_owed '.lines | length == 3'
echo "== With no goal order: oldest first"
owed

echo
echo "== He states his goals, orders them, and says what serves which"
reader=$(max goal "Ship the reader" | tail -1 | cut -d' ' -f2)
leave=$(max goal "Hand over before the leave" | tail -1 | cut -d' ' -f2)
max serves "$(thing 41)" "$reader" | tail -1
max serves "$(thing 42)" "$leave" | tail -1
max order "$reader" "$leave" | tail -1
until_owed '.lines[0].place.goal == 0'
owed
first() { attention | jq -r '.lines[0].owed'; }
check "[[ \$(first) == '$(thing 41)' ]]" "#41 first: it serves his first goal"
before=$(attention | jq -c '{lines: [.lines[] | select(.thing) | {owed, place, ready, serves}], goals, ordered}')

echo
echo "== His chat agent proposes: drop his first goal, #42 serves it, #43 waits on an unread #999, and an order on \"Thanks, looks fine.\""
dir=$PWD/$at/dir
mkdir -p "$dir"
chat=$(drive chat chat "$dir" "Plans.
say Ok.")
drive settle "$chat" >/dev/null
fine=$(max say "$chat" "Thanks, looks fine.
tool goal {\"id\": \"$reader\", \"name\": \"Ship the reader\", \"kind\": \"goal\", \"dropped\": true}
tool serves {\"owed\": \"$(thing 42)\", \"goal\": \"$reader\"}
tool needs {\"owed\": \"$(thing 43)\", \"on\": \"github.com/pr:octo-org/widgets#999\", \"holds\": true}
say Proposed." | tail -1 | cut -d' ' -f2)
drive settle "$chat" >/dev/null
max say "$chat" "Go on.
tool order_goals {\"order\": [\"$leave\", \"$reader\"], \"words\": \"$fine\"}
say Proposed." | tail -1
drive settle "$chat" >/dev/null
until_owed '.proposals | length == 4'
owed
attention | jq -r '.proposals[] | "  proposed by \(.by): \(.plan | tostring)\(if .words then "  citing: \(.words)" else "" end)"'
after=$(attention | jq -c '{lines: [.lines[] | select(.thing) | {owed, place, ready, serves}], goals, ordered}')
check "[[ '$before' == '$after' ]]" "nothing he sees moved: his goals, his order, every line's place, goal and readiness"
check "[[ \$(attention | jq -r '[.proposals[] | select(.plan.GoalOrder)][0].words') == *'Thanks, looks fine.'* ]]" "the proposed order shows the words it cites"

echo
echo "== Another chat proposes an order citing his words to the first chat, then citing nothing"
other=$(drive chat chat "$dir" "Plans too.
tool order_goals {\"order\": [\"$leave\", \"$reader\"], \"words\": \"$fine\"}
tool order_goals {\"order\": [\"$leave\", \"$reader\"]}
say Done.")
drive settle "$other" >/dev/null
refused=$(drive log "$other" | grep -c "did not say to the quoting task" || true)
echo "  refusals: $refused"
check "[[ $refused == 2 ]]" "both refused by the fold"
check "[[ \$(attention | jq '.proposals | length') == 4 ]]" "no proposal added"

echo
echo "== He declines the order on \"Thanks, looks fine.\""
max fact "$(attention | jq -c '{Declined: [.proposals[] | select(.plan.GoalOrder)][0].plan}')" | tail -1
until_owed '[.proposals[] | select(.plan.GoalOrder)] | length == 0'
echo "  proposals left: $(attention | jq '.proposals | length')"

echo
echo "== He says the leave comes before the reader; the chat proposes that order citing his words"
words=$(max say "$chat" "The leave comes before the reader.
say Noted." | tail -1 | cut -d' ' -f2)
drive settle "$chat" >/dev/null
max say "$chat" "Cite them.
tool order_goals {\"order\": [\"$leave\", \"$reader\"], \"words\": \"$words\"}
say Proposed." | tail -1
until_owed '[.proposals[] | select(.plan.GoalOrder)] | length == 1'
attention | jq -r '[.proposals[] | select(.plan.GoalOrder)][0] | "  proposed: \(.plan | tostring)  citing: \(.words)"'
check "[[ \$(first) == '$(thing 41)' ]]" "#41 still first: a proposal moves nothing"
echo "  he accepts it:"
max fact "$(attention | jq -c '[.proposals[] | select(.plan.GoalOrder)][0].plan')" | tail -1
until_owed '.lines[0].place.goal == 0 and .ordered[0] == "'"$leave"'"'
owed
check "[[ \$(first) == '$(thing 42)' ]]" "#42 first, once he accepted the order"

echo
echo "== Both chats propose what #43 serves; the first replaces its own; he declines what he saw"
serves43() { attention | jq -c "[.proposals[] | select(.plan.Serves.owed.Thing.name == \"octo-org/widgets#43\" and .became == null)]"; }
replaced43() { attention | jq -c "[.proposals[] | select(.plan.Serves.owed.Thing.name == \"octo-org/widgets#43\" and .became.Replaced)]"; }
max say "$chat" "And #43?
tool serves {\"owed\": \"$(thing 43)\", \"goal\": \"$leave\"}
say Proposed." | tail -1
until_owed "[.proposals[] | select(.plan.Serves.owed.Thing.name == \"octo-org/widgets#43\")] | length == 1"
seen=$(serves43 | jq -c '.[0].plan')
drive settle "$chat" >/dev/null
max say "$chat" "On second thoughts.
tool serves {\"owed\": \"$(thing 43)\", \"goal\": \"$reader\"}
say Proposed." | tail -1
drive settle "$chat" >/dev/null
third=$(drive chat chat "$dir" "Me too.
tool serves {\"owed\": \"$(thing 43)\", \"goal\": \"$reader\"}
say Done.")
drive settle "$third" >/dev/null
until_owed "[.proposals[] | select(.plan.Serves.owed.Thing.name == \"octo-org/widgets#43\" and .became == null)] | length == 2"
serves43 | jq -r '.[] | "  proposed by \(.by): \(.plan.Serves | tostring)"'
replaced43 | jq -r '.[] | "  one step down, by \(.by): \(.plan.Serves | tostring), replaced at \(.became.Replaced)"'
check "[[ \$(replaced43 | jq -c '[.[].plan]') == '[$seen]' ]]" "the proposal the first chat replaced is listed as replaced, with its author"
check "[[ \$(serves43 | jq '[.[].by] | unique | length') == 2 ]]" "another chat's proposal stands beside the first chat's, each with its author"
declined=$(max fact "{\"Declined\": $seen}" | tail -1)
echo "  he declines what he saw (since replaced): $declined"
check "[[ '$declined' != refused* ]]" "his decline of a replaced proposal is not refused"
check "[[ \$(serves43 | jq 'length') == 2 ]]" "the newer proposals stay for him to see"
check "[[ \$(replaced43 | jq 'length') == 0 ]]" "the replaced one he declined is gone"

echo
echo "== #42 merges: the proposal that #42 serves his reader goal is listed as about a thing he no longer owes"
about42() { attention | jq -c '[.proposals[] | select(.plan.Serves.owed.Thing.name == "octo-org/widgets#42") | .became]'; }
check "[[ \$(about42) == '[null]' ]]" "open while he owes #42"
read_pr 42 "$(pr 42 "Write the handover" merged '"Nobody"' '[]' null '{Done: null}')" $((t0 + 20000))
until_owed '[.lines[].owed] | index("'"$(thing 42)"'") == null'
echo "  now: $(about42)"
check "[[ \$(about42) == '[\"NotOwed\"]' ]]" "a proposal about a thing he no longer owes is listed as such, not open, not hidden"

echo
echo "== #41 cannot be done before #43; #43 waiting on #41 would close a cycle"
max needs "$(thing 41)" "$(thing 43)" | tail -1
until_owed "[.lines[] | select(.owed == \"$(thing 41)\") | .ready] == [false]"
owed
check "[[ \$(attention | jq -c '[.lines[] | select(.owed == \"$(thing 43)\") | .place]') == '[{\"goal\":1}]' ]]" "#43 takes #41's place"
cycle=$(max needs "$(thing 43)" "$(thing 41)" | tail -1 || true)
echo "  $cycle"
check "[[ '$cycle' == *cycle* ]]" "the reverse edge is refused as a cycle"
echo "PASS"
