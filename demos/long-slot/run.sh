#!/usr/bin/env bash
# The long-run slot (dev/long), dry, so nothing reaches GitHub or the
# loop's holder: two runs on main's newest commit started together, each
# a few lines standing in for a soak. Watch for:
# - the second waiting for the slot, naming the first;
# - the first reading its cap back from the kernel (cores=1.00, the
#   memory ceiling, nice 19, idle IO; io.weight=none where the kernel has
#   no IO controller, as in WSL);
# - each run's budget lines and the host's pressure becoming the JSON
#   lines it would add to the commit's note in refs/notes/budgets;
# - the first going over a budget: failure, and the wake it would send
#   the holder with the line for docs/todo.md; the second passing;
# - the third starting a scope of its own, which lands in app.slice,
#   outside the slot's slice, as Chromium did over the session bus: within
#   10 s the run kills it and stops, failing, naming it.
# Each run takes main's build from the store (dev/build), which builds it
# here first, outside the cap, if CI has no artifact of it yet.
set -euo pipefail
cd "$(dirname "$0")/../.."
since=$(date '+%F %T')

dev/long demo-first --dry -- sh -c 'echo "budget idle-wakeups 1 wakeups 1"; sleep 70; echo "budget long-heap-peak 90 MB 80"'
dev/long demo-second --dry -- sh -c 'echo "budget idle-layouts 0 layouts 0"'
dev/long demo-escape --dry -- systemd-run --user --quiet --scope --collect --unit=harness-long-demo-escape-out sleep 300
for unit in harness-long-demo-first harness-long-demo-second harness-long-demo-escape; do
    while systemctl --user is-active -q "$unit"; do sleep 5; done
    echo "=== $unit"
    journalctl --user -u "$unit" --no-pager -o cat --since "$since"
done
