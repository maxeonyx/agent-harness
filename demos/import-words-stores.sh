#!/usr/bin/env bash
# Max's words from every store of transcripts on a machine, imported into
# one record, on the test brain `words-stores` (dev/drive.mjs). The demo
# writes, in directories of its own, as the machine `demo-box`:
# - Claude Code's live projects directory, with session A: two of Max's
#   sends and an agent's reply; and session F, every shape of entry
#   Claude Code writes (crates/limb-transcripts/fixtures/claude-code.jsonl):
#   his in each shape, a slash command he typed, a shell command he ran
#   with its output, `/model`, an entry replayed from another session, one
#   that names the session it was resumed from, and all that is not his;
#   and session C, a Claude Desktop continuation of A: A's history copied
#   in, dated before C began, a send whose original is gone, and his
#   first send in C;
# - a mirror of it, as an hourly rsync keeps one: A as a hard link of the
#   live file; session B, which the live store has since deleted; and,
#   under a dated directory, an older A, rewritten since, holding a send
#   the live A no longer has;
# - an OpenCode database with both of its layers: his message, in both
#   layers; his `@` mention, beside OpenCode's read of the file; a
#   "continue" OpenCode sent itself; a compaction; a sub-agent's session
#   with its prompt; a message in the newer layer alone; a session
#   `opencode run` started; one a program started in /tmp; a fork,
#   holding a copy of his first message and one he said in it; a
#   session an agent started with its `spin-out` tool, its first message
#   the agent's prompt and its second his; and two slash commands
#   expanded from his templates, one with his argument, one with none.
# Step by step it shows, reading the record itself:
# - the import: exactly the expected sends, each in the session it was
#   sent in, from two sources, each copy's place marked as a copy, and
#   each send not his marked with whose its store says it is (his
#   sayings, `sayings` in the brain's view, are 18);
# - the sources byte for byte as they were, and nothing written beside the
#   database;
# - the brain and its limb restarting: no fact added;
# - OpenCode rewriting his message after the turn, as it does a minute
#   later: no fact added;
# - a message appended to the OpenCode session while it runs: one added;
# - B deleted from the mirror: its saying stays.
# Free: no model. On a machine whose face certificate names `localhost`,
# run it with DRIVE_HOST=localhost.
set -euo pipefail
cd "$(dirname "$0")/.."
export LC_ALL=C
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
mkdir -p "$live/-home-sam-widgets" "$live/-home-max-project" "$mirror/current/-home-sam-widgets" \
  "$mirror/superseded/2026-12-02/-home-sam-widgets" "$opencode"
sid_a=0a0a0a0a-0000-4000-8000-00000000000a
sid_b=0b0b0b0b-0000-4000-8000-00000000000b
cp crates/limb-transcripts/fixtures/claude-code.jsonl "$live/-home-max-project/00000000-0000-4000-8000-000000000011.jsonl"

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
# C, a Claude Desktop continuation of A: it begins (its first conversation
# entry) after the history it copies in, rewritten as C's own.
sid_c=0c0c0c0c-0000-4000-8000-00000000000c
{
  jq -cn --arg s $sid_c '{type: "custom-title", customTitle: "Widgets", sessionId: $s}'
  jq -cn --arg s $sid_c '{type: "queue-operation", operation: "enqueue", timestamp: "2026-12-08T01:00:00.000Z", sessionId: $s, content: "Now the docs."}'
  entry $sid_c c1 2026-12-08T00:02:09.000Z user human '"Ship the widgets release today."'
  entry $sid_c c2 2026-12-07T23:00:00.000Z user human '"Paint them blue."'
  entry $sid_c c3 2026-12-08T01:00:00.010Z user human '"Now the docs."'
} >"$live/-home-sam-widgets/$sid_c.jsonl"
# His OpenCode command templates.
commands=$root/opencode-commands
mkdir -p "$commands"
printf -- '---\ndescription: Explain something\n---\nLoad the `explaining` skill, then explain: $ARGUMENTS\n' >"$commands/explain.md"
printf -- '---\ndescription: Tidy up\n---\nTidy the workspace.\n' >"$commands/tidy.md"

# An OpenCode database, laid out as OpenCode lays out both its layers, in
# write-ahead-log mode as OpenCode keeps it.
python3 - "$opencode/opencode.db" <<'EOF'
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
db.executescript("""
PRAGMA journal_mode = WAL;
CREATE TABLE session (id text PRIMARY KEY, parent_id text, directory text NOT NULL, permission text, time_created integer NOT NULL);
CREATE TABLE session_v2 (id text PRIMARY KEY, parent_id text, directory text NOT NULL, permission text, time_created integer NOT NULL, fork_session_id text);
CREATE TABLE message (id text PRIMARY KEY, session_id text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
CREATE TABLE part (id text PRIMARY KEY, message_id text NOT NULL, session_id text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
CREATE TABLE session_message (id text PRIMARY KEY, session_id text NOT NULL, type text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL, seq integer NOT NULL);
""")
t = 1796688000000  # 2026-12-08T00:00:00Z
run = json.dumps([{"permission": "question", "pattern": "*", "action": "deny"},
                  {"permission": "plan_enter", "pattern": "*", "action": "deny"}])
