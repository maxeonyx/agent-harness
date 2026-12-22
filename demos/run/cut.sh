#!/usr/bin/env bash
# A `run` whose result is too long for its context. A chat on the scripted
# model runs a program that returns 3000 rows as JSON: its result is the two
# ends of that, and names the call that holds the rest. Then it reads some
# lines from the middle by that label, and a second program picks one row out
# of it. Fails if either misses. It leaves the test brain `run-cut` running:
# open the chat at the link it prints, and the first `run`'s line opens to
# all 3000 rows.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain run-cut "${@:2}"; }
dir=.drive.ignore/run-cut/dir
drive down --wipe
drive up
mkdir -p "$dir"
program='return Array.from({ length: 3000 }, (_, i) => ({ row: i, text: "the text of row " + i }));'
chat=$(drive chat chat "$PWD/$dir" "tool run $(jq -nc --arg p "$program" '{program: $p}')")
drive settle "$chat" >/dev/null
label=$(drive log "$chat" --full | grep -oP 'It is all in `\Kcall:[0-9a-f]+' | head -1)
drive say "$chat" "tool read {\"path\": \"$label\", \"offset\": 1500, \"limit\": 3}" >/dev/null
drive settle "$chat" >/dev/null
program="const rows = JSON.parse(await read({ path: '$label' })); return rows.filter((r) => r.row === 1234);"
drive say "$chat" "tool run $(jq -nc --arg p "$program" '{program: $p}')" >/dev/null
drive settle "$chat" >/dev/null
log=$(drive log "$chat" --full)
grep -F "[cut to fit" <<<"$log"
grep -F '"row":1498,' <<<"$log"
grep -F '[{"row":1234,' <<<"$log"
