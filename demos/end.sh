#!/usr/bin/env bash
# End what a demo left running: every process carrying its mark, an
# environment variable everything the demo started inherits, however it
# escaped its process group. A brain's limbs live on after it exits, for
# the next brain, so a demo that is finished ends them itself: SIGTERM, as
# Max would stop a limb, which stops its calls with 10 s to end; SIGKILL to
# what is left after 15 s. Each process it had to kill is a line, with its
# command, and the exit status is then 1.
#
# Usage: demos/end.sh MARK
mark=$1
pids() {
  for e in /proc/[0-9]*/environ; do
    grep -qz "^$mark=" "$e" 2>/dev/null && basename "$(dirname "$e")"
  done
}
left=$(pids)
[ -z "$left" ] && exit 0
kill -TERM $left 2>/dev/null
for _ in $(seq 75); do
  left=$(pids)
  [ -z "$left" ] && exit 0
  sleep 0.2
done
for pid in $left; do
  echo "pid $pid did not end in 15 s of SIGTERM: $(tr '\0' ' ' <"/proc/$pid/cmdline" 2>/dev/null)"
done
kill -KILL $left 2>/dev/null
exit 1