def session(id, parent, directory, created, permission=None, fork=None):
    db.execute("INSERT INTO session VALUES (?, ?, ?, ?, ?)", (id, parent, directory, permission, created))
    # The newer table does not keep `opencode run`'s permission.
    db.execute("INSERT INTO session_v2 VALUES (?, ?, ?, NULL, ?, ?)", (id, parent, directory, created, fork))
def message(session, id, at, parts):
    data = {"role": "user", "time": {"created": at}, "agent": "build"}
    db.execute("INSERT INTO message VALUES (?, ?, ?, ?, ?)", (id, session, at, at, json.dumps(data)))
    for i, part in enumerate(parts):
        db.execute("INSERT INTO part VALUES (?, ?, ?, ?, ?, ?)", (f"prt_{id}_{i}", id, session, at, at, json.dumps(part)))
def row(session, id, kind, at, text):
    data = {"time": {"created": at}, "text": text, "files": [], "agents": []}
    db.execute("INSERT INTO session_message VALUES (?, ?, ?, ?, ?, ?, ?)", (id, session, kind, at, at, json.dumps(data), at))
session("ses_boat", None, "/home/sam/boat", t)
session("ses_sub", "ses_boat", "/home/sam/boat", t + 4500)
session("ses_run", None, "/home/sam/boat", t + 8000, run)
session("ses_tmp", None, "/tmp/tmp.Xq3vT0", t + 9000)
session("ses_fork", None, "/home/sam/boat", t + 10000, fork="ses_boat")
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
message("ses_run", "msg_08", t + 8000, [{"type": "text", "text": "Reply with exactly: OK\n"}])
message("ses_tmp", "msg_09", t + 9000, [{"type": "text", "text": "say hello\n"}])
message("ses_fork", "msg_10", t + 1000, [{"type": "text", "text": "The hull should be cedar strip."}])
row("ses_fork", "msg_11", "user", t + 11000, "Try the fork with oak.")
# Slash commands, as OpenCode records them: their templates expanded.
message("ses_boat", "msg_15", t + 15000, [{"type": "text", "text": "Load the `explaining` skill, then explain: the keel"}])
message("ses_boat", "msg_16", t + 16000, [{"type": "text", "text": "Tidy the workspace."}])
# An agent in ses_boat starts a session with its prompt.
prompt = "Sand the deck, then report back."
db.execute("INSERT INTO message VALUES ('msg_12', 'ses_boat', ?, ?, ?)", (t + 12000, t + 12000, json.dumps({"role": "assistant", "time": {"created": t + 12000}})))
db.execute("INSERT INTO part VALUES ('prt_msg_12_0', 'msg_12', 'ses_boat', ?, ?, ?)", (t + 12000, t + 12000, json.dumps(
    {"type": "tool", "tool": "spin-out", "state": {"status": "completed", "input": {"dir": "/home/sam/boat", "prompt": prompt}}})))
session("ses_spun", None, "/home/sam/boat", t + 12500)
message("ses_spun", "msg_13", t + 13000, [{"type": "text", "text": prompt}])
message("ses_spun", "msg_14", t + 14000, [{"type": "text", "text": "Use 120 grit."}])
db.commit()
EOF

offer=$(jq -cn --arg l "$live" --arg m "$mirror" --arg o "$opencode" --arg c "$commands" '{projects: [$l, $m], opencode: [$o], commands: [$c], machine: "demo-box"}')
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
      view | jq -c "${2:-.}"
      return
    fi
    sleep 0.2
  done
  echo "timed out waiting for: $1" >&2
  view >&2
  exit 1
}
# Every Said fact in the record, with its words: one line each, sorted.
said() {
  python3 - "$at/brain.sqlite" <<'EOF'
import json, sqlite3, sys
db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
facts = []
for (record,) in db.execute("SELECT record FROM record WHERE record LIKE '%\"Said\":{%'"):
    for fact in json.loads(record)["what"].get("Said", {}).get("facts", []):
        said = fact.get("Said")
        if said:
            (words,) = db.execute("SELECT bytes FROM value WHERE id = ?", (bytes.fromhex(said["words"]),)).fetchone()
            thing = said["place"]["thing"]
            copy = "  (copy)" if said["place"].get("copy") else ""
            whose = f'  [{json.dumps(said["whose"]["who"])}]' if "whose" in said else ""
            facts.append(f'{said["at"]}  {thing["source"]}/{thing["name"][-12:]}  {json.dumps(words.decode(), ensure_ascii=False)}{copy}{whose}')
print("\n".join(sorted(facts)))
EOF
}
# The record holds the same facts as after the first import.
same() {
  local now
  now=$(said)
  if [ "$now" = "$first" ]; then echo "the same $(wc -l <<<"$first") facts"; else
    echo "THE FACTS CHANGED:" >&2; diff <(echo "$first") <(echo "$now") >&2; exit 1; fi
}
sources() { find "$root" -type f ! -name '*-shm' ! -name '*-wal' -print0 | sort -z | xargs -0 sha256sum; }
before=$(sources)

