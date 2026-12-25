#!/usr/bin/env bash
# Anthropic's safety filter stops replies, and nothing is lost. A scripted
# chat with an agent and a timer running in the background has a reply
# stopped, with calls in it: the calls don't run, and it carries on without
# that reply and what it had just read. Stopped twice in a row, it waits for
# Max with both still running, through a brain restart, and he writes and is
# answered. Then agents under it are stopped: once, and it finishes; twice,
# and it ends saying why. Free (scripted model), about 1 min; it leaves the
# brain up.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain filter-stop "${@:2}"; }
drive down --wipe >/dev/null
drive up
dir=$PWD/.drive.ignore/filter-stop/dir
mkdir -p "$dir"
echo "something the filter minds" > "$dir/paper"
read='tool bash {"command": "cat paper", "summary": "read the paper"}'

echo "== a chat with an agent and a timer running is stopped once, as it asks for two calls"
timer=$(jq -nc '{background: "timer", program: "await wait({ after: \"40s\" }); return \"The timer rang.\"", summary: "a timer"}')
kid=$(jq -nc '{name: "kid", as: "fork", background: true, mandate: "tool bash {\"command\": \"sleep 30\", \"summary\": \"work\"}\nsay The kid finished.", summary: "start a kid"}')
chat=$(drive chat chat "$dir" "tool spawn $kid tool run $timer
$read
refuse cyber text \"Half a reply.\" tool bash {\"command\": \"touch ran\", \"summary\": \"it must not run\"} tool bash {\"command\": \"touch ran\", \"summary\": \"nor this\"}
after a stop
say Carried on after the stop.")
drive settle "$chat" >/dev/null
drive log "$chat" --full | tail -25
[ ! -e "$dir/ran" ]
echo "== neither call ran"

echo "== stopped twice in a row, it waits for Max"
drive say "$chat" "$read
refuse bio say Half a second reply.
after a stop
refuse - say Half a third reply.
after a stop
say Never said."
drive settle "$chat" >/dev/null
drive log "$chat" | tail -12

echo "== the brain restarts, he writes, and is answered"
kill -9 "$(cat .drive.ignore/filter-stop/pid)"
drive up
drive say "$chat" "say Here is your answer."
drive settle "$chat" >/dev/null
drive log "$chat" --full | tail -14

echo "== the kid and the timer went on, and reach it"
landed() { drive log "$chat" --full | grep "^harness: .*Your \(agent\|background call\) \`$1\`"; }
until landed timer >/dev/null && landed kid >/dev/null; do sleep 1; done
drive settle "$chat" >/dev/null
landed kid
landed timer

echo "== an agent stopped once finishes; one stopped twice ends, saying why"
once=$(jq -nc --arg read "$read" '{name: "once", as: "fork", mandate: ($read + "\nrefuse cyber say Half.\nafter a stop\nsay Finished without it."), summary: "start one"}')
twice=$(jq -nc --arg read "$read" '{name: "twice", as: "fork", mandate: ($read + "\nrefuse cyber say Half.\nafter a stop\n" + $read + "\nrefuse cyber say Half.\nafter a stop\nsay Never said."), summary: "start another"}')
drive say "$chat" "tool spawn $once tool spawn $twice
say Both came back."
drive settle "$chat" >/dev/null
drive log "$chat" --full | tail -20
echo "== the journal"
grep "safety filter" .drive.ignore/filter-stop/brain.log
