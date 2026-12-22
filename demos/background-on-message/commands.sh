#!/usr/bin/env bash
# What runs in the background doesn't hold up an agent's next calls. A
# scripted agent asks for three things in one response: a 20 s command,
# another command, and a program. Max writes 2 s in, and once they have moved
# to the background the agent runs one more command. That one ends at once,
# while the three still run in the order they were written. Then the agent
# starts a 10 s command in the background itself, and the call after it ends
# at once too. Free (scripted model), about 45 s; it leaves the brain up:
# `node dev/drive.mjs down --brain commands`.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain commands "${@:2}"; }
drive down --wipe >/dev/null
drive up
repo=$PWD/.drive.ignore/commands/repo
demos/brain/scratch.sh "$repo" >/dev/null
touch "$repo/order"
note() { echo "echo \$(TZ=Pacific/Auckland date +%T) $1 >> order"; }
ended() { until [ "$(wc -l < "$repo/order")" -ge "$1" ]; do sleep 1; done; }
chat=$(drive chat engineer "$repo" "tool bash {\"command\": \"sleep 20; $(note 'first of three')\"} tool bash {\"command\": \"$(note 'second of three')\"} tool run {\"program\": \"await bash({ command: '$(note 'third of three')' })\"}
say All three ran.")
sleep 2
drive say "$chat" "tool bash {\"command\": \"$(note 'after Max wrote')\"}
say That one ran."
ended 4
drive settle "$chat" >/dev/null
drive say "$chat" "tool bash {\"command\": \"sleep 10; $(note 'its own in the background')\", \"background\": \"slow\"} tool bash {\"command\": \"$(note 'after its own')\"}
say Started."
ended 6
cat "$repo/order"
[ "$(cut -d' ' -f2- "$repo/order")" = "after Max wrote
first of three
second of three
third of three
after its own
its own in the background" ] || { echo "FAIL: they ran in the wrong order" >&2; exit 1; }
