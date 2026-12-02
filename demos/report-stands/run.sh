#!/usr/bin/env bash
# A spawned agent's report reaches its spawner, even when something lands
# while the agent writes it. A scripted orchestrator spawns two forks:
# `stopper` stops its background `sleep 60` and reports, and `lander`
# reports while its background `sleep 1` lands. Each report streams
# slowly, so the stopped call's outcome, and the landed call's result,
# arrive during the turn that writes it. Both finish with their reports:
# the late outcome starts no turn whose reply would replace the report
# (on 2 Dec a browser agent's result was "my earlier report stands"), and
# it goes up to the orchestrator after the report, so nothing is dropped.
# The demo fails unless each fork's last entry, its result, is its report,
# and the orchestrator got what landed. Free (scripted model), about 30 s;
# it leaves the brain up: `node dev/drive.mjs down --brain report-stands`.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain report-stands "${@:2}"; }
at() { TZ=Pacific/Auckland date +%T; }
drive down --wipe >/dev/null
drive up
port=$(cat .drive.ignore/report-stands/port)
view() { curl -sk "https://localhost:$port/view"; }
id_of() { view | jq -r --arg n "$1" '.rows[] | .Task? // empty | select(.name == $n) | .id'; }
repo=$PWD/.drive.ignore/report-stands/repo
demos/brain/scratch.sh "$repo" >/dev/null
bg() { printf 'tool background {\\"name\\": \\"job\\", \\"tool\\": \\"bash\\", \\"input\\": {\\"command\\": \\"sleep %s\\"}, \\"summary\\": \\"job\\"}' "$1"; }
report() { printf 'slow 1500 tool compact_and_report {\\"carry\\": \\"Nothing to carry.\\", \\"report\\": \\"%s\\", \\"summary\\": \\"report\\"}' "$1"; }
stopper="$(bg 60)\ntool stop {\\\"call\\\": \\\"job\\\", \\\"summary\\\": \\\"stop job\\\"}\n$(report 'Stopper report: the result.')"
lander="$(bg 1)\n$(report 'Lander report: the result.')"
mandate="tool spawn {\"summary\": \"two forks\", \"fork\": [{\"name\": \"stopper\", \"mandate\": \"$stopper\"}, {\"name\": \"lander\", \"mandate\": \"$lander\"}]}
say Both forks have reported."
chat=$(drive chat orchestrator "$repo" "$mandate")
echo "== $(at) the orchestrator $chat spawns stopper and lander"
drive settle "$chat" >/dev/null
failed=0
for fork in stopper lander; do
  echo "== $(at) $fork's log: its report is its last entry"
  log=$(drive log "$(id_of "$fork")")
  echo "$log"
  last=$(grep '^agent:' <<<"$log" | tail -1)
  want="agent: ${fork^} report: the result."
  if [ "$last" != "$want" ]; then
    echo "FAIL: $fork's last entry is \"$last\", not its report"
    failed=1
  fi
done
echo "== $(at) what the orchestrator got"
got=$(drive log "$chat" --full | sed -n '/← ##/,$p')
echo "$got"
for fork in stopper lander; do
  if ! grep -q "landed for \`$fork\` while it wrote its report" <<<"$got"; then
    echo "FAIL: what landed for $fork did not reach the orchestrator"
    failed=1
  fi
done
[ "$failed" = 0 ] && echo "PASS: each fork's report is its result, and what landed went up with it"
echo "== the page: https://mx-hv-mj.local:$port/#$chat"
exit "$failed"
