#!/usr/bin/env bash
# Breakage reaches the loop's holder, not Max. A test brain gets a page
# error (reported through /report, as a tab reports one) and a provider
# 400 (the scripted model's `error 400`, the refusal of #320). dev/signals
# reads them from the brain's log by build, marked NEW since no earlier
# build had them; then the uptime probe's 5-minute step (`signals`) wakes
# the holder, a chat on the same brain, with each message and the build.
# Run again, it wakes nobody: once per signature. Scripted: no model call.
set -euo pipefail
cd "$(dirname "$0")/../.."
brain=signals
# The 400 and the page error are this demo's own, so they don't fail it.
drive() { node dev/drive.mjs "$1" --brain $brain --allow 'thinking\.cache_control: Extra inputs|ReferenceError: st is not defined' "${@:2}"; }
drive down --wipe
drive up
at=.drive.ignore/$brain
port=$(cat "$at/port")
dir=$PWD/$at/dir
mkdir -p "$dir"
unit=harness-drive-$brain-$(printf %s "$PWD" | sha256sum | cut -c1-8).service
# The probe wakes once per signature, keyed by the brain: forget this
# brain's, so each run of the demo starts fresh.
woken=~/.local/state/agent-harness/woken
[ ! -e "$woken" ] || sed -i "/^$unit /d" "$woken"

holder=$(drive chat chat "$dir" 'say I hold the loop.')
drive settle "$holder"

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
UPTIME_BRAIN=$unit UPTIME_WAKE=$holder dev/uptime-probe signals
UPTIME_BRAIN=$unit UPTIME_WAKE=$holder dev/uptime-probe signals
drive settle "$holder"
echo
echo "== what the holder heard (once):"
drive log "$holder" | grep -v "^state"
echo
echo "end it with: node dev/drive.mjs down --brain $brain"
