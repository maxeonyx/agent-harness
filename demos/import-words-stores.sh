#!/usr/bin/env bash
# Max's words from every store of transcripts on a machine, imported into
# one record, on the test brain `words-stores` (dev/drive.mjs). The demo
# writes, in directories of its own, as the machine `demo-box`:
# - Claude Code's live projects directory, with session A: two of Max's
#   sends and an agent's reply;
# - a mirror of it, as an hourly rsync keeps one: A as a hard link of the
#   live file; session B, which the live store has since deleted; and,
#   under a dated directory, an older A, rewritten since, holding a send
#   the live A no longer has;
# - an OpenCode database with both of its layers: his message, in both
#   layers; his `@` mention, beside OpenCode's read of the file; a
#   "continue" OpenCode sent itself; a compaction; a sub-agent's session
#   with its prompt; and a message in the newer layer alone.
# Step by step it shows:
# - the import: seven sayings, one per send of his, from two sources;
#   the hard link read once, the older A read as a copy of its own;
# - the sources byte for byte as they were;
# - the brain and its limb restarting: nothing added;
# - a message appended to the OpenCode session while it runs: one added;
# - B deleted from the mirror: its saying stays.
# Free: no model. On a machine whose face certificate names `localhost`,
# run it with DRIVE_HOST=localhost.
set -euo pipefail
cd "$(dirname "$0")/.."
drive() { node dev/drive.mjs "$1" --brain words-stores "${@:2}"; }
at=.drive.ignore/words-stores
trap 'drive down' EXIT
drive down --wipe >/dev/null
cargo build -q -p harness-limb-machine

root=$PWD/$at/stores
rm -rf "$root"
live=$root/claude/projects
mirror=$root/claude-archive
opencode=$root/opencode
mkdir -p "$live/-home-sam-widgets" "$mirror/current/-home-sam-widgets" \
  "$mirror/superseded/2026-12-02/-home-sam-widgets" "$opencode"
sid_a=0a0a0a0a-0000-4000-8000-00000000000a
sid_b=0b0b0b0b-0000-4000-8000-00000000000b

# One transcript entry, as Claude Code writes it.
entry() { # SESSION UUID TIME TYPE ORIGIN CONTENT
  jq -cn --arg s "$1" --arg u "$2" --arg t "$3" --arg type "$4" --arg o "$5" --argjson c "$6" '
    {parentUuid: null, isSidechain: false, userType: "external", cwd: "/home/sam/widgets",
     sessionId: $s, version: "2.0.0", type: $type, message: {role: $type, content: $c},
     uuid: $u, timestamp: $t}
    + (if $o == "" then {} else {origin: {kind: $o}} end)'
}
a1=$(entry $sid_a a1 2026-12-08T00:02:09.000Z user human '"Ship the widgets release today."')
a2=$(entry $sid_a a2 2026-12-08T00:05:30.250Z user human '"And tell me when it is out."')
reply=$(entry $sid_a a3 2026-12-08T00:05:40.000Z assistant "" '[{"type":"text","text":"On it."}]')
dropped=$(entry $sid_a a0 2026-12-08T00:01:00.000Z user human '"Before anything: back up the widgets."')
printf '%s\n' "$a1" "$a2" "$reply" >"$live/-home-sam-widgets/$sid_a.jsonl"
ln "$live/-home-sam-widgets/$sid_a.jsonl" "$mirror/current/-home-sam-widgets/$sid_a.jsonl"
printf '%s\n' "$(entry $sid_b b1 2026-11-02T21:00:00.000Z user human '"Which widgets sold best in October?"')" \
  >"$mirror/current/-home-sam-widgets/$sid_b.jsonl"
printf '%s\n' "$dropped" "$a1" >"$mirror/superseded/2026-12-02/-home-sam-widgets/$sid_a.jsonl"

# An OpenCode database, laid out as OpenCode lays out both its layers.
python3 - "$opencode/opencode.db" <<'EOF'
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
db.executescript("""
CREATE TABLE session (id text PRIMARY KEY, parent_id text, directory text NOT NULL);
CREATE TABLE session_v2 (id text PRIMARY KEY, parent_id text, directory text NOT NULL);
CREATE TABLE message (id text PRIMARY KEY, session_id text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
CREATE TABLE part (id text PRIMARY KEY, message_id text NOT NULL, session_id text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
CREATE TABLE session_message (id text PRIMARY KEY, session_id text NOT NULL, type text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL, seq integer NOT NULL);
""")
for table in ("session", "session_v2"):
    db.execute(f"INSERT INTO {table} VALUES ('ses_boat', NULL, '/home/sam/boat')")
    db.execute(f"INSERT INTO {table} VALUES ('ses_sub', 'ses_boat', '/home/sam/boat')")
