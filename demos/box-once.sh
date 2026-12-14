#!/usr/bin/env bash
# His box writes to the record once (crates/core/src/cut.rs), on the
# scratch brain `box-once`. Free: every role on the scripted model, whose
# script is the words he says, so each stretch carries its splitter's cut on
# its last lines, and the splitter cuts those lines too, onto nothing.
# Synthetic words only.
# - Three chats of his; one ends. His first stretch starts a splitter of its
#   own: it puts a piece in the ended chat and is told that is not one of
#   his open chats, then cuts the stretch into three pieces, to each open
#   chat and to nothing: every byte of the stretch is in exactly one piece,
#   only the piece on nothing shows lost, and the splitter has ended.
# - The brain is killed -9 and relaunched. His own cut over a piece is
#   refused: it overlaps. A cut inside a character, or past the end of his
#   words, or of words not said into his box, or of a range of other
#   words than its stretch's, or whose record does not carry the words it
#   cuts, is refused, and the brain stays up.
# - A stretch whose splitter cuts only its start: the rest shows uncut, not
#   being cut, and he puts it in a chat.
# - Two tabs send a piece: the brain includes one and refuses the other; the
#   chat hears the piece once, as words of his it heard, not a new thing he
#   said. A send carrying other words than the row's is refused, and so is a
#   send to a chat the piece is not in.
# - A sent piece cannot be put elsewhere; no piece can be put in a splitter.
#   A chat ends with a piece waiting for it: the piece shows lost, and
#   neither a send to it nor a place in it is taken.
brain=box-once
set -euo pipefail
cd "$(dirname "$0")/.."
drive() { node dev/drive.mjs "$1" --brain "$brain" "${@:2}"; }
at=.drive.ignore/$brain
work=$PWD/.drive.ignore/$brain-work && mkdir -p "$work"
trap 'drive down >/dev/null 2>&1 || true' EXIT
drive down --wipe >/dev/null 2>&1 || true
nice -n 19 cargo build -q --release -p harness-brain --example act
drive up scripted >/dev/null
port() { cat "$at/port"; }
act() { target/release/examples/act "$(port)" "$@" 2>>"$at-act.log" | tail -1; }
box() { curl -sk "https://127.0.0.1:$(port)/view" | jq '.rows.box.Box'; }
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
  box | jq -r '.stretches[] | (.pieces[] | "  \"\(.text)\" -> \(.to | if type == "object" then "chat \(.name)" else . end)\(if .sent then " (sent)" else "" end)\(if .lost then " (lost)" else "" end)"), (.uncut[] | "  \"\(.text)\" -> not cut")'
}
logged() { if grep -qF "$1" <<<"$2"; then echo "  ok: $3"; else echo "FAILED: $3: the log has no \"$1\"" >&2; exit 1; fi; }
expect() { if [ "$1" != "$2" ]; then echo "FAILED: $3: expected $2, got $1" >&2; exit 1; fi; echo "  ok: $3"; }
started() { cut -d' ' -f2; }

echo "== Three chats; one ends"
chat=$(act chat chat "$work" "say On it." | started)
intake=$(act chat chat "$work" "say On it too." | started)
ended=$(act chat chat "$work" "say Done soon." | started)
act done "$ended" >/dev/null
drive settle "$ended" >/dev/null

