#!/usr/bin/env bash
# His box writes to the record once (crates/core/src/cut.rs), on the
# scratch brain `box-once`. Free: every role on the scripted model, whose
# script is the words he says, so each stretch carries the splitter's cut
# on its last lines. Synthetic words only.
# A stretch's script cuts the stretch before it, by its label: a cut must
# name the words it cuts, and a stretch cannot hold its own label.
# - A chat is running. He says a stretch into his box with no splitter
#   running: it starts one, the stretch its mandate.
# - His second stretch, a draft beside the splitter: the splitter, naming
#   no words, is told to name them; it puts a piece in itself and is told
#   that is not one of his open chats; then it cuts the first stretch into
#   three pieces, to the chat, his list and nothing: every byte of the
#   stretch is in exactly one piece.
# - The brain is killed -9 and relaunched. His own cut over a piece is
#   refused: it overlaps. A cut inside a character, or past the end of
#   his words, is refused, and the brain stays up.
# - His third stretch: the splitter tries the first again and is told it is
#   cut, then cuts only the start of the second. The rest shows uncut on his
#   box, and he puts it on his list.
# - Two tabs send the chat's piece: the brain includes one and refuses the
#   other; the chat hears the piece once, as words of his it heard, not a
#   new thing he said. A send carrying other words than the row's is
#   refused.
# - A sent piece cannot be put elsewhere; no piece can be put in the
#   splitter, or in a chat that has closed. His kept pieces are lines he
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
logged() { if grep -qF "$1" <<<"$2"; then echo "  ok: $3"; else echo "FAILED: $3: the log has no \"$1\"" >&2; exit 1; fi; }
expect() { if [ "$1" != "$2" ]; then echo "FAILED: $3: expected $2, got $1" >&2; exit 1; fi; echo "  ok: $3"; }

echo "== A chat runs; his first stretch starts the splitter"
chat=$(act chat placer - "say On it." | cut -d' ' -f2)
first="The dashboard colours are too dark. Oh, and answer the design question on the intake agent.
say Waiting."
splitter=$(act standing splitter "$first" | cut -d' ' -f2)
until_box '.stretches | length == 1'
label_of() { echo "max-$(box | jq -r ".stretches[$1].words[:8]")"; }
first_label=$(label_of 0)

