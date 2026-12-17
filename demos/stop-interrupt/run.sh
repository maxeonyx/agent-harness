#!/usr/bin/env bash
# Stop holds a chat for Max, and interrupt gets his waiting words heard
# now, on the scripted test brain `stop-interrupt`. Three chats:
# - Stop: a reply streams slowly; Max writes while it streams, then stops
#   it. The chat waits, stopped, and his earlier words stay unread: 5 s
#   later it is still stopped. His new words move it on, and its next
#   request says "Max stopped you" and quotes what the cut reply had
#   shown, before both his messages.
# - Interrupt mid-stream: Max writes while a reply streams, then
#   interrupts. The reply is cut and the next request goes at once with
#   his words, saying "Max interrupted you to be heard now".
# - Interrupt mid-call: Max writes while `sleep 60` runs and interrupts
#   at once (before the words' 3 s grace): the call moves to the
#   background, its tool use answered "Max interrupted you to be heard
#   now", and the agent answers him while it runs. An interrupt with
#   nothing of his unread is refused.
# Free (scripted model), about 1 min; it leaves the brain up:
# `node dev/drive.mjs down --brain stop-interrupt`.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain stop-interrupt "${@:2}"; }
at=.drive.ignore/stop-interrupt
drive down --wipe >/dev/null
drive up >/dev/null
cargo build --locked -q --release -p harness-brain --example act
port=$(cat "$at/port")
act() { target/release/examples/act "$port" "$@"; }
kind() { curl -s "http://127.0.0.1:$port/view" | jq -r --arg id "$1" '.rows[] | objects | .Task? // empty | select(.id == $id) | .waiting.kind'; }
mkdir -p "$at/work"

echo "== Stop: a reply streams; Max writes, then stops it"
s=$(drive chat chat "$PWD/$at/work" "slow 500 long 200")
sleep 3
act say "$s" "say This is my answer to the words before the stop." >/dev/null
sleep 1
act halt "$s"
sleep 5
echo "5 s after the stop it is: $(kind "$s")"
drive say "$s" "say Carrying on after Max moved me." >/dev/null
drive settle "$s" >/dev/null
echo "after his new words it is: $(kind "$s"); its transcript:"
drive log "$s" --full | grep -v "^    Line"

echo
echo "== Interrupt mid-stream"
i=$(drive chat chat "$PWD/$at/work" "slow 500 long 200")
sleep 3
act say "$i" "say Heard at once." >/dev/null
act interrupt "$i"
drive settle "$i" >/dev/null
drive log "$i" --full | grep -v "^    Line"

echo
echo "== Interrupt mid-call"
c=$(drive chat chat "$PWD/$at/work" 'tool bash {"command": "sleep 60; echo slept", "summary": "Sleep a minute"}')
sleep 2
act say "$c" "say Answering Max while the sleep runs on." >/dev/null
act interrupt "$c"
drive settle "$c" >/dev/null
drive log "$c" --full | grep -v "^    Line"
echo "an interrupt with nothing unread:"
act interrupt "$c" || true

echo
echo "Open http://localhost:$port/ (Stop #$s, Interrupt #$i, Mid-call #$c); end it with: node dev/drive.mjs down --brain stop-interrupt"
