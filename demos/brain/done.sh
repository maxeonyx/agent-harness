#!/usr/bin/env bash
# Max's part at the end of a run: once the root task (a chat with him, like
# every task he starts) has ended its turn and waits on him, say the work is
# done, so its next turn writes its result. Usage: done.sh BRAIN CHAT
set -euo pipefail
brain=$1 chat=$2
port=$(cat ".drive.ignore/$brain/port")
c() { curl -sS "http://127.0.0.1:$port$1"; }
until [ "$(c /view 2>/dev/null | jq -r ".rows[\"task:$chat\"].Task.waiting.kind")" = max ]; do sleep 0.5; done
"$(node dev/drive.mjs bin act --brain "$brain")" "$port" done "$chat"
