#!/usr/bin/env bash
# Max takes back words no request has read yet, on the scripted test
# brain `take-back`:
# - Mid-stream: Max writes while a reply streams, then takes the words
#   back. The reply finishes and the chat waits for him: its transcript
#   has no trace of them, and taking them back again is refused.
# - After a stop: Max stops a reply, writes (which moves the chat on),
#   and takes the words back before its request goes: it is stopped again.
# - Read already: taking back words a request has read is refused.
# In the page, his queued words show a "Take back" button, which puts
# them back in his draft.
# Free (scripted model), about 1 min; it leaves the brain up:
# `node dev/drive.mjs down --brain take-back`.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain take-back "${@:2}"; }
at=.drive.ignore/take-back
drive down --wipe >/dev/null
drive up >/dev/null
cargo build --locked -q --release -p harness-brain --example act
port=$(cat "$at/port")
act() { target/release/examples/act "$port" "$@"; }
task() { curl -s "http://127.0.0.1:$port/view" | jq --arg id "$1" '.rows[] | objects | .Task? // empty | select(.id == $id)'; }
kind() { task "$1" | jq -r .waiting.kind; }
# What its card shows unread, on its detail row.
detail() { curl -s "http://127.0.0.1:$port/view" | jq --arg id "$1" '.rows["detail:" + $id].Detail // {}'; }
unread() { detail "$1" | jq -r '[.pending[]? | select(.id) | .id][0] // empty'; }
mkdir -p "$at/work"

echo "== Mid-stream: Max writes, then takes it back"
m=$(drive chat chat "$PWD/$at/work" "slow 300 long 60")
sleep 3
act say "$m" "say I should never be read." >/dev/null
sleep 1
d=$(unread "$m")
echo "his unread words: $d"
act unsend "$m" "$d"
echo "unread after taking back: [$(unread "$m")]"
drive settle "$m" >/dev/null
echo "after the reply ends it is: $(kind "$m"); its transcript:"
drive log "$m" --full | grep -v "^    Line"
echo "taking them back again:"
act unsend "$m" "$d" || true

echo
echo "== After a stop: words move it on, taking them back stops it again"
s=$(drive chat chat "$PWD/$at/work" "slow 500 long 200")
sleep 3
act halt "$s"
sleep 2
echo "stopped: $(kind "$s")"
act pause "$s"
act say "$s" "say Unheard." >/dev/null
sleep 1
echo "with his words (paused, so it waits to send): $(kind "$s")"
act unsend "$s" "$(unread "$s")"
act resume "$s"
sleep 2
echo "taken back and resumed: $(kind "$s")"

echo
echo "== Read already"
r=$(drive chat chat "$PWD/$at/work" "slow 500 long 200")
sleep 3
act say "$r" "say Heard." >/dev/null
sleep 1
d=$(unread "$r")
act interrupt "$r"
sleep 2
echo "taking back words its request has read:"
act unsend "$r" "$d" || true

echo
echo "Open http://localhost:$port/ (#$m, #$s, #$r); end it with: node dev/drive.mjs down --brain take-back"
