#!/usr/bin/env bash
# Done and abandon are Max's words, which his agent acts on with its
# `done` and `abandon` tools, on the scripted test brain `done-abandon`:
# - Done: Max says the work is done; the agent calls `done` naming his
#   words, and its reply is the chat's result: the chat is done.
# - Not his words here: words Max said to another chat are refused.
# - Busy: a chat runs `sleep 60` in the background; its `done` is refused
#   and names the background work that still runs.
# - Abandon: the same chat calls `abandon` on his words; its background
#   work is stopped and it ends abandoned after its tidy-up turn.
# Free (scripted model), about 1 min; it leaves the brain up:
# `node dev/drive.mjs down --brain done-abandon`.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain done-abandon "${@:2}"; }
at=.drive.ignore/done-abandon
drive down --wipe >/dev/null
drive up >/dev/null
port=$(cat "$at/port")
act() { "$(drive bin act)" "$port" "$@"; }
task() { curl -s "http://127.0.0.1:$port/view" | jq --arg id "$1" '.rows[] | objects | .Task? // empty | select(.id == $id)'; }
state() { task "$1" | jq -c '.outcome // .waiting'; }
# The label of Max's latest words to the chat, as its requests show it.
label() { drive log "$1" --full | grep -o 'max-[0-9a-f]\{8\}' | tail -1; }
# What the chat's latest call of `tool` said.
said() { drive log "$1" --full | grep -A3 "$2" | tail -4; }
mkdir -p "$at/work"

echo "== Done on his word"
d=$(drive chat chat "$PWD/$at/work" "say Ready.")
drive settle "$d" >/dev/null
act say "$d" "This work is done." >/dev/null
drive settle "$d" >/dev/null
done_words=$(label "$d")
echo "his words: $done_words"
act say "$d" "tool done {\"said\": \"$done_words\"}
say Built the thing; nothing is left undone." >/dev/null
sleep 3
echo "the chat: $(state "$d")"
said "$d" "Marked done"

echo
echo "== Words he said to another chat"
o=$(drive chat chat "$PWD/$at/work" "tool done {\"said\": \"$done_words\"}
say Tried.")
drive settle "$o" >/dev/null
said "$o" "done"
echo "the chat: $(state "$o")"

echo
echo "== Busy, then abandon"
b=$(drive chat chat "$PWD/$at/work" 'tool bash {"command": "sleep 60", "background": "nap"}
say Napping in the background.')
drive settle "$b" >/dev/null
act say "$b" "We are finished here." >/dev/null
drive settle "$b" >/dev/null
finished=$(label "$b")
act say "$b" "tool done {\"said\": \"$finished\"}
say Waiting for the nap." >/dev/null
drive settle "$b" >/dev/null
said "$b" "Not done"
echo "the chat: $(state "$b")"
act say "$b" "Abandon it, then." >/dev/null
drive settle "$b" >/dev/null
abandon_words=$(label "$b")
act say "$b" "tool abandon {\"said\": \"$abandon_words\"}
say Stopping." >/dev/null
drive settle "$b" >/dev/null
echo "the chat: $(state "$b")"
[[ $(state "$b") == *'"kind":"abandoned","by":"Max"'* ]] || { echo "FAIL: his word to abandon did not end the chat"; exit 1; }

echo
echo "Open http://localhost:$port/ (#$d, #$o, #$b); end it with: node dev/drive.mjs down --brain done-abandon"
