#!/usr/bin/env bash
# A brain from before Max's order was computed replays in this build, on
# the scratch brain `old-records`. Free: no model is called, and the gate
# runs signed out.
# - Two chats run, and three more that he closes or that end: one he marks
#   Done, one he stops, one that fails; the brain stops.
# - Records as the old builds wrote them are added to its database: the
#   brain's scheduler stating a Ranking in the same record as a rename of
#   the first chat, and his face stating a Focus in the same record as a
#   rename of the second.
# - The gate on a copy of the database folds every record and skips none.
# - The brain starts on it: both renames stand beside the old facts, which
#   fold to nothing; the refold adds no line for a chat he closed, and the
#   one that failed stays, marked stopped.
set -euo pipefail
cd "$(dirname "$0")/.."
brain=old-records
drive() { node dev/drive.mjs "$1" --brain "$brain" "${@:2}"; }
at=.drive.ignore/$brain
trap 'drive down >/dev/null 2>&1 || true' EXIT
drive down --wipe >/dev/null 2>&1 || true
check() { if eval "$1"; then echo "  ok: $2"; else echo "  FAILED: $2" >&2; exit 1; fi; }

drive up scripted --login "$PWD/$at/signed-out.sqlite" >/dev/null
mkdir -p "$at/dir"
first=$(drive chat chat "$PWD/$at/dir" "Hi.
say Hi.")
second=$(drive chat chat "$PWD/$at/dir" "Hello.
say Hello.")
drive settle "$first" >/dev/null
drive settle "$second" >/dev/null
nice -n 19 cargo build -q --release -p harness-brain --example act
max() { "$PWD/target/release/examples/act" "$(cat "$at/port")" "$@" | tail -1; }
facing() { local c; c=$(drive chat chat "$PWD/$at/dir" "$1
say Over to you."); drive settle "$c" >/dev/null; echo "$c"; }
done_chat=$(facing "Tidy up.")
stop_chat=$(facing "Never mind.")
fail_chat=$(facing "Try this.")
max done "$done_chat" >/dev/null
max abandon "$stop_chat" 0 >/dev/null
max say "$fail_chat" "error 400 the request is malformed" >/dev/null
for c in "$done_chat" "$stop_chat" "$fail_chat"; do drive settle "$c" >/dev/null || true; done
sleep 2
drive down >/dev/null

echo "== Records as the old builds wrote them"
db=$at/brain.sqlite
q() { sqlite3 "$db" "$1"; }
brainside=$(q "select replica from meta")
face=$(q "select replica from record where record like '%\"Seen\"%' and replica != '$brainside' limit 1")
# A record of REPLICA saying WHAT; prints its place, `<replica>.<n>`.
put() { # REPLICA WHAT
  local n clock
  n=$(($(q "select coalesce(max(n), 0) from record where replica = '$1'") + 1))
  clock=$(($(q "select max(clock) from record") + 1))
  local record="{\"at\":\"$1.$n\",\"clock\":$clock,\"what\":$2}"
  echo "  $record" >&2
  q "insert into record (replica, n, clock, vals, record) values ('$1', $n, $clock, x'', '$record')"
  echo "$1.$n"
}
# A record stating FACTS; one from his face is then included by the brain,
# as the brain includes each of his records as it arrives.
append() { # REPLICA FACTS
  local at
  at=$(put "$1" "{\"Said\":{\"values\":[],\"facts\":$2}}")
  if [[ $1 != "$brainside" ]]; then put "$brainside" "{\"Included\":{\"of\":\"$at\",\"refused\":null}}" >/dev/null; fi
}
append "$brainside" "[{\"Ranking\":{\"order\":[{\"task\":\"$first\",\"why\":\"oldest first\"}]}},{\"Task\":[\"$first\",{\"Renamed\":\"Renamed beside a ranking\"}]}]"
append "$face" "[{\"Focus\":{\"task\":\"$second\"}},{\"Task\":[\"$second\",{\"Renamed\":\"Renamed beside a focus\"}]}]"

echo
echo "== The gate, on a copy"
sqlite3 "$db" ".backup '$at/copy.sqlite'"
gate=$(timeout 300 target/release/harness-brain --check "$at/copy.sqlite" --login "$PWD/$at/signed-out.sqlite" 2>&1 || true)
echo "$gate" | grep -i "fold\|skip\|pass\|fail" | head -5 | sed 's/^/  /'
check "! grep -qi 'skips the record' <<<\"\$gate\"" "no record is skipped"
check "grep -q 'gate: fold: passed' <<<\"\$gate\"" "every record folds"

echo
echo "== The brain starts on it"
drive up scripted --login "$PWD/$at/signed-out.sqlite" >/dev/null
port=$(cat "$at/port")
names=$(curl -sk "https://127.0.0.1:$port/view" | jq -r --arg a "$first" --arg b "$second" '[.rows | to_entries[] | .value.Task? // empty | select(.id == $a or .id == $b) | .name] | sort | join(" / ")')
echo "  $names"
check "[[ '$names' == 'Renamed beside a focus / Renamed beside a ranking' ]]" "both renames stand beside the old facts"
replies=$(curl -sk "https://127.0.0.1:$port/view" | jq -c --arg d "reply:$done_chat" --arg s "reply:$stop_chat" --arg f "reply:$fail_chat" '[.rows.attention.Attention.lines[] | select(.owed == $d or .owed == $s or .owed == $f) | {done: (.owed == $d), stop: (.owed == $s), stopped: (.stopped != null)}]')
echo "  closed chats' lines: $replies"
check "[[ '$replies' == '[{\"done\":false,\"stop\":false,\"stopped\":true}]' ]]" "no line for a chat he closed; the failed one stays, stopped"
echo "PASS"
