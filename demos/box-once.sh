#!/usr/bin/env bash
# His box writes to the record once (crates/core/src/cut.rs), on the
# scratch brain `box-once`. Free: every role on the scripted model, whose
# script is the words he says, so each stretch carries the splitter's cut
# on its last lines. Synthetic words only.
# - A chat is running. He says a stretch into his box with no splitter
#   running: it starts one, the stretch its mandate. The splitter cuts it
#   into three pieces, to the chat, his list and nothing: every byte of
#   the stretch is in exactly one piece.
# - The brain is killed -9 and relaunched. His own cut over a piece is
#   refused: it overlaps.
# - His second stretch, a draft beside the splitter: the splitter tries the
#   first stretch again and is told it is cut, then cuts only the start of
#   this one. The rest shows uncut on his box, and he puts it on his list.
# - Two tabs send the chat's piece: the brain includes one and refuses the
#   other, and the chat hears the piece once, as his words.
# - A sent piece cannot be put elsewhere. His kept pieces are lines he
#   owes; one leaves when he says it is done.
brain=box-once
set -euo pipefail
cd "$(dirname "$0")/.."
drive() { node dev/drive.mjs "$1" --brain "$brain" "${@:2}"; }
at=.drive.ignore/$brain
trap 'drive down >/dev/null 2>&1 || true' EXIT
drive down --wipe >/dev/null 2>&1 || true
nice -n 19 cargo build -q --release -p harness-brain --example act
drive up scripted >/dev/null
port() { cat "$at/port"; }
act() { target/release/examples/act "$(port)" "$@" 2>/dev/null | tail -1; }
box() { curl -sk "https://127.0.0.1:$(port)/view" | jq '.rows.box.Box'; }
owed() { curl -sk "https://127.0.0.1:$(port)/view" | jq -r '.rows.attention.Attention.lines[] | "  \(.owed)  \"\(.title)\""'; }
until_box() {
  for _ in $(seq 150); do
    if box | jq -e "$1" >/dev/null 2>&1; then return; fi
    sleep 0.2
  done
  echo "timed out waiting for: $1" >&2
  box >&2
  exit 1
}
# Each stretch's rows: his words, where each piece goes, and what is uncut.
rows() {
  box | jq -r '.stretches[] | (.pieces[] | "  \"\(.text)\" -> \(.to | if type == "object" then "chat \(.name)" else . end)\(if .sent then " (sent)" else "" end)"), (.uncut[] | "  \"\(.text)\" -> not placed")'
}
expect() { if [ "$1" != "$2" ]; then echo "FAILED: $3: expected $2, got $1" >&2; exit 1; fi; echo "  ok: $3"; }

echo "== A chat runs; his first stretch starts the splitter"
chat=$(act chat placer - "say On it." | cut -d' ' -f2)
first="The dashboard colours are too dark. Oh, and answer the design question on the intake agent.
tool cut {\"pieces\": [{\"ends\": \"too dark.\", \"to\": \"$chat\", \"about\": \"Dashboard colours\"}, {\"ends\": \"intake agent.\", \"to\": \"list\", \"about\": \"Answer the intake design question\"}, {\"to\": \"nothing\", \"about\": \"The script\"}]}
say Cut."
splitter=$(act standing splitter "$first" | cut -d' ' -f2)
until_box '.stretches[0].pieces | length == 3'
rows
tiled=$(box | jq --arg t "$first" '.stretches[0] | [.pieces[] | [.start, .end]] | sort | . as $r | ($r[0][0] == 0) and ($r[-1][1] == ($t | utf8bytelength)) and all(range(1; $r | length); $r[. - 1][1] == $r[.][0])')
expect "$tiled" true "the three pieces tile the stretch, from its first byte to its last"

echo "== The brain is killed -9 and relaunched"
kill -9 "$(cat "$at/pid")"
drive up scripted >/dev/null
s=$(box | jq -c '.stretches[0]')
piece=$(jq -r '.pieces[0].id' <<<"$s")
over=$(jq -c '{Cut: {span: {saying: {at: .at, words: .words}, version: .words, range: {start: 0, end: 5}}, words: "$1", to: "Kept", about: ""}}' <<<"$s")
expect "$(act fact "$over" "The d")" "refused: it overlaps a piece already cut from those words" "his cut over the first piece is refused"

echo "== His second stretch: the splitter cuts only its start"
label="max-$(jq -r '.words[:8]' <<<"$s")"
second="Book the dentist for Thursday. And the release notes need a line about the box.
tool cut {\"words\": \"$label\", \"pieces\": [{\"to\": \"nothing\", \"about\": \"again\"}]}
tool cut {\"pieces\": [{\"ends\": \"Thursday.\", \"to\": \"list\", \"about\": \"Book the dentist\"}]}
say Cut."
act stretch "$splitter" "$second" >/dev/null
until_box '.stretches[1].pieces | length == 1'
drive log "$splitter" | grep -F "is cut already" >/dev/null && echo "  ok: the splitter, cutting the first stretch again, is told it is cut"
rows
s=$(box | jq -c '.stretches[1]')
words=$(jq -r '.uncut[0].text' <<<"$s")
echo "== He puts the uncut rest on his list"
place=$(jq -c '{Cut: {span: {saying: {at: .at, words: .words}, version: .words, range: {start: .uncut[0].start, end: .uncut[0].end}}, words: "$1", to: "Kept", about: ""}}' <<<"$s")
expect "$(act fact "$place" "$words")" included "his cut of the rest is included"
until_box '.stretches[1].uncut | length == 0'
rows

echo "== Two tabs send the chat's piece"
sent='{"Sent": {"cut": "'"$piece"'"}}'
expect "$(act fact "$sent")" included "the first tab's send is included"
expect "$(act fact "$sent")" "refused: creates something that already exists" "the second tab's send is refused"
drive settle "$chat" >/dev/null
heard=$(drive log "$chat" --full | grep -cxF "max: The dashboard colours are too dark." || true)
expect "$heard" 1 "the chat heard the piece once"
expect "$(act fact '{"Placed": {"cut": "'"$piece"'", "to": "Kept"}}')" "refused: addresses something already finished" "a sent piece cannot be put elsewhere"

echo "== What he owes"
owed
kept=$(curl -sk "https://127.0.0.1:$(port)/view" | jq -r '[.rows.attention.Attention.lines[] | select(.owed | startswith("piece:"))] | length')
expect "$kept" 3 "his three kept pieces are lines he owes"
first_kept=$(curl -sk "https://127.0.0.1:$(port)/view" | jq -r '[.rows.attention.Attention.lines[] | select(.owed | startswith("piece:"))][0].owed')
expect "$(act finished "$first_kept")" included "he says one is done"
kept=$(curl -sk "https://127.0.0.1:$(port)/view" | jq -r '[.rows.attention.Attention.lines[] | select(.owed | startswith("piece:"))] | length')
expect "$kept" 2 "it leaves his list"
echo "== Done"
