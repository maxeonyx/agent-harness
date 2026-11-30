#!/usr/bin/env bash
# Max's cap holds every task. A brain is started with `--cap 58/50`: the
# harness may take the plan's 5-hour window to 58% and its week to 50%.
# One chat's reply reports the windows at 30% and 20% (the scripted model's
# `used 30/20`), under both caps, and a second chat is answered. Then a
# reply reports 58% and 20%: the 5-hour window is at its cap, so a third
# chat, and the first chat's next words, wait, each showing "At your cap
# until" the window's reset a minute on, and are answered once it resets.
# Scripted: no model call.
set -euo pipefail
cd "$(dirname "$0")/../.."
brain=cap
drive() { node dev/drive.mjs "$1" --brain $brain "${@:2}"; }
node dev/drive.mjs down --brain $brain --wipe
node dev/drive.mjs up --brain $brain --cap 58/50
at=.drive.ignore/$brain
port=$(cat "$at/port")
dir=$PWD/$at/dir
mkdir -p "$dir"
harness() { curl -sk "https://localhost:$port/view" | jq -c '.rows.harness.Harness | {cap, capped, usage: .usage.windows}'; }
waiting() { curl -sk "https://localhost:$port/view" | jq -c --arg id "$1" '.. | objects | select(.id? == $id and has("waiting")) | .waiting | {kind, until}' | head -1; }

echo "== under both caps: a reply reporting 30% and 20%, then another chat is answered"
first=$(drive chat chat "$dir" $'used 30/20 say The plan is at 30% and 20%.')
drive settle "$first"
harness
second=$(drive chat chat "$dir" 'say Answered, under the cap.')
drive settle "$second"
drive log "$second" | grep -v "^state" | tail -1

echo
echo "== at the 5-hour cap: a reply reporting 58% and 20%"
drive say "$first" $'used 58/20 say The plan is at 58% and 20%.'
drive settle "$first"
harness
third=$(drive chat chat "$dir" 'say Answered, once the window reset.')
drive say "$first" 'say Answered too, once the window reset.'
sleep 2
echo "the third chat waits: $(waiting "$third")"
echo "the first chat waits: $(waiting "$first")"
echo "the page shows: $(drive page open "$third" text "At your cap until" shot "$at/capped.png" eval 'document.querySelector("#usage").textContent' | grep -m1 'At your cap')"

echo
echo "== the window resets a minute after the reading, and both are answered"
drive settle "$third" --timeout 90
drive settle "$first" --timeout 90
drive log "$third" | grep -v "^state" | tail -1
drive log "$first" | grep -v "^state" | tail -1
harness
echo
echo "the page as they waited: $at/capped.png"
echo "end it with: node dev/drive.mjs down --brain $brain"
