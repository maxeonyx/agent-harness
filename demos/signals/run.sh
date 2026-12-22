#!/usr/bin/env bash
# Breakage reaches the harness's engineer, not Max. A test brain gets a page
# error (reported through /report, as a tab reports one) and a provider
# 400 (the scripted model's `error 400`, the refusal of #320). dev/signals
# reads them from the brain's log by build, marked NEW since no earlier
# build had them; then the uptime probe's 5-minute step (`signals`) starts
# the engineer, a standing task on the same brain, and tells it of each
# (dev/tell). Run again, it tells nobody: once per cause. A new cause wakes
# the same engineer on a fresh context. Max's queue holds none of it.
# Scripted: no model call.
set -euo pipefail
cd "$(dirname "$0")/../.."
brain=signals
# The 400 and the page error are this demo's own, so they don't fail it.
drive() { node dev/drive.mjs "$1" --brain $brain --allow 'thinking\.cache_control: Extra inputs|ReferenceError: st is not defined|TypeError: x is null' "${@:2}"; }
drive down --wipe
unit=harness-drive-$brain-$(printf %s "$PWD" | sha256sum | cut -c1-8).service
at=.drive.ignore/$brain
mkdir -p "$at"
# dev/signals reads a unit, as a long-lived brain is one.
systemd-run --user --quiet --collect --unit="$unit" --same-dir --setenv=PATH="$PATH" \
    ${HARNESS_BUILD:+--setenv=HARNESS_BUILD="$HARNESS_BUILD"} \
    -p StandardOutput="append:$PWD/$at/brain.log" -p StandardError="append:$PWD/$at/brain.log" \
    node dev/drive.mjs up --hold --brain $brain
until [[ -e $at/pid ]]; do
    systemctl --user -q is-active "$unit" || { tail -20 "$at/brain.log" >&2; exit 1; }
    sleep 0.5
done
port=$(cat "$at/port")
dir=$PWD/$at/dir
mkdir -p "$dir"
# Told once per cause, kept by brain: forget this one's, so each run starts
# fresh. Its engineer's clone is an empty directory, so none is made.
state=~/.local/state/agent-harness/$unit
rm -f "$state/told" "$state/engineer"
mkdir -p ~/agent-harness-workspace/ah-errors-"${unit%.service}"
trap 'rmdir ~/agent-harness-workspace/ah-errors-"${unit%.service}"' EXIT

echo "== a provider 400 and a page error"
refused=$(drive chat chat "$dir" 'error 400 messages.1.content.0.thinking.cache_control: Extra inputs are not permitted')
# The 400 fails the chat, so settle fails: that is the point.
if drive settle "$refused" --timeout 30; then echo "the 400 should have failed $refused" >&2; exit 1; fi
curl -s -X POST -o /dev/null "http://127.0.0.1:$port/report?tab=demo&doing=running%20log.js:31:7&error=ReferenceError:%20st%20is%20not%20defined"

echo
echo "== dev/signals $unit"
dev/signals "$unit"

echo
echo "== the probe's 5-minute step, twice"
UPTIME_BRAIN=$unit dev/uptime-probe signals
UPTIME_BRAIN=$unit dev/uptime-probe signals
engineer=$(cat "$state/engineer")
drive settle "$engineer"
echo
echo "== a new page error, and the step again"
curl -s -X POST -o /dev/null "http://127.0.0.1:$port/report?tab=demo&doing=running%20log.js:9:7&error=TypeError:%20x%20is%20null"
UPTIME_BRAIN=$unit dev/uptime-probe signals
drive settle "$engineer"
echo
echo "== what the engineer heard:"
drive log "$engineer" | grep -v "^state"
echo
echo "== Max's queue:"
curl -s "http://127.0.0.1:$port/view" | jq -c .rows.queue.Queue
echo
echo "end it with: node dev/drive.mjs down --brain $brain"
