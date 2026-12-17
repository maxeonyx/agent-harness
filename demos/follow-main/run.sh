#!/usr/bin/env bash
# A throwaway long-lived brain following green main (docs/dev-loop.md 3.1).
#
#   demos/follow-main/run.sh [FROM]   (FROM default: main's commit before its newest)
#
# Starts the brain follow-demo on port 4392, on the scripted model, on the
# build of FROM, then installs its follower with
# `dev/serve follow-demo 4392 --follow CHAT`, CHAT a chat made in it to be
# the holder. Watch:
# - the follower relaunch it onto main's newest commit, once that
#   commit's check on main has passed, with no one acting (ticks before
#   that say they wait for CI, or for the hourly limit): the
#   follower's journal, then the deploy line in deploys.jsonl, each stage
#   with its start, end and seconds;
# - the next tick say it already runs main, and wait.
# FROM's build is taken from ~/.local/share/agent-harness/builds/ when
# installed there; otherwise it is built in a scratch clone (minutes), and
# the relaunch builds main the same way unless main is installed. Ctrl-C,
# or the end, retires the brain, its follower and their state.
set -euo pipefail

repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
cd "$repo"
name=follow-demo port=4392
home=${XDG_DATA_HOME:-$HOME/.local/share}/agent-harness
data=$home/$name
state=${XDG_STATE_HOME:-$HOME/.local/state}/agent-harness/$name
units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
scratch=$repo/demos/follow-main/.scratch.ignore

git fetch -q origin main
from=$(git rev-parse --short=12 "${1:-origin/main^1}")
[[ -z $(ss -Hltn "sport = :$port") ]] || { echo "something already listens on port $port" >&2; exit 1; }
[[ ! -e $data ]] || { echo "$data exists: a run before didn't clean up; retire $name first" >&2; exit 1; }

retire() {
    systemctl --user disable --now "harness-$name-follow.timer" 2>/dev/null || true
    systemctl --user stop "harness-$name-follow.service" 2>/dev/null || true
    systemctl --user disable --now "harness-$name.service" 2>/dev/null || true
    rm -f "$units/harness-$name-follow.timer" "$units/harness-$name-follow.service" "$units/harness-$name.service"
    systemctl --user daemon-reload
    rm -rf "$data" "$state" "$scratch"
    echo "retired $name"
}
trap retire EXIT
trap "exit 1" INT TERM
since=$(date "+%F %T")

echo "== starting $name on $from"
if [[ -d $home/builds/$from ]]; then
    build=$home/builds/$from
    mkdir -p "$data"
    ln -sfn "$build" "$data/build"
    "$build/bin/harness-limb" start "harness-$name.service" "$build/bin/harness-brain" \
        --db "$data/brain.sqlite" --port "$port" --roles "$build/roles" \
        --model scripted --login "$data/brain.sqlite"
else
    git clone -q "$repo" "$scratch"
    git -C "$scratch" checkout -q --detach "$from"
    mkdir -p "$data"
    "$scratch/dev/serve" "$name" "$port" --model scripted --login "$data/brain.sqlite"
fi
for _ in $(seq 60); do
    running=$(curl -s --max-time 2 "http://127.0.0.1:$port/view" | jq -r .rows.harness.Harness.source 2>/dev/null) || true
    [[ $running == "$from" ]] && break
    sleep 1
done
echo "$name runs $running at http://localhost:$port/"

mkdir -p "$data/holder"
chat=$("$data/build/bin/act" "$port" chat orchestrator "$data/holder" "You hold the deploy loop of $name." 2>/dev/null | awk '/^chat / { print $2 }')
echo "== installing the follower, waking $chat"
dev/serve "$name" "$port" --follow "$chat"

echo "== waiting for it to deploy or hold (each tick says what it saw)"
until [[ -s $state/deploys.jsonl ]]; do sleep 5; done
until journalctl --user -u "harness-$name-follow" --since "$since" -o cat -q | tail -n 1 | grep -qE '^(Finished|Failed) '; do sleep 2; done
journalctl --user -u "harness-$name-follow" --since "$since" -t follow -o short-iso --no-pager -q
echo "== deploys.jsonl"
jq . "$state/deploys.jsonl"
echo "== $name now runs $(curl -s --max-time 2 "http://127.0.0.1:$port/view" | jq -r .rows.harness.Harness.source); main is at $(git rev-parse --short=12 origin/main)"

echo "== a second tick"
systemctl --user start "harness-$name-follow.service"
journalctl --user -u "harness-$name-follow" -t follow -o cat --no-pager -q | tail -n 1
