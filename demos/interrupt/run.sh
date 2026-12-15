#!/usr/bin/env bash
# Stop interrupts at once. On the scripted model, a chat streams a slow
# reply that asks for a tool, and Max presses Stop mid-stream: the reply is
# cut, its tool never runs, and the chat waits on him. He writes again,
# asking for `sleep 60`, and presses Stop mid-call: the call ends
# Interrupted, the command after the sleep never runs, and the chat waits
# on him. He edits that message to `say edited`, and the chat carries on
# from the edit. Then he stops another `sleep 60` and writes again: the
# agent reads the call's partial output, marked interrupted, and that Max
# wrote after he stopped it. It prints what each step left and the chat's
# log, leaves screenshots in .drive.ignore/interrupt/, and leaves the
# brain `interrupt` running.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain interrupt "${@:2}"; }
at=$PWD/.drive.ignore/interrupt
drive down --wipe
drive up
mkdir -p "$at/dir"
port=$(cat "$at/port")
kind() { curl -sk "https://localhost:$port/view" | jq -r --arg id "$1" '.rows[] | objects | .Task? // empty | select(.id == $id) | .waiting.kind'; }
# Stop is a ball of the chat's blob: what its tap does, by the page's own modules.
stop='(async () => { const src = document.querySelector("script[type=module]").src;
  const [a, m, tab] = await Promise.all(["actions.js", "map.js", "tab.js"].map((f) => import(new URL(f, src))));
  return `stop: ${await tab.act(a.controlsOf(m.byId[location.hash.slice(1)]).find((c) => c.label === "Stop").facts) || "sent"}`; })()'

echo "== mid-stream: Stop while the reply that asks for a tool streams"
out=$(drive page chat chat "slow 1500 tool bash {\"command\":\"touch $at/dir/streamed-call-ran\",\"summary\":\"Touch a file\"}" \
  sleep 2500 shot "$at/1-streaming.png" eval "$stop" sleep 1500 shot "$at/2-stopped-mid-stream.png")
echo "$out"
id=$(echo "$out" | sed -n 's/^chat //p')
sleep 3
echo "chat waits on: $(kind "$id"); the tool ran: $([ -e "$at/dir/streamed-call-ran" ] && echo yes || echo no)"

echo "== mid-call: Stop while \`sleep 60\` runs"
drive say "$id" "tool bash {\"command\":\"sleep 60; touch $at/dir/slept\",\"summary\":\"Sleep a minute\"}
say slept"
drive page open "$id" sleep 3000 shot "$at/3-sleeping.png" eval "$stop" sleep 2500 shot "$at/4-stopped-mid-call.png"
sleep 2
echo "chat waits on: $(kind "$id"); the command after the sleep ran: $([ -e "$at/dir/slept" ] && echo yes || echo no)"

echo "== edit: Max's last message becomes \`say edited\`"
drive page open "$id" click '[title^="Edit this message"] @last' sleep 1500 \
  eval 'const b = document.querySelector(".compose textarea"); b.select(); b.value.length' \
  cdp Input.insertText '{"text":"say edited"}' sleep 300 shot "$at/5-editing.png" \
  click '.compose .go.send' sleep 800 click '.compose .go.send' reply sleep 500 shot "$at/6-edited.png"
drive settle "$id"
echo "chat waits on: $(kind "$id")"
echo "== write after a Stop: the agent reads its cut call and that Max stopped it"
drive say "$id" "tool bash {\"command\":\"echo started; sleep 60\",\"summary\":\"Sleep again\"}
say slept"
drive page open "$id" sleep 3000 eval "$stop" sleep 2500
drive say "$id" "say carrying on"
drive settle "$id"
echo "== the chat's log"
drive log "$id"
echo "screenshots in $at; end it with: node dev/drive.mjs down --brain interrupt"