echo "== The first import: one fact per send, each in the session it was sent in, with whose its store says it is"
# A send in two entries (typed, then queued) is one saying in two places;
# A's first send, in both the live A and its older rewritten copy, is
# stated from each, one saying in one place, and from C, a copy's place.
until_view '.sayings == 18' '{sayings, refused, health}'
expected='1792036876512  claude-code.demo-box/000000000011  "Keep the plan short —\n  and quote me exactly: «café» 🌿  "
1792036876512  claude-code.demo-box/000000000011  "Keep the plan short —\n  and quote me exactly: «café» 🌿  "
1792036876512  claude-code.demo-box/000000000011  "TEXT"
1792036876512  claude-code.demo-box/000000000011  "/compact keep the plan"
1792036920000  claude-code.demo-box/000000000011  "ls -la ~/widgets"
1792036980000  claude-code.demo-box/000000000011  "Replayed from the session I said it in."  (copy)
1792037040000  claude-code.demo-box/0000000000aa  "Said in the session this one was resumed from."
1793653200000  claude-code.demo-box/00000000000b  "Which widgets sold best in October?"
1796688060000  claude-code.demo-box/00000000000a  "Before anything: back up the widgets."
1796688129000  claude-code.demo-box/00000000000a  "Ship the widgets release today."
1796688129000  claude-code.demo-box/00000000000a  "Ship the widgets release today."
1796688330250  claude-code.demo-box/00000000000a  "And tell me when it is out."
1796688129000  claude-code.demo-box/00000000000c  "Ship the widgets release today."  (copy)
1796684400000  claude-code.demo-box/00000000000c  "Paint them blue."  (copy)
1796691600010  claude-code.demo-box/00000000000c  "Now the docs."
1796688001000  opencode.demo-box/ses_fork  "The hull should be cedar strip."  (copy)
1796688015000  opencode.demo-box/ses_boat  "the keel"
1796688001000  opencode.demo-box/ses_boat  "The hull should be cedar strip."
1796688002000  opencode.demo-box/ses_boat  "Check @plans.md against that."
1796688006000  opencode.demo-box/ses_boat  "Cedar, not pine."
1796688005000  opencode.demo-box/ses_sub  "You are a sub-agent: list the plans."  ["Agent"]
1796688008000  opencode.demo-box/ses_run  "Reply with exactly: OK\n"  [{"Program": "opencode run"}]
1796688009000  opencode.demo-box/ses_tmp  "say hello\n"  ["Unknown"]
1796688013000  opencode.demo-box/ses_spun  "Sand the deck, then report back."  ["Agent"]
1796688011000  opencode.demo-box/ses_fork  "Try the fork with oak."
1796688014000  opencode.demo-box/ses_spun  "Use 120 grit."'
first=$(said)
echo "$first"
if [ "$first" = "$(sort <<<"$expected")" ]; then echo "exactly as expected: $(wc -l <<<"$first") facts"; else
  echo "NOT AS EXPECTED; expected:" >&2; sort <<<"$expected" >&2; exit 1; fi
grep -h '^transcripts:' "$at"/state/harness/limbs/*/log | tail -2

echo
echo "== The sources, byte for byte as they were, and nothing written beside the database"
if [ "$(sources)" = "$before" ]; then echo "unchanged: $(echo "$before" | wc -l) files"; else echo "CHANGED" >&2; exit 1; fi
ls "$opencode"

echo
echo "== The brain and its limb restarted: no fact added"
drive down >/dev/null
up
sleep 8
until_view '.sayings == 18' '{sayings}'
same

echo
echo "== OpenCode rewrites his message after the turn, as it does a minute later: no fact added"
python3 - "$opencode/opencode.db" <<'EOF'
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
at = 1796688000000 + 1000
data = {"role": "user", "time": {"created": at}, "agent": "build", "summary": {"diffs": []}}
db.execute("UPDATE message SET data = ?, time_updated = ? WHERE id = 'msg_01'", (json.dumps(data), at + 60000))
db.execute("UPDATE session_message SET data = json_set(data, '$.metadata', json('{}')), time_updated = ? WHERE id = 'msg_01'", (at + 60000,))
db.commit()
EOF
sleep 8
same

echo
echo "== A message appended to the OpenCode session while it runs: one added"
python3 - "$opencode/opencode.db" <<'EOF'
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
at = 1796688000000 + 17000
data = {"time": {"created": at}, "text": "Order the cedar.", "files": [], "agents": []}
db.execute("INSERT INTO session_message VALUES ('msg_17', 'ses_boat', 'user', ?, ?, ?, ?)", (at, at, json.dumps(data), at))
db.commit()
EOF
until_view '.sayings == 19' '{sayings}'
diff <(echo "$first") <(said) | grep '^>' || true

echo
echo "== B deleted from the mirror: its saying stays"
rm "$mirror/current/-home-sam-widgets/$sid_b.jsonl"
sleep 6
until_view '.sayings == 19' '{sayings}'
