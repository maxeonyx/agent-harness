#!/usr/bin/env bash
# Max's part at the end of a run: once the root task (a chat with him, like
# every task he starts) has ended its turn and waits on him, say the work is
# done, so its next turn writes its result. Usage: done.sh BRAIN CHAT
set -euo pipefail
brain=$1 chat=$2
drive() { node dev/drive.mjs "$1" --brain "$brain" "${@:2}"; }
drive get --timeout 86400 /view ".rows[\"task:$chat\"].Task.waiting.kind == \"max\"" >/dev/null
drive act done "$chat"