def message(session, id, at, parts):
    data = {"role": "user", "time": {"created": at}, "agent": "build"}
    db.execute("INSERT INTO message VALUES (?, ?, ?, ?, ?)", (id, session, at, at, json.dumps(data)))
    for i, part in enumerate(parts):
        db.execute("INSERT INTO part VALUES (?, ?, ?, ?, ?, ?)", (f"prt_{id}_{i}", id, session, at, at, json.dumps(part)))
def row(session, id, kind, at, text):
    data = {"time": {"created": at}, "text": text, "files": [], "agents": []}
    db.execute("INSERT INTO session_message VALUES (?, ?, ?, ?, ?, ?, ?)", (id, session, kind, at, at, json.dumps(data), at))
t = 1796688000000  # 2026-12-08T00:00:00Z
message("ses_boat", "msg_01", t + 1000, [{"type": "text", "text": "The hull should be cedar strip."}])
row("ses_boat", "msg_01", "user", t + 1000, "The hull should be cedar strip.")
message("ses_boat", "msg_02", t + 2000, [
    {"type": "text", "text": "Check @plans.md against that."},
    {"type": "file", "mime": "text/plain", "filename": "plans.md", "url": "file:///home/sam/boat/plans.md"},
    {"type": "text", "synthetic": True, "text": "Called the Read tool with the following input: {}"}])
message("ses_boat", "msg_03", t + 3000, [{"type": "text", "synthetic": True, "text": "Continue if you have next steps", "metadata": {"compaction_continue": True}}])
message("ses_boat", "msg_04", t + 4000, [{"type": "compaction", "auto": True}])
message("ses_sub", "msg_05", t + 5000, [{"type": "text", "text": "You are a sub-agent: list the plans."}])
row("ses_boat", "msg_06", "user", t + 6000, "Cedar, not pine.")
db.commit()
EOF

offer=$(jq -cn --arg l "$live" --arg m "$mirror" --arg o "$opencode" '{projects: [$l, $m], opencode: [$o], machine: "demo-box"}')
up() { drive up scripted --offer "transcripts=$offer" >/dev/null; }
up

view() {
  local port
  port=$(cat "$at/port")
  curl -sk "https://127.0.0.1:$port/view" | jq -c '.rows.harness.Harness.outside | {sayings,
    logs: [.tails[] | {log, upto}], refused: (.refused | length),
    health: [.health[] | select(.source | endswith(".demo-box")) | {source, unread}]}'
}
until_view() {
  for _ in $(seq 300); do
    if view | jq -e "$1" >/dev/null 2>&1; then
      view | jq .
      return
    fi
    sleep 0.2
  done
  echo "timed out waiting for: $1" >&2
  view >&2
  exit 1
}
sources() { find "$root" -type f ! -name '*-shm' ! -name '*-wal' -print0 | sort -z | xargs -0 sha256sum; }
before=$(sources)

echo "== The first import: seven sayings from two sources; A's hard link read once, its older copy as a log of its own"
until_view '.sayings == 7 and ([.logs[] | select(.log | contains("/copy:"))] | length) == 1'
grep -h '^transcripts:' "$at"/state/harness/limbs/*/log | sed 's/; not his:.*//'

echo
echo "== The sources, byte for byte as they were"
if [ "$(sources)" = "$before" ]; then echo "unchanged: $(echo "$before" | wc -l) files"; else echo "CHANGED" >&2; exit 1; fi

echo
echo "== The brain and its limb restarted: nothing added"
drive down >/dev/null
up
sleep 8
until_view '.sayings == 7' | jq -c '{sayings}'

echo
echo "== A message appended to the OpenCode session while it runs: one added"
python3 - "$opencode/opencode.db" <<'EOF'
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
at = 1796688000000 + 7000
data = {"time": {"created": at}, "text": "Order the cedar.", "files": [], "agents": []}
db.execute("INSERT INTO session_message VALUES ('msg_07', 'ses_boat', 'user', ?, ?, ?, ?)", (at, at, json.dumps(data), at))
db.commit()
EOF
until_view '.sayings == 8' | jq -c '{sayings}'

echo
echo "== B deleted from the mirror: its saying stays"
rm "$mirror/current/-home-sam-widgets/$sid_b.jsonl"
sleep 6
until_view '.sayings == 8' | jq -c '{sayings}'
