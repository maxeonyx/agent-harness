#!/bin/sh
# The harness Max uses at home: one long-lived brain, `dev/serve home`, a
# user unit on ~/.local/share/agent-harness/home/brain.sqlite, chats
# started from the page. Run it again (after a commit, say) and the new
# build carries everything on. NAME=… PORT=… for another brain.
set -eu
cd "$(dirname "$0")/../.."
exec dev/serve "${NAME:-home}" "${PORT:-4320}"
