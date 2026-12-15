#!/usr/bin/env bash
# The limb leaves no zombie. On the scripted model, a chat runs a command
# that leaves three background children running past its end: one in the
# command's own process group, one that leads a group of its own (bash job
# control, as a nested limb's commands do), and one in a session of its
# own (setsid). Each is orphaned, and the limb stops each as the call ends.
# It prints the call, then the limb's processes and their children, and
# fails if any is <defunct>. Leaves the brain up.
set -euo pipefail
cd "$(dirname "$0")/../.."
B="--brain reap"
node dev/drive.mjs down $B --wipe
node dev/drive.mjs up $B
W=$PWD/.drive.ignore/reap/dir
mkdir -p "$W"
chat=$(node dev/drive.mjs chat $B engineer "$W" 'tool bash {"command":"(sleep 60 &); bash -c \"set -m; sleep 60 &\"; setsid sleep 60 & echo started"}
say done')
node dev/drive.mjs settle $B "$chat" >/dev/null
node dev/drive.mjs log $B "$chat" | grep -A2 '^  → bash'
sleep 1
id=$(pgrep -a -P "$(cat .drive.ignore/reap/pid)" | sed -n 's/.*harness-limb attach //p')
cgroup=$(systemctl --user show "harness-limb-$id.scope" -p ControlGroup --value)
limb=$(paste -sd, "/sys/fs/cgroup$cgroup/cgroup.procs")
printf '\n== the limb and its children\n'
ps -o pid,ppid,pgid,sid,stat,args -p "$limb" --ppid "$limb" | cut -c1-110 | tee "$W/ps"
if grep -q defunct "$W/ps"; then
    echo "FAIL: the limb left zombies"
    exit 1
fi
echo "no zombie"
echo "end it with: node dev/drive.mjs down $B"
