#!/usr/bin/env bash
# Only Max's words are his: every send in a store is recorded, and which
# are his is a view over the record that a later word of his corrects.
# On the test brain `words-his` (dev/drive.mjs), as the machine `demo-box`,
# it writes one OpenCode database, every session in it made up:
# - ses_boat, his: a message he typed; a slash command, expanded from his
#   template, with his argument; one with none; and a command expanded
#   from a template he no longer has, whose first lines also begin a
#   message in ses_dock and in ses_yard;
# - ses_fork, a fork of ses_boat: a copy of his first message, and one he
#   typed in it;
# - ses_run, started by `opencode run`; ses_sub, a sub-agent's;
# - ses_hi1, ses_hi2, ses_hi3: each opened by "hi", as a program opens the
#   sessions it starts, and each with a message after it.
# It shows:
# - the record holds every send, with whose its store says it is, and
#   which are his: his sayings only, the rest held out by whose;
# - Max saying, from a tab, that ses_hi1 was him: its two sends move
#   into his sayings, with nothing read again;
# - the same after the brain restarts.
# Free: no model. On a machine whose face certificate names `localhost`,
# run it with DRIVE_HOST=localhost.
set -euo pipefail
cd "$(dirname "$0")/.."
export LC_ALL=C
drive() { node dev/drive.mjs "$1" --brain words-his "${@:2}"; }
at=.drive.ignore/words-his
trap 'drive down' EXIT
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
def message(session, at, text):
    global n
    n += 1
    id = f"msg_{n:02}"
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
session("ses_dock", t + 5000)
message("ses_dock", t + 5000, "Fit the dock lines.")
message("ses_dock", t + 6000, review + "PR 13")
session("ses_yard", t + 7000)
message("ses_yard", t + 7000, "Book the yard for March.")
message("ses_yard", t + 8000, review + "PR 14")
session("ses_fork", t + 9000)
message("ses_fork", t + 1000, "The hull should be cedar strip.")
message("ses_fork", t + 10000, "Try the fork with oak.")
session("ses_run", t + 11000, permission=run)
message("ses_run", t + 11000, "Reply with exactly: OK")
session("ses_sub", t + 12000, parent="ses_boat")
message("ses_sub", t + 12000, "You are a sub-agent: list the plans.")
for i, then in enumerate(["Rename the boat to Gull.", "What does the mast weigh?", "Sail at nine."]):
    session(f"ses_hi{i + 1}", t + 20000 + i * 1000)
    message(f"ses_hi{i + 1}", t + 20000 + i * 1000, "hi")
    message(f"ses_hi{i + 1}", t + 20500 + i * 1000, then)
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

echo "== Every send recorded, with whose its store says it is"
until_view '.whose | add == 16' >/dev/null
said
echo
echo "== His sayings, and what is held out of them"
# His: the hull (typed in ses_boat, copied into ses_fork), the keel (his
# argument, cut out of the template), the oak, the dock lines, the yard.
# Held out: the run's prompt, the sub-agent's, the three review templates
# (their head begins sends in three sessions), and the six sends of the
# three sessions "hi" opens. The bare template is not recorded at all.
expect "his sayings and the rest by whose" \
  '.sayings == 5 and .whose == {"Max": 5, "Program": 1, "Agent": 1, "Unknown": 9}'

echo
echo "== Max says, from a tab, that ses_hi1 was him"
# As his tab states it (the `act` example, a tab with no browser).
target/release/examples/act "$(cat "$at/port")" attribute opencode.demo-box/session:ses_hi1 max
expect "ses_hi1's two sends are his" \
  '.sayings == 7 and .whose == {"Max": 7, "Program": 1, "Agent": 1, "Unknown": 7}'

echo
echo "== The brain restarted: the same"
drive down >/dev/null
up
expect "the same after a restart" \
  '.sayings == 7 and .whose == {"Max": 7, "Program": 1, "Agent": 1, "Unknown": 7}'
