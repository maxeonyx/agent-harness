#!/usr/bin/env bash
# A background call's result reaches its agent exactly once, whatever the
# order of its settling and the agent's `wait`. Three scripted chats each
# start a quick `echo` in the background. In the first two, the next
# response streams slowly enough (about 2.5 s) for the echo to settle before that
# response's `wait` is made: a `wait` naming nothing, then one naming the
# call, each returns the echo's result at once, and the chat says its last
# line with no word from Max. The third ends its turn instead, and the
# result comes to it as a message that starts a new turn. Each chat's log
# holds the echo's output once. Fails if a chat isn't answered within 20 s
# or a result is missing or doubled. Free (scripted model), about 30 s
# (more when it builds); it leaves the brain up:
# `node dev/drive.mjs down --brain wait-landed`.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain wait-landed "${@:2}"; }
at() { TZ=Pacific/Auckland date +%T; }
drive down --wipe >/dev/null
drive up
repo=$PWD/.drive.ignore/wait-landed/repo
demos/brain/scratch.sh "$repo" >/dev/null
log=.drive.ignore/wait-landed/brain.log
failed=0

# run NAME WHERE SCRIPT: start a chat on SCRIPT, give it 20 s to reach its
# last line, and check the echo's output reached it once, in WHERE: the
# result of its `wait`, or a message from the harness.
run() {
  local name=$1 where=$2 script=$3 chat seen
  chat=$(drive chat engineer "$repo" "$script")
  echo "== $(at) $name: chat $chat"
  for _ in $(seq 20); do
    drive log "$chat" --full | grep -qE "^agent: (\(scripted\) )?the end of $name" && break
    sleep 1
  done
  drive log "$chat" --full | tail -14
  # Where the harness gave it, not the scripted model's echo of that: in a
  # tool's result (`wait`) or in a message (`harness`).
  seen=$(drive log "$chat" --full | awk -v n="42 from $name" '
    /^[a-z]+: / { who = $1 } /^  → / { tool = $2 } /^  ← / { who = tool }
    who != "agent:" && index($0, n) { sub(/:$/, "", who); print who }' | sort | uniq -c | xargs)
  if ! drive log "$chat" --full | grep -qE "^agent: (\(scripted\) )?the end of $name"; then
    echo "!! $name: no last line within 20 s: its result never reached it"
    failed=1
  elif [ "$seen" != "1 $where" ]; then
    echo "!! $name: the echo's output reached it as (count, where) '$seen', not once, in: $where"
    failed=1
  else
    echo "ok $name: the result reached it once, in: $where"
  fi
}

# The echo prints 42, which no script says, so its output is counted alone.
quick() { printf '{"name": "quick", "tool": "bash", "input": {"command": "echo $((6*7)) from %s"}}' "$1"; }
run waits-on-all wait "tool background $(quick waits-on-all)
slow 400 tool wait {}
say the end of waits-on-all"
run waits-on-name wait "tool background $(quick waits-on-name)
slow 400 tool wait {\"on\": [\"quick\"]}
say the end of waits-on-name"
run ends-turn harness "tool background $(quick ends-turn)
slow 400 say I end my turn; its result starts the next.
say the end of ends-turn"

echo "== the brain's journal of the waits"
grep -E "background|quick|wait|message from" "$log" | grep -v "request sent\|first byte" | cut -c1-200
exit $failed
