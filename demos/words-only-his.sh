#!/usr/bin/env bash
# Only Max's words are his: every send in a store is recorded, and which
# are his is a view over the record that a later word of his corrects.
# On the test brain `words-his` (dev/drive.mjs), as the machine `demo-box`,
# it writes one OpenCode database, every session in it made up:
# - ses_boat, his: a message he typed; a slash command, expanded from his
#   template, with his argument; one with none; and a command expanded
#   from a template he no longer has, whose first lines also begin a
#   message in ses_dock and in ses_yard; and one whose row is torn, which
#   no reader can take;
# - ses_fork1, ses_fork2, ses_fork3, forks of ses_boat: each a copy of his
#   first message, and one he typed in it;
# - ses_spare, holding only a copy of a message whose session is gone;
# - ses_run1, ses_run2, ses_run3, each started by `opencode run` with the
#   same prompt; ses_sub, a sub-agent's;
# - ses_hi1, ses_hi2: each opened by "hi", and a message after it;
#   ses_hi1fork, a fork of ses_hi1;
# - in a second database, a test's copy of ses_dock's first message
#   under /tmp, which OpenCode gives no mark of a copy.
# It shows, each step checked against the brain's `/view` and `/words`:
# - every send recorded, with whose its store says it is; his sayings,
#   and each send held out of them listed with why;
# - a third session opened by "hi": the two earlier "hi"s move out of his
#   words, listed as his before and naming ses_hi3; what follows each
#   "hi" stays his;
# - Max saying, from a tab, that the "hi" of ses_hi1 was his, that ses_hi2
#   was an agent's, and that the send after its "hi" was his after all;
# - a fourth "hi" session leaves his word as it was; so does a restart;
# - the torn message listed by its session and id from the start, and
#   still after the importer restarts and reads a later message in its
#   session.
# It fails if any rule of the view is taken out: the copies' (the forks'
# copies would make his first message open four sessions), the opening
# send's, the head's, the store's word over the record's, a send judged
# at its originals (the fork's "hi" would keep ses_hi1's his), his if he
# is at any of them (the test's copy would make the dock lines not
# known), Max's word, his word on a send over his word on its session,
# the session that moved a send out, and the torn entry carried over a
# restart.
# Free: no model. On a machine whose face certificate names `localhost`,
# run it with DRIVE_HOST=localhost.
set -euo pipefail
cd "$(dirname "$0")/.."
export LC_ALL=C
drive() { node dev/drive.mjs "$1" --brain words-his "${@:2}"; }
at=.drive.ignore/words-his
# The limb outlives its brain's restart: `stop` ends both.
stop() { drive down >/dev/null; for pid in $(fuser "$at"/state/harness/limbs/*/lock 2>/dev/null); do kill "$pid"; done; }
trap stop EXIT
drive down --wipe >/dev/null
cargo build -q -p harness-limb-machine

root=$PWD/$at/stores
rm -rf "$root"
opencode=$root/opencode
commands=$root/commands
mkdir -p "$opencode" "$commands"
printf -- '---\ndescription: Explain something\n---\nLoad the `explaining` skill, then explain: $ARGUMENTS\n' >"$commands/explain.md"
printf -- '---\ndescription: Tidy up\n---\nTidy the workspace.\n' >"$commands/tidy.md"

python3 - "$opencode/opencode.db" <<'EOF'
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
db.executescript("""
CREATE TABLE session (id text PRIMARY KEY, parent_id text, directory text NOT NULL, permission text, time_created integer NOT NULL);
CREATE TABLE message (id text PRIMARY KEY, session_id text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
CREATE TABLE part (id text PRIMARY KEY, message_id text NOT NULL, session_id text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
""")
t = 1796688000000  # 2026-12-08T00:00:00Z
run = json.dumps([{"permission": "question", "pattern": "*", "action": "deny"}])
def session(id, created, parent=None, permission=None):
    db.execute("INSERT INTO session VALUES (?, ?, '/home/sam/boat', ?, ?)", (id, parent, permission, created))
n = 0
def message(session, at, text, id=None):
    global n
    n += 1
    id = id or f"msg_{n:02}"
    data = {"role": "user", "time": {"created": at}}
    db.execute("INSERT INTO message VALUES (?, ?, ?, ?, ?)", (id, session, at, at, json.dumps(data)))
    db.execute("INSERT INTO part VALUES (?, ?, ?, ?, ?, ?)", (f"prt_{id}", id, session, at, at, json.dumps({"type": "text", "text": text})))
review = ("You are reviewing a pull request. Read its diff, list what could break, "
          "and say whether it is safe to merge. Be brief, and concrete about each risk.\n\n")
session("ses_boat", t)
message("ses_boat", t + 1000, "The hull should be cedar strip.")
message("ses_boat", t + 2000, "Load the `explaining` skill, then explain: the keel")
message("ses_boat", t + 3000, "Tidy the workspace.")
message("ses_boat", t + 4000, review + "PR 12")
db.execute("INSERT INTO message VALUES ('msg_torn', 'ses_boat', ?, ?, ?)", (t + 4500, t + 4500, '{"role": "user", "ti'))
session("ses_dock", t + 5000)
message("ses_dock", t + 5000, "Fit the dock lines.")
message("ses_dock", t + 6000, review + "PR 13")
session("ses_yard", t + 7000)
message("ses_yard", t + 7000, "Book the yard for March.")
message("ses_yard", t + 8000, review + "PR 14")
for i, wood in enumerate(["oak", "pine", "ash"]):
    session(f"ses_fork{i + 1}", t + 9000 + i * 100)
    message(f"ses_fork{i + 1}", t + 1000, "The hull should be cedar strip.")
    message(f"ses_fork{i + 1}", t + 10000 + i * 100, f"Try the fork with {wood}.")
session("ses_spare", t + 11000)
message("ses_spare", t - 5000, "The mast is spruce.")
for i in range(3):
    session(f"ses_run{i + 1}", t + 12000 + i * 100, permission=run)
    message(f"ses_run{i + 1}", t + 12000 + i * 100, "Reply with exactly: OK")
session("ses_sub", t + 13000, parent="ses_boat")
message("ses_sub", t + 13000, "You are a sub-agent: list the plans.")
def hi(i, then):
    session(f"ses_hi{i}", t + 20000 + i * 1000)
    message(f"ses_hi{i}", t + 20000 + i * 1000, "hi", f"msg_hi{i}")
    message(f"ses_hi{i}", t + 20500 + i * 1000, then, f"msg_hi{i}_then")
hi(1, "Rename the boat to Gull.")
hi(2, "What does the mast weigh?")
session("ses_hi1fork", t + 21400)
message("ses_hi1fork", t + 21000, "hi")
message("ses_hi1fork", t + 21600, "Fork of hi1.")
db.commit()
EOF

# A test's copy of ses_dock's first message, under /tmp, in another
# database of the same store: a second place of that send, not known.
python3 - "$opencode/opencode-test.db" <<'EOF'
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
db.executescript("""
CREATE TABLE session (id text PRIMARY KEY, parent_id text, directory text NOT NULL, permission text, time_created integer NOT NULL);
CREATE TABLE message (id text PRIMARY KEY, session_id text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
CREATE TABLE part (id text PRIMARY KEY, message_id text NOT NULL, session_id text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
""")
t = 1796688000000 + 5000
db.execute("INSERT INTO session VALUES ('ses_a_test', NULL, '/tmp/test-run', NULL, ?)", (t,))
db.execute("INSERT INTO message VALUES ('msg_test', 'ses_a_test', ?, ?, ?)", (t, t, json.dumps({"role": "user", "time": {"created": t}})))
db.execute("INSERT INTO part VALUES ('prt_test', 'msg_test', 'ses_a_test', ?, ?, ?)", (t, t, json.dumps({"type": "text", "text": "Fit the dock lines."})))
db.commit()
EOF

offer=$(jq -cn --arg o "$opencode" --arg c "$commands" '{opencode: [$o], commands: [$c], machine: "demo-box"}')
up() { drive up scripted --offer "transcripts=$offer" >/dev/null; }
up

view() {
  curl -sk "https://127.0.0.1:$(cat "$at/port")/view" | jq -c '.rows.harness.Harness.outside | {sayings, whose: .whose["opencode.demo-box"]}'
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
# Every send in the record, with whose its store says it is.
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
            whose = said.get("whose", {}).get("who", "Max")
            copy = " (copy)" if said["place"].get("copy") else ""
            facts.append(f'{said["place"]["thing"]["name"]:<9} {json.dumps(whose):<26} {json.dumps(words.decode()[:60])}{copy}')
print("\n".join(sorted(facts)))
EOF
}
expect() { # WHAT JQ
  local out
  out=$(until_view "$2")
  echo "$out"
  echo "$out" | jq -e "$2" >/dev/null || { echo "NOT AS EXPECTED: $1" >&2; exit 1; }
}

# Each send held out of his words, as `/words` lists it.
held() {
  curl -sk "https://127.0.0.1:$(cat "$at/port")/words" |
    jq -r '.held[] | [.places[0].thing.name, (.whose.who | tostring), (.words[:28] | tojson), (if .was_his then "his until \(.because | sub(".*session:"; ""))" else "" end), .whose.evidence] | @tsv'
}
expect_held() { # WHAT JQ over /words
  local out
  out=$(curl -sk "https://127.0.0.1:$(cat "$at/port")/words")
  echo "$out" | jq -e "$2" >/dev/null || { echo "NOT AS EXPECTED: $1" >&2; echo "$out" | jq -c . >&2; exit 1; }
}
# Another session opened by "hi", appended to the database as OpenCode
# would.
hi() { # N THEN
  python3 - "$opencode/opencode.db" "$1" "$2" <<'EOF'
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
i, then = int(sys.argv[2]), sys.argv[3]
t = 1796688000000 + 20000 + i * 1000
db.execute("INSERT INTO session VALUES (?, NULL, '/home/sam/boat', NULL, ?)", (f"ses_hi{i}", t))
for id, at, text in [(f"msg_hi{i}", t, "hi"), (f"msg_hi{i}_then", t + 500, then)]:
    db.execute("INSERT INTO message VALUES (?, ?, ?, ?, ?)", (id, f"ses_hi{i}", at, at, json.dumps({"role": "user", "time": {"created": at}})))
    db.execute("INSERT INTO part VALUES (?, ?, ?, ?, ?, ?)", (f"prt_{id}", id, f"ses_hi{i}", at, at, json.dumps({"type": "text", "text": text})))
db.commit()
EOF
}
act() { target/release/examples/act "$(cat "$at/port")" "$@"; }
session() { echo "opencode.demo-box/session:$1"; }

echo "== Every send recorded, with whose its store says it is"
until_view '.whose | add == 20' >/dev/null
said
echo
echo "== His sayings, and what is held out of them"
# His: the hull (typed in ses_boat; the forks' are copies, which open no
# session), the keel (his argument, cut out of the template), the oak,
# the pine, the ash, the dock lines (his in ses_dock, though not known in
# the test's copy), the yard, the spruce (its original gone, its copy
# kept), both "hi"s and what follows them, and the fork of ses_hi1's own. Held out: the
# three review templates (their head begins sends in three sessions), the
# three runs' prompts (the store says a program's, though their words
# open three sessions), the sub-agent's. The bare template is not
# recorded at all.
expect "his sayings and the rest by whose" \
  '.sayings == 13 and .whose == {"Max": 13, "Program": 3, "Agent": 1, "Unknown": 3}'
held
expect_held "the torn message listed, not dropped" \
  '[.unreadable[] | [.session, .entry, .why]] == [["opencode.demo-box/session:ses_boat", "msg_torn", "not an entry"]]'
expect_held "each held send listed with why" \
  '[.held[] | .whose.who | tostring] | sort == (["Agent"] + [range(3) | "{\"Program\":\"opencode run\"}"] + [range(3) | "Unknown"] | sort)'

echo
echo "== A third session opened by \"hi\""
hi 3 "Sail at nine."
expect "the three \"hi\"s held out, what follows each his" \
  '.sayings == 12 and .whose == {"Max": 12, "Program": 3, "Agent": 1, "Unknown": 6}'
held
expect_held "the two earlier \"hi\"s were his until ses_hi3" \
  '[.held[] | select(.words == "hi") | [.was_his, .because]] | sort == [[false, null], [true, "opencode.demo-box/session:ses_hi3"], [true, "opencode.demo-box/session:ses_hi3"]]'

echo
echo "== Max says, from a tab: the \"hi\" of ses_hi1 was his"
# As his tab states it (the `act` example, a tab with no browser), with
# the session and entry `/words` gives.
act attribute "$(session ses_hi1)" msg_hi1 max
expect "that \"hi\" is his" \
  '.sayings == 13 and .whose == {"Max": 13, "Program": 3, "Agent": 1, "Unknown": 5}'
echo "== ses_hi2 was an agent's, but the send after its \"hi\" was his"
act attribute "$(session ses_hi2)" agent
expect "both of ses_hi2's sends are the agent's" \
  '.sayings == 12 and .whose == {"Max": 12, "Program": 3, "Agent": 3, "Unknown": 4}'
act attribute "$(session ses_hi2)" msg_hi2_then max
expect "his word on the send wins over his word on its session" \
  '.sayings == 13 and .whose == {"Max": 13, "Program": 3, "Agent": 2, "Unknown": 4}'

echo
echo "== A fourth session opened by \"hi\": his word stands"
hi 4 "Stow the sails."
expect "the new \"hi\" held out, his word on ses_hi1's kept" \
  '.sayings == 14 and .whose == {"Max": 14, "Program": 3, "Agent": 2, "Unknown": 5}'
held

echo
echo "== The brain restarted: the same"
drive down >/dev/null
up
expect "the same after a restart" \
  '.sayings == 14 and .whose == {"Max": 14, "Program": 3, "Agent": 2, "Unknown": 5}'
expect_held "and the same held list" \
  '[.held[] | select(.words == "hi") | [.was_his, .because]] | sort == [[false, null], [false, null], [true, "opencode.demo-box/session:ses_hi3"]]'

echo
echo "== The importer restarted, and another message in ses_boat: the torn one still listed"
# The importer starts again knowing only what the record holds.
stop
up
python3 - "$opencode/opencode.db" <<'EOF'
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
at = 1796688000000 + 30000
db.execute("INSERT INTO message VALUES ('msg_varnish', 'ses_boat', ?, ?, ?)", (at, at, json.dumps({"role": "user", "time": {"created": at}})))
db.execute("INSERT INTO part VALUES ('prt_varnish', 'msg_varnish', 'ses_boat', ?, ?, ?)", (at, at, json.dumps({"type": "text", "text": "Varnish the hull."})))
db.commit()
EOF
expect "his new message taken" \
  '.sayings == 15 and .whose == {"Max": 15, "Program": 3, "Agent": 2, "Unknown": 5}'
expect_held "the torn message still listed" \
  '[.unreadable[] | [.session, .entry, .why]] == [["opencode.demo-box/session:ses_boat", "msg_torn", "not an entry"]]'
curl -sk "https://127.0.0.1:$(cat "$at/port")/words" | jq -c '.unreadable[]'
