#!/usr/bin/env bash
# Max's words typed in Claude Code, imported into a test brain as sayings,
# on the test brain `words` (dev/drive.mjs). The demo writes three
# transcripts in Claude Code's format into a projects directory of its
# own, and offers its machine's limb the `transcripts` set reading them as
# the machine `demo-box`:
# - session A: two of Max's entries, one of them beside an injected
#   `<system-reminder>` block; a tool result, an assistant reply, a peer
#   message and a sidechain entry, none of them his; and a last line half
#   written, as Claude Code leaves it mid-write;
# - session B: A resumed, which replays A's records into a new file and
#   goes on with one more entry of his.
# Step by step it shows:
# - the import: three sayings, the replayed one in two places;
# - `find` and `context` in a chat: the saying with its session, entry
#   and directory, and the words in full under its `max-` label;
# - the brain and its limb restarting, so a new importer reads every file
#   again from where the record holds it: nothing added;
# - the half-written line finished and a line appended: only those added;
# - session A truncated and rewritten without its assistant reply, so its
#   watermark no longer matches and it is read from the start: nothing
#   added.
# Free: the chat runs on the scripted model. On a machine whose face
# certificate names `localhost`, run it with DRIVE_HOST=localhost.
set -euo pipefail
cd "$(dirname "$0")/.."
drive() { node dev/drive.mjs "$1" --brain words "${@:2}"; }
at=.drive.ignore/words
trap 'drive down' EXIT
drive down --wipe >/dev/null

projects=$PWD/$at/projects
rm -rf "$projects"
mkdir -p "$projects/-home-sam-widgets"
a=$projects/-home-sam-widgets/0a0a0a0a-0000-4000-8000-00000000000a.jsonl
b=$projects/-home-sam-widgets/0b0b0b0b-0000-4000-8000-00000000000b.jsonl
sid_a=0a0a0a0a-0000-4000-8000-00000000000a
sid_b=0b0b0b0b-0000-4000-8000-00000000000b

# One transcript entry, as Claude Code writes it.
entry() { # SESSION UUID TIME TYPE ORIGIN SIDECHAIN CONTENT
  jq -cn --arg s "$1" --arg u "$2" --arg t "$3" --arg type "$4" --arg o "$5" --argjson side "$6" --argjson c "$7" '
    {parentUuid: null, isSidechain: $side, userType: "external", cwd: "/home/sam/widgets",
     sessionId: $s, version: "2.0.0", type: $type, message: {role: $type, content: $c},
     uuid: $u, timestamp: $t}
    + (if $o == "" then {} else {origin: {kind: $o}} end)'
}
said_1=$(entry $sid_a a1 2026-12-08T00:02:09.000Z user human false '"The widgets release got done hours ago, can you check octo-org/widgets#12?"')
reminder='[{"type":"text","text":"<system-reminder>\nThe date is Tuesday.\n</system-reminder>"},{"type":"text","text":"Sam is sam-example on GitHub."}]'
said_2=$(entry $sid_a a2 2026-12-08T00:05:30.250Z user human false "$reminder")
tool=$(entry $sid_a a3 2026-12-08T00:05:31.000Z user "" false '[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]')
reply=$(entry $sid_a a4 2026-12-08T00:05:40.000Z assistant "" false '[{"type":"text","text":"Checked."}]')
peer=$(entry $sid_a a5 2026-12-08T00:06:00.000Z user peer false '"A message from another session."')
side=$(entry $sid_a a6 2026-12-08T00:06:10.000Z user human true '"Words to a subagent."')
said_3=$(entry $sid_a a7 2026-12-08T00:07:00.000Z user human false '"Then ship it."')
printf '%s\n' "$said_1" "$said_2" "$tool" "$reply" "$peer" "$side" >"$a"
half=$((${#said_3} / 2))
printf '%s' "${said_3:0:half}" >>"$a"
said_4=$(entry $sid_b b1 2026-12-08T01:00:00.000Z user human false '"Carry on from where we were."')
printf '%s\n' "$said_1" "$said_2" "$said_4" >"$b"

cargo build -q --release -p harness-limb-machine
offer=$(jq -cn --arg p "$projects" '{projects: $p, machine: "demo-box"}')
up() { drive up scripted --offer "transcripts=$offer" >/dev/null; }
up

view() {
  local port
  port=$(cat "$at/port")
  curl -sk "https://127.0.0.1:$port/view" | jq -c '.rows.harness.Harness.outside | {sayings, tails: [.tails[] | {log, upto}], refused}'
}
until_view() {
  for _ in $(seq 150); do
    if view | jq -e "$1" >/dev/null 2>&1; then
      view
      return
    fi
    sleep 0.2
  done
  echo "timed out waiting for: $1" >&2
  view >&2
  exit 1
}
# What the importer said, since this was last asked, of each pass that
# read words or took long.
told=0
imported() {
  local lines
  lines=$(grep -h '^transcripts:' "$at"/state/harness/limbs/*/log || true)
  local new
  new=$(echo "$lines" | tail -n +$((told + 1)))
  told=$(echo "$lines" | grep -c . || true)
  echo "${new:-the importer read no new words}"
}

echo "== The first import: three sayings, two logs, the half-written line left"
until_view '.sayings == 3 and (.tails | length) == 2'
imported

echo
echo "== find, then context at the label it shows, in a chat on the scripted model"
mkdir -p "$at/work"
chat=$(drive chat chat "$at/work" 'tool find {"words": "release got done"}')
drive settle "$chat" >/dev/null
found=$(drive log "$chat" --full)
# The tool result whose first line holds $1, as the agent was given it.
result() { awk -v m="$1" 'index($0, m) {p = 1} /^  ←/ {p = 0} p' | sed 's/^    //; s/^toolu_[a-z_0-9]*: //'; }
echo "$found" | result 'Where "release got done" was said'
label=$(echo "$found" | grep -o -m1 'max-[0-9a-f]\{8\}`) in claude-code' | cut -c1-12)
drive say "$chat" "tool context {\"at\": \"$label\"}" >/dev/null
drive settle "$chat" >/dev/null
echo
drive log "$chat" --full | result "Max wrote this in claude-code"

echo
echo "== The brain and its limb restart: a new importer reads every file again from the record"
before=$(view)
drive down >/dev/null
up
sleep 6
until_view '.sayings == 5' >/dev/null # the chat's two messages are sayings too
imported
after=$(view)
[ "$before" = "$after" ] && echo "unchanged: $after"

echo
echo "== The half-written line is finished, and one more line appended"
printf '%s\n' "${said_3:half}" >>"$a"
entry $sid_a a8 2026-12-08T00:08:00.000Z user human false '"And tag it 1.4."' >>"$a"
until_view '.sayings == 7'
imported

echo
echo "== Session A truncated and rewritten without its assistant reply: read from the start"
grep -v '"type":"assistant"' "$a" >"$a.new"
cat "$a.new" >"$a"
rm "$a.new"
sleep 6
until_view '.sayings == 7' >/dev/null
imported
view