echo "== His first stretch: a splitter of its own cuts it"
first="The dashboard colours are too dark. Oh, and answer the design question on the intake agent.
tool cut {\"pieces\": [{\"to\": \"$ended\"}]}
tool cut {\"pieces\": [{\"ends\": \"too dark.\", \"to\": \"$chat\"}, {\"ends\": \"intake agent.\", \"to\": \"$intake\"}, {\"to\": \"nothing\"}]}"
splitter=$(act stretch "$first" | started)
until_box '(.stretches | length == 1) and (.stretches[0].pieces | length == 3) and (.stretches[0].cutting | not)'
logged "is not one of his open chats" "$(drive log "$splitter" --full)" "a piece put in a chat that has ended is refused, and nothing is cut"
rows
tiled=$(box | jq --arg t "$first" '.stretches[0] | [.pieces[] | [.start, .end]] | sort | . as $r | ($r[0][0] == 0) and ($r[-1][1] == ($t | utf8bytelength)) and all(range(1; $r | length); $r[. - 1][1] == $r[.][0])')
expect "$tiled" true "the three pieces tile the stretch, from its first byte to its last"
expect "$(box | jq -c '[.stretches[0].pieces[] | .lost]')" '[false,false,true]' "only the piece the splitter put on nothing shows lost"
expect "$(box | jq -c '.chats | map(.id) | index("'"$splitter"'")')" null "a splitter is not one of his chats"

echo "== The brain is killed -9 and relaunched"
kill -9 "$(cat "$at/pid")"
drive up scripted >/dev/null
s=$(box | jq -c '.stretches[0]')
piece=$(jq -r '.pieces[0].id' <<<"$s")
moved=$(jq -r '.pieces[1].id' <<<"$s")
cut_of() { jq -c --argjson r "$1" --argjson to "$2" '{Cut: {span: {saying: {at: .at, words: .words}, version: .words, range: $r}, to: $to}}' <<<"$s"; }
expect "$(act fact "$(cut_of '{"start": 0, "end": 5}' '"Nothing"')" "$first")" "refused: it overlaps a piece already cut from those words" "his cut over the first piece is refused"
expect "$(act fact "$(cut_of '{"start": 3, "end": 9999}' '"Nothing"')" "$first")" "refused: its range is not words inside what it cuts" "a cut past the end of his words is refused"
accent="Café first.
tool cut {\"pieces\": [{\"ends\": \"first.\", \"to\": \"nothing\"}]}"
act stretch "$accent" >/dev/null
until_box '(.stretches | length == 2) and (.stretches[1].cutting | not)'
s=$(box | jq -c '.stretches[1]')
expect "$(act fact "$(cut_of '{"start": 0, "end": 4}' '"Nothing"')" "$accent")" "refused: its range is not words inside what it cuts" "a cut ending inside the é of Café is refused"
expect "$(act fact "$(cut_of '{"start": 0, "end": 5}' '"Nothing"')")" "refused: value $(jq -r .words <<<"$s") is neither stored nor sent" "a cut whose record does not carry the words it cuts is refused"
other=$(box | jq -r '.stretches[0].words')
expect "$(act fact "$(jq -c --arg v "$other" '.Cut.span.version = $v' <<<"$(cut_of '{"start": 0, "end": 5}' '"Nothing"')")" "$accent" "$first")" "refused: does not concern what it is routed to" "a cut of a range of other words than its stretch's is refused"
s=$(box | jq -c '.stretches[0] | .at += 1')
expect "$(act fact "$(cut_of '{"start": 0, "end": 5}' '"Nothing"')" "$first")" "refused: names something the brain has never seen" "a cut of words not said into his box is refused"
curl -sk "https://127.0.0.1:$(port)/view" >/dev/null && echo "  ok: the brain is up"

echo "== A stretch whose splitter cuts only its start"
third="Book the dentist for Thursday. And the release notes need a line about the box.
tool cut {\"pieces\": [{\"ends\": \"Thursday.\", \"to\": \"$chat\"}]}"
act stretch "$third" >/dev/null
until_box '(.stretches | length == 3) and (.stretches[2].cutting | not)'
rows
s=$(box | jq -c '.stretches[2]')
waiting=$(jq -r '.pieces[0].id' <<<"$s")
expect "$(jq -r '.uncut | length' <<<"$s")" 1 "the rest shows uncut, with its splitter ended"
echo "== He puts the uncut rest in a chat"
range=$(jq -c '.uncut[0] | {start, end}' <<<"$s")
expect "$(act fact "$(cut_of "$range" '{"Chat": "'"$intake"'"}')" "$third")" included "his cut of the rest is included"
until_box '.stretches[2].uncut | length == 0'
rows

echo "== Two tabs send the chat's piece"
sayings() { curl -sk "https://127.0.0.1:$(port)/view" | jq '.rows.harness.Harness.outside.sayings'; }
before=$(sayings)
shown=$(box | jq -r --arg p "$piece" '.stretches[].pieces[] | select(.id == $p) | .text')
sent='{"Sent": {"cut": "'"$piece"'", "to": "'"$chat"'"}}'
other=$(act fact "$sent" "The dashboard colours are too light." || true)
case $other in "refused: value "*" is neither stored nor sent") echo "  ok: a send carrying other words than the row's is refused";; *) echo "FAILED: a send carrying other words: $other" >&2; exit 1;; esac
moved_text=$(box | jq -r --arg p "$moved" '.stretches[].pieces[] | select(.id == $p) | .text')
expect "$(act fact '{"Sent": {"cut": "'"$moved"'", "to": "'"$chat"'"}}' "$moved_text")" "refused: it sends a piece to a chat it has been moved from" "a send to a chat the piece is not in is refused"
expect "$(act fact "$sent" "$shown")" included "the first tab's send, carrying the row's words, is included"
expect "$(act fact "$sent" "$shown")" "refused: creates something that already exists" "the second tab's send is refused"
drive settle "$chat" >/dev/null
heard=$(drive log "$chat" --full | grep -cxF "max: The dashboard colours are too dark." || true)
expect "$heard" 1 "the chat heard the piece once"
expect "$(sayings)" "$before" "the piece is heard as part of what he said, not as a new saying"
expect "$(act fact '{"Placed": {"cut": "'"$piece"'", "to": "Nothing"}}')" "refused: addresses something already finished" "a sent piece cannot be put elsewhere"

echo "== No piece goes to a splitter, or to a chat that has ended"
busy=$(act stretch "slow 60000 say Still cutting." | started)
expect "$(act fact '{"Placed": {"cut": "'"$moved"'", "to": {"Chat": "'"$busy"'"}}}')" "refused: it is for something that is not one of Max's open chats" "a piece put in a splitter still at work is refused"
act done "$chat" >/dev/null
drive settle "$chat" >/dev/null
until_box '[.stretches[].pieces[] | select(.id == "'"$waiting"'") | .lost] == [true]'
echo "  ok: a piece waiting for a chat that ended shows lost"
waiting_text=$(box | jq -r --arg p "$waiting" '.stretches[].pieces[] | select(.id == $p) | .text')
expect "$(act fact '{"Sent": {"cut": "'"$waiting"'", "to": "'"$chat"'"}}' "$waiting_text")" "refused: it is for something that is not one of Max's open chats" "its send to the ended chat is refused"
expect "$(act fact '{"Placed": {"cut": "'"$moved"'", "to": {"Chat": "'"$chat"'"}}}')" "refused: it is for something that is not one of Max's open chats" "a piece put in a chat that has ended is refused"

echo "== Done"
