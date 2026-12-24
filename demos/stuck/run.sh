#!/usr/bin/env bash
# A chat never ends by a failure. The provider rejects a scripted chat's
# request, with an agent under it running: the chat waits for Max, saying
# why, and the agent runs on, through a brain restart. He writes, and is
# answered. Rejected twice, it starts afresh by itself; rejected afresh too,
# it waits again, and still answers him. An agent whose request is rejected
# ends, and says why. Free (scripted model), about 1 min; it leaves the brain up.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain stuck --allow "400|rejected" "${@:2}"; }
row() { drive task "$chat" | jq -r '"\(.waiting.kind) · \(.outcome) · \(.stuck.text) [\(.stuck.said)]"'; }
drive down --wipe >/dev/null
drive up
dir=$PWD/.drive.ignore/stuck/dir
mkdir -p "$dir"

echo "== rejected with an agent running, it waits for Max"
kid=$(jq -nc '{background: "kid", fork: [{name: "kid", mandate: "tool bash {\"command\": \"sleep 45\", \"summary\": \"work\"}\nsay The kid finished."}], summary: "start a kid"}')
chat=$(drive chat chat "$dir" "tool spawn $kid
error 400 messages.2: a made-up fault")
drive settle "$chat" >/dev/null
row

echo "== the brain restarts; he writes, and is answered"
kill -9 "$(cat .drive.ignore/stuck/pid)"
drive up
row
drive say "$chat" "say Here is your answer."
drive settle "$chat" >/dev/null
drive log "$chat" --full | tail -6

echo "== the kid went on, and reaches it"
until drive log "$chat" --full | grep "^harness: .*Your background call .kid"; do sleep 1; done
drive settle "$chat" >/dev/null

echo "== rejected again after he writes, it starts afresh; rejected then too, it waits, and answers him"
drive say "$chat" "error 400 messages.2: a made-up fault"
drive settle "$chat" >/dev/null
row
drive say "$chat" "error 400 messages.2: the same fault"
until [ "$(drive task "$chat" | jq -r '.waiting.kind')" = max ]; do sleep 1; done
row
drive say "$chat" "say Still here."
drive settle "$chat" >/dev/null
drive log "$chat" --full | tail -14

echo "== an agent whose request is rejected ends, and says why"
fork=$(jq -nc '{fork: [{name: "rejected", mandate: "error 400 messages.0: a made-up fault"}], summary: "start one"}')
drive say "$chat" "tool spawn $fork
say It came back."
drive settle "$chat" >/dev/null
drive log "$chat" --full | tail -8
