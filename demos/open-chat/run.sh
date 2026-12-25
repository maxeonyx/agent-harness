#!/usr/bin/env bash
# An orchestrator opens a chat for Max with `spawn`'s `for_max`: a fresh engineer
# that is his, in his queue and waiting on him, owned by the orchestrator
# as background work. Max talks to it, marks it done, and its last
# message reaches the orchestrator as a message. Scripted: no model call.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain open-chat "${@:2}"; }
drive down --wipe
drive up
dir=$PWD/.drive.ignore/open-chat/dir
mkdir -p "$dir"
opener=$(drive chat orchestrator "$dir" "$(cat demos/open-chat/mandate.md)")
drive settle "$opener" >/dev/null
drive log "$opener"
chat=$(drive task helper | jq -r .id)
drive settle "$chat" >/dev/null
echo
echo "== helper ($chat), as the view has it, and Max's queue"
drive task helper | jq -c '{name, mode, owner, waiting: .waiting.kind}'
drive get /view | jq -c '.rows as $r | [$r.queue.Queue[].task | $r["task:"+.].Task.name]'
echo
echo "== Max talks to helper"
drive say "$chat" $'say A wordcount tool: noted.\nsay My result: Max wants a wordcount tool.'
drive settle "$chat" >/dev/null
echo "== Max marks helper done"
drive act done "$chat"
drive settle "$chat" >/dev/null
drive log "$chat"
until drive log "$opener" | grep -q "I heard"; do sleep 0.2; done
echo
echo "== the orchestrator hears"
drive log "$opener"
echo
echo "== the orchestrator opens another chat, then stops it"
drive say "$opener" $'tool spawn {"name":"spare","as":"designer","mandate":"say Hi.","for_max":true}\ntool stop {"call":"spare"}\nsay Stopped spare.'
drive settle "$opener" >/dev/null
until drive log "$opener" | grep -q "spare.*was stopped"; do sleep 0.2; done
drive log "$opener" | sed -n '/Stopped spare/,$p'
drive task spare | jq -c '{name, mode, outcome: .outcome.kind}'
