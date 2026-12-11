#!/usr/bin/env bash
# A chat that fails mid-way with Max stays what he owes, on the scratch
# brain `chat-stops` (demos/owed-lib.sh). Free: the chat runs on the
# scripted model.
# - A chat ends its turn: he owes it a reply, and cannot dismiss it, since
#   his words are its check.
# - He answers; the provider rejects the request and the chat fails. Its
#   line stays, marked stopped, instead of vanishing.
# - He takes it and dismisses it: only then it leaves.
brain=chat-stops
source "$(dirname "$0")/owed-lib.sh"
up
dir=$PWD/$at/dir
mkdir -p "$dir"
line() { attention | jq -c "[.lines[] | select(.owed == \"reply:$chat\") | {owed, stopped: (.stopped != null)}]"; }

echo "== A chat ends its turn facing him"
chat=$(drive chat chat "$dir" "Hello.
say Hi, what next?")
drive settle "$chat" >/dev/null
until_owed "[.lines[].owed] | index(\"reply:$chat\") != null"
owed
live=$(max finished "reply:$chat" | tail -1 || true)
echo "  dismiss while it is live: $live"
check "[[ '$live' == refused* ]]" "a live chat is not dismissed: his words are its check"

echo
echo "== He answers; the request is rejected and the chat fails"
max say "$chat" "error 400 the request is malformed" | tail -1
until_owed "[.lines[] | select(.owed == \"reply:$chat\") | .stopped] | .[0] != null"
owed
check "[[ \$(line) == '[{\"owed\":\"reply:$chat\",\"stopped\":true}]' ]]" "the failed chat stays what he owes, marked stopped"

echo
echo "== He takes it and dismisses it"
max took "reply:$chat" | tail -1
max finished "reply:$chat" | tail -1
until_owed "[.lines[].owed] | index(\"reply:$chat\") == null"
owed
check "[[ \$(line) == '[]' ]]" "it leaves only when he dismisses it"
echo "PASS"
