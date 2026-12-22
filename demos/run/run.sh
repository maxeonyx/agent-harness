#!/usr/bin/env bash
# One `run` carried across a dead brain. A chat on the scripted model calls
# `run` once, with program.js beside this: three checks at once, one of
# which fails; an agent it starts; and a last step. The brain is killed -9
# while the checks run and again while the agent works, and relaunched each
# time. Watch: each command ran once (ran.txt), the program carried on from
# where it was, and the chat got one result for all of it. Fails if a
# command ran twice or not at all. It leaves the test brain `run` running:
# open the chat at the link it prints.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain run "${@:2}"; }
at=.drive.ignore/run
drive down --wipe
drive up
mkdir -p "$at/dir"
ran=$at/dir/ran.txt
rm -f "$ran"
began() { for _ in $(seq 300); do grep -qs "$1" "$ran" && return; sleep 0.1; done; echo "never saw $1"; exit 1; }
relaunch() { kill -9 "$(cat "$at/pid")"; echo "-- killed the brain: $1"; drive up >/dev/null; echo "-- relaunched"; }

chat=$(drive chat chat "$PWD/$at/dir" "tool run $(jq -Rsc '{program: .}' demos/run/program.js)")
began "check c"
relaunch "three checks are running"
began "helper"
relaunch "the agent the program started is working"
drive settle "$chat" >/dev/null
drive log "$chat" --full | sed -n '/^  ←/,/^agent/p' | sed '$d'
echo "-- every command, in the order it ran:"
cat "$ran"
[ "$(sort "$ran")" = "$(printf '%s\n' "check a" "check b" "check c" helper last)" ] || { echo "not once each"; exit 1; }
