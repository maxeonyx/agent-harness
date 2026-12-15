#!/usr/bin/env bash
# A record an older importer wrote is read again by the newer one. On the
# test brain `words-old` (dev/drive.mjs), as the machine `demo-box`, it
# writes Claude Code transcripts:
# - session A, his: "Start the build." and "Run the tests.";
# - sessions C1 and C2, Claude Desktop continuations of A: each begins
#   with A's history copied in as its own, then one message he typed.
# It imports them first with the importer as it was before it told
# copies apart (the machine limb built from commit 2fd7c29, the parent of
# this importer's first change), into a brain of today: that importer
# placed the copies as sends of C1 and C2, so "Start the build." opens
# three sessions and is held out as not known. Then it restarts the brain
# with today's limb: its importer, whose rules are newer than those the
# record's watermarks were read by, reads each transcript again from its
# start, and its reading of each send replaces the older one. It shows:
# - the copies marked as copies in the newest facts, "Start the build."
#   his again, nothing held out, and no saying added or lost (four);
# - a restart reads nothing again;
# - rolled back to the old importer, which states its older reading of
#   every send again, his words stay as they were.
# Free: no model, but the first run builds the old limb (a few minutes).
# On a machine whose face certificate names `localhost`, run it with
# DRIVE_HOST=localhost.
set -euo pipefail
cd "$(dirname "$0")/.."
export LC_ALL=C
drive() { node dev/drive.mjs "$1" --brain words-old "${@:2}"; }
at=.drive.ignore/words-old
# The limb outlives its brain's restart: `stop` ends both.
stop() { drive down >/dev/null; for pid in $(fuser "$at"/state/harness/limbs/*/lock 2>/dev/null); do kill "$pid"; done; }
trap stop EXIT
drive down --wipe >/dev/null

old=$PWD/.drive.ignore/importer-2fd7c29
if [ ! -x "$old/target/release/harness-limb" ]; then
  echo "== Building the old importer's limb"
  mkdir -p "$old/src"
  git archive 2fd7c29 | tar -x -C "$old/src"
  CARGO_TARGET_DIR=$old/target cargo build -q --release --manifest-path "$old/src/Cargo.toml" -p harness-limb-machine
fi

root=$PWD/$at/stores
rm -rf "$root"
live=$root/projects/-home-sam-boat
mkdir -p "$live"
entry() { # SESSION UUID TIME CONTENT
  jq -cn --arg s "$1" --arg u "$2" --arg t "$3" --argjson c "$4" '
    {parentUuid: null, isSidechain: false, userType: "external", cwd: "/home/sam/boat",
     sessionId: $s, version: "2.0.0", type: "user", message: {role: "user", content: $c},
     uuid: $u, timestamp: $t, origin: {kind: "human"}}'
}
sid_a=0a0a0a0a-0000-4000-8000-00000000000a
printf '%s\n' "$(entry $sid_a a1 2026-12-08T00:00:00.000Z '"Start the build."')" \
  "$(entry $sid_a a2 2026-12-08T00:01:00.000Z '"Run the tests."')" >"$live/$sid_a.jsonl"
for i in 1 2; do
  sid=0c0c0c0c-0000-4000-8000-00000000000$i
  # As Claude Desktop starts a continuation: the message that continues
  # it queued, then the history so far, rewritten as the new session's.
  printf '%s\n' "$(jq -cn --arg s $sid --arg i $i '{type: "queue-operation", operation: "enqueue", timestamp: "2026-12-08T0\($i):00:00.000Z", sessionId: $s, content: "Continue, part \($i)."}')" \
    "$(entry $sid c${i}1 2026-12-08T00:00:00.000Z '"Start the build."')" \
    "$(entry $sid c${i}2 2026-12-08T00:01:00.000Z '"Run the tests."')" \
    "$(entry $sid c${i}3 2026-12-08T0$i:00:00.000Z "\"Continue, part $i.\"")" >"$live/$sid.jsonl"
done

offer=$(jq -cn --arg p "$root/projects" '{projects: $p, machine: "demo-box"}')
view() {
  curl -sk "https://127.0.0.1:$(cat "$at/port")/view" |
    jq -c '.rows.harness.Harness.outside | {sayings, whose: .whose["claude-code.demo-box"]}'
}
until_view() {
  for _ in $(seq 300); do
    if view | jq -e "$1" >/dev/null 2>&1; then view; return; fi
    sleep 0.2
  done
  echo "timed out waiting for: $1" >&2
  view >&2
  exit 1
}
# The newest fact of each send at each entry: its rules, the session, and
# whether it is marked a copy.
said() {
  python3 - "$at/brain.sqlite" <<'EOF'
import json, sqlite3, sys
db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
newest = {}
for (record,) in db.execute("SELECT record FROM record WHERE record LIKE '%\"Said\":{%' ORDER BY clock"):
    for fact in json.loads(record)["what"].get("Said", {}).get("facts", []):
        said = fact.get("Said")
        if said:
            (words,) = db.execute("SELECT bytes FROM value WHERE id = ?", (bytes.fromhex(said["words"]),)).fetchone()
            place = said["place"]
            newest[(place["thing"]["name"][-2:], place["entry"])] = (said["by"]["Code"]["rules"], words.decode(), place.get("copy", False))
for (session, entry), (rules, words, copy) in sorted(newest.items()):
    print(f"session …{session} {entry:<4} rules {rules}  {json.dumps(words):<22} {'copy' if copy else ''}")
EOF
}

echo "== The old importer's record"
drive up scripted --limbs "$old/target/release" --offer "transcripts=$offer" >/dev/null
until_view '.whose | add == 4'
said
until_view '.sayings == 3 and .whose == {"Max": 3, "Unknown": 1}' >/dev/null
echo "\"Start the build.\" opens three sessions in it, so it is held out as not known."

echo
echo "== Today's importer reads it again"
stop
drive up scripted --offer "transcripts=$offer" >/dev/null
until_view '.sayings == 4 and .whose == {"Max": 4}'
said
said | grep -q '…01 c11  rules 4 .* copy$' || { echo "NOT AS EXPECTED: C1's copy of A's first send is not marked a copy" >&2; exit 1; }

echo
echo "== The brain restarted: nothing read again"
# How many facts of sends the record holds.
facts() {
  python3 - "$at/brain.sqlite" <<'EOF'
import json, sqlite3, sys
db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
print(sum(1 for (r,) in db.execute("SELECT record FROM record WHERE record LIKE '%\"Said\":{%'")
          for f in json.loads(r)["what"].get("Said", {}).get("facts", []) if "Said" in f))
EOF
}
sleep 6
before=$(facts)
stop
drive up scripted --offer "transcripts=$offer" >/dev/null
sleep 6
until_view '.sayings == 4 and .whose == {"Max": 4}'
after=$(facts)
[ "$before" = "$after" ] || { echo "NOT AS EXPECTED: $before facts of sends before the restart, $after after" >&2; exit 1; }
echo "facts of sends: $before before, $after after"

echo
echo "== Rolled back to the old importer: his words as they were"
# The old limb cannot read today's watermarks, so it reads every
# transcript again from its start and states its older reading of each
# send. A reading older than one the record holds is not taken.
stop
drive up scripted --limbs "$old/target/release" --offer "transcripts=$offer" >/dev/null
for _ in $(seq 150); do [ "$(facts)" -gt "$after" ] && break; sleep 0.2; done
[ "$(facts)" -gt "$after" ] || { echo "NOT AS EXPECTED: the old importer stated nothing again" >&2; exit 1; }
sleep 2
until_view '.sayings == 4 and .whose == {"Max": 4}'
echo "facts of sends: $(facts), the old reading's again among them"
