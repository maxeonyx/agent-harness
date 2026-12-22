#!/usr/bin/env bash
# The agent that starts an agent sets its effort. A scripted orchestrator
# (medium) spawns a fork at `low`, a fork with no effort, and a fresh
# designer (a role at xhigh) at `low`, then opens a chat for Max with a
# designer at `low`. For each started agent it prints the effort its row
# shows (what Max's tab offers to retune) and the effort in the params of
# its first request, read from the brain's database: `low` where it was
# asked for, the orchestrator's `medium` for the plain fork. Scripted: no
# model call.
set -euo pipefail
cd "$(dirname "$0")/../.."
b=spawn-effort
node dev/drive.mjs down --brain $b --wipe
node dev/drive.mjs up --brain $b
dir=$PWD/.drive.ignore/$b/dir
db=.drive.ignore/$b/brain.sqlite
mkdir -p "$dir"
port=$(cat .drive.ignore/$b/port)
view() { curl -s "http://127.0.0.1:$port/view"; }
id() { view | jq -r --arg n "$1" '.rows | to_entries[] | select(.value.Task.name? == $n) | .value.Task.id'; }
script='tool spawn {"fork":[{"name":"quick","mandate":"say Done quickly.","effort":"low"},{"name":"plain","mandate":"say Done."}],"start":{"designer":[{"name":"cheap","mandate":"say Designed cheaply.","effort":"low"}]}}
tool spawn {"chat":{"name":"talk","role":"designer","mandate":"say Hello Max.","effort":"low"}}
say Started them.'
chat=$(node dev/drive.mjs chat --brain $b orchestrator "$dir" "$script")
node dev/drive.mjs settle --brain $b "$chat" >/dev/null
node dev/drive.mjs log --brain $b "$chat"
echo
echo "== each agent: its role's effort, the effort its row shows, and its first request's"
for n in quick plain cheap talk; do
  t=$(id $n)
  node dev/drive.mjs settle --brain $b "$t" >/dev/null
  row=$(view | jq -r --arg t "$t" '.rows as $r | $r["task:"+$t].Task as $k
    | "\($k.role) (role: \($r.harness.Harness.roles[] | select(.name == $k.role) | .effort)), its row: \($k.tuning.effort)"')
  params=$(sqlite3 -readonly "$db" "SELECT record FROM record WHERE record LIKE '%\"Sent\"%' ORDER BY clock" |
    jq -r --arg t "$t" '.what.Said.facts[].ModelCall?[1].Sent? | select(.task? == $t) | .params' | head -1)
  effort=$(sqlite3 -readonly "$db" "SELECT cast(bytes AS text) FROM value WHERE hex(id) = upper('$params')" | jq -r .output_config.effort)
  echo "$n: $row; first request: $effort"
done
node dev/drive.mjs down --brain $b >/dev/null