echo "== His second stretch: the splitter cuts the first"
second="Book the dentist for Thursday. And the release notes need a line about the box.
tool cut {\"pieces\": [{\"to\": \"list\", \"about\": \"unnamed\"}]}
tool cut {\"words\": \"$first_label\", \"pieces\": [{\"to\": \"$splitter\", \"about\": \"to itself\"}]}
tool cut {\"words\": \"$first_label\", \"pieces\": [{\"ends\": \"too dark.\", \"to\": \"$chat\", \"about\": \"Dashboard colours\"}, {\"ends\": \"intake agent.\", \"to\": \"list\", \"about\": \"Answer the intake design question\"}, {\"to\": \"nothing\", \"about\": \"The script\"}]}
say Cut."
act stretch "$splitter" "$second" >/dev/null
until_box '.stretches[0].pieces | length == 3'
log=$(drive log "$splitter" --full)
logged "Name the message to cut" "$log" "a cut naming no words is refused, and nothing is cut"
logged "is not one of his open chats" "$log" "a piece put in the splitter itself is refused"
rows
tiled=$(box | jq --arg t "$first" '.stretches[0] | [.pieces[] | [.start, .end]] | sort | . as $r | ($r[0][0] == 0) and ($r[-1][1] == ($t | utf8bytelength)) and all(range(1; $r | length); $r[. - 1][1] == $r[.][0])')
expect "$tiled" true "the three pieces tile the first stretch, from its first byte to its last"
expect "$(box | jq '.stretches[1].pieces | length')" 0 "the second stretch is not cut for the first"

echo "== The brain is killed -9 and relaunched"
kill -9 "$(cat "$at/pid")"
drive up scripted >/dev/null
s=$(box | jq -c '.stretches[0]')
piece=$(jq -r '.pieces[0].id' <<<"$s")
cut_of() { jq -c --argjson r "$1" --arg to "$2" '{Cut: {span: {saying: {at: .at, words: .words}, version: .words, range: $r}, to: $to, about: ""}}' <<<"$s"; }
expect "$(act fact "$(cut_of '{"start": 0, "end": 5}' Kept)" "$first")" "refused: it overlaps a piece already cut from those words" "his cut over the first piece is refused"
s=$(box | jq -c '.stretches[1]')
expect "$(act fact "$(cut_of '{"start": 3, "end": 9999}' Kept)" "$second")" "refused: its range is not words inside what it cuts" "a cut past the end of his words is refused"
accent="Café first."
act stretch "$splitter" "$accent
say Noted." >/dev/null
until_box '.stretches | length == 3'
s=$(box | jq -c '.stretches[2]')
expect "$(act fact "$(cut_of '{"start": 0, "end": 4}' Kept)" "$(jq -r .text <<<"$s")")" "refused: its range is not words inside what it cuts" "a cut ending inside the é of Café is refused"
expect "$(act fact "$(cut_of '{"start": 0, "end": 5}' Kept)")" "refused: value $(jq -r .words <<<"$s") is neither stored nor sent" "a cut whose record does not carry the words it cuts is refused"
curl -sk "https://127.0.0.1:$(port)/view" >/dev/null && echo "  ok: the brain is up"

echo "== His fourth stretch: the splitter cuts only the start of the second"
second_label=$(label_of 1)
fourth="That is all for now.
tool cut {\"words\": \"$first_label\", \"pieces\": [{\"to\": \"nothing\", \"about\": \"again\"}]}
tool cut {\"words\": \"$second_label\", \"pieces\": [{\"ends\": \"Thursday.\", \"to\": \"list\", \"about\": \"Book the dentist\"}]}
say Cut."
act stretch "$splitter" "$fourth" >/dev/null
until_box '.stretches[1].pieces | length == 1'
logged "is cut already" "$(drive log "$splitter" --full)" "the splitter, cutting the first stretch again, is told it is cut"
s=$(box | jq -c '.stretches[1]')
expect "$(jq -r '.uncut | length' <<<"$s")" 1 "the rest of the second stretch shows uncut"
echo "== He puts the uncut rest on his list"
range=$(jq -c '.uncut[0] | {start, end}' <<<"$s")
expect "$(act fact "$(cut_of "$range" Kept)" "$second")" included "his cut of the rest is included"
until_box '.stretches[1].uncut | length == 0'
rows

echo "== Two tabs send the chat's piece"
sayings() { curl -sk "https://127.0.0.1:$(port)/view" | jq '.rows.harness.Harness.outside.sayings'; }
before=$(sayings)
shown=$(box | jq -r --arg p "$piece" '.stretches[].pieces[] | select(.id == $p) | .text')
sent='{"Sent": {"cut": "'"$piece"'"}}'
other=$(act fact "$sent" "The dashboard colours are too light." || true)
case $other in "refused: value "*" is neither stored nor sent") echo "  ok: a send carrying other words than the row's is refused";; *) echo "FAILED: a send carrying other words: $other" >&2; exit 1;; esac
expect "$(act fact "$sent" "$shown")" included "the first tab's send, carrying the row's words, is included"
expect "$(act fact "$sent" "$shown")" "refused: creates something that already exists" "the second tab's send is refused"
drive settle "$chat" >/dev/null
heard=$(drive log "$chat" --full | grep -cxF "max: The dashboard colours are too dark." || true)
expect "$heard" 1 "the chat heard the piece once"
expect "$(sayings)" "$before" "the piece is heard as part of what he said, not as a new saying"
expect "$(act fact '{"Placed": {"cut": "'"$piece"'", "to": "Kept"}}')" "refused: addresses something already finished" "a sent piece cannot be put elsewhere"

echo "== No piece goes to the splitter, or to a chat that has closed"
kept_piece=$(box | jq -r '.stretches[0].pieces[1].id')
expect "$(act fact '{"Placed": {"cut": "'"$kept_piece"'", "to": {"Chat": "'"$splitter"'"}}}')" "refused: it is for something that is not one of Max's open chats" "a piece put in the splitter is refused"
act done "$chat" >/dev/null
drive settle "$chat" >/dev/null
expect "$(act fact '{"Placed": {"cut": "'"$kept_piece"'", "to": {"Chat": "'"$chat"'"}}}')" "refused: it is for something that is not one of Max's open chats" "a piece put in a chat that has closed is refused"

echo "== What he owes"
owed
kept=$(curl -sk "https://127.0.0.1:$(port)/view" | jq -r '[.rows.attention.Attention.lines[] | select(.owed | startswith("piece:"))] | length')
expect "$kept" 3 "his three kept pieces are lines he owes"
said=$(curl -sk "https://127.0.0.1:$(port)/view" | jq '[.rows.attention.Attention.lines[] | select(.title == "Book the dentist for Thursday.")] | length')
expect "$said" 1 "a kept piece reads as his words"
first_kept=$(curl -sk "https://127.0.0.1:$(port)/view" | jq -r '[.rows.attention.Attention.lines[] | select(.owed | startswith("piece:"))][0].owed')
expect "$(act finished "$first_kept")" included "he says one is done"
kept=$(curl -sk "https://127.0.0.1:$(port)/view" | jq -r '[.rows.attention.Attention.lines[] | select(.owed | startswith("piece:"))] | length')
expect "$kept" 2 "it leaves his list"
echo "== Done"
