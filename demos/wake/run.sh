#!/usr/bin/env bash
# An agent is woken after its turn has ended by a program it left waiting.
# A scripted chat starts one in the background that waits 15 s and then
# reads a file, and ends its turn on Max. The brain goes down before the
# wait is over and comes back after it: the program carries on, and what it
# returns wakes the chat, once. Then, in one turn, the chat waits 3 s for a
# command that takes longer, stops it, and is refused a time with no
# offset. Free (scripted model), about 1 min; it leaves the brain up:
# `node dev/drive.mjs down --brain wake`.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain wake "${@:2}"; }
at() { TZ=Pacific/Auckland date '+%T %Z'; }
woken() { drive log "$chat" --full | grep -c '^harness: .*Your background call `kettle`' || true; }
drive down --wipe >/dev/null
drive up
dir=$PWD/.drive.ignore/wake/dir
mkdir -p "$dir"
echo cold > "$dir/kettle"

echo "== $(at) the chat leaves a program waiting 15 s, and ends its turn on Max"
chat=$(drive chat chat "$dir" "tool run $(jq -nc '{background: "kettle", program: "await wait({ after: \"15s\" }); return `Kettle: ${await read({ path: \"kettle\" })}`", summary: "look at the kettle in 15 s"}')
say I will look at the kettle in 15 s.")
drive settle "$chat" >/dev/null
drive log "$chat" | tail -3
drive down >/dev/null
echo hot > "$dir/kettle"
echo "== $(at) the brain is down; it stays down past the program's wait"
sleep 20
drive up
until [ "$(woken)" -ge 1 ]; do sleep 1; done
drive settle "$chat" >/dev/null
echo "== $(at) the brain is back, and the program woke the chat"
drive log "$chat" --full | sed -n '/Your background call `kettle`/,$p'

echo "== $(at) a wait with a time, and one whose time has no offset"
drive say "$chat" 'tool bash {"command": "sleep 60", "background": "slow", "summary": "something slow"}
tool wait {"on": ["slow"], "after": "3s", "summary": "wait 3 s for it"}
tool wait {"until": "2026-12-18 15:00", "summary": "wait till three"}
tool stop {"call": "slow", "summary": "stop it"}
say Stopped waiting.'
drive settle "$chat" >/dev/null
drive log "$chat" --full | grep -oE '(\[harness\] The time you gave|\[harness\] Still running|Not waiting).*'
[ "$(woken)" = 1 ] || { echo "FAIL: the program woke the chat $(woken) times" >&2; exit 1; }
