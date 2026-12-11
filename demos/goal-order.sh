#!/usr/bin/env bash
# His goals in order, on the scratch brain `goal-order`, with the reader
# stand-in in place of GitHub (demos/owed-lib.sh). Free: no model is
# called (his chat runs on the scripted model).
# - He states two goals and orders them; #41 serves the first, #42 the
#   second: #41 comes first, though #42 is older.
# - His chat agent sets his goal order citing a message that is not his:
#   refused.
# - He says "the leave comes before the reader" to the chat, and it sets
#   the order citing those words: #42 comes first, and the face shows his
#   words beside the order.
# - #41 cannot be done before #43, which serves nothing: #43 takes #41's
#   place, and #41 waits. #43 waiting on #41 would close a cycle: refused.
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
check "[[ \$(attention | jq -r '.lines[0].owed') == '$(thing 41)' ]]" "#41 first: it serves his first goal"

echo
echo "== His chat agent sets the order, citing nothing of his"
dir=$PWD/$at/dir
mkdir -p "$dir"
chat=$(drive chat chat "$dir" "Plans.
tool order_goals {\"order\": [\"$leave\", \"$reader\"], \"words\": \"0000000000000000.1.0\"}
say Done.")
drive settle "$chat" >/dev/null
drive log "$chat" | grep -i -m1 "not a message\|refused\|cite" || true
check "[[ \$(attention | jq -r '.lines[0].owed') == '$(thing 41)' ]]" "the order is unchanged"

echo
echo "== He says the leave comes before the reader; his chat sets the order citing those words"
words=$(max say "$chat" "The leave comes before the reader.
say Noted." | tail -1 | cut -d' ' -f2)
drive settle "$chat" >/dev/null
max say "$chat" "Set it.
tool order_goals {\"order\": [\"$leave\", \"$reader\"], \"words\": \"$words\"}
say Set." | tail -1
until_owed ".words == \"$words\""
owed
attention | jq -c '{ordered, words}'
check "[[ \$(attention | jq -r '.lines[0].owed') == '$(thing 42)' ]]" "#42 first, on his words"

echo
echo "== #41 cannot be done before #43; #43 waiting on #41 would close a cycle"
max needs "$(thing 41)" "$(thing 43)" | tail -1
until_owed "[.lines[] | select(.owed == \"$(thing 41)\") | .ready] == [false]"
owed
check "[[ \$(attention | jq -c '[.lines[] | select(.owed == \"$(thing 43)\") | .place]') == '[{\"goal\":1}]' ]]" "#43 takes #41's place"
max needs "$(thing 43)" "$(thing 41)" | tail -1 || true
