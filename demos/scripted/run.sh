#!/usr/bin/env bash
# The scripted model: no model call, no cost. It lists the models on offer
# (one call on Max's login), then starts the test brain `scripted`, whose
# first chat runs mandate.md: a `bash` call, a fork that streams its reply a
# word at a time, and a 60-line reply. Then Max sends a reply of only a
# thought (`think "..." say`) and writes again: the request after the thought
# must put its cache breakpoint on a block the API takes one on, since the
# scripted model refuses what the API refuses
# (crates/provider/src/contract.rs).
#
# It leaves the brain up for you to send the chat scripts of your own: a line
# that starts with a verb is one response, other text is echoed. The verbs
# are in crates/provider/src/scripted.rs, e.g.
# `flaky 529 slow 300 say retried, then streamed slowly`.
set -euo pipefail
cd "$(dirname "$0")/../.."
node dev/drive.mjs down --brain scripted --wipe
node dev/drive.mjs up --brain scripted
repo=$PWD/.drive.ignore/scripted/repo
demos/brain/scratch.sh "$repo"
echo
echo "== the models on offer, read from the provider (one call, no cost; a machine signed out says so)"
if models=$("$(node dev/drive.mjs bin --brain scripted harness-api)" GET /v1/models 2>&1); then
  echo "$models" | jq -r '.data[] | "\(.id)  \(.display_name)"'
else
  echo "$models"
fi
echo
chat=$(node dev/drive.mjs chat --brain scripted orchestrator "$repo" "$(cat demos/scripted/mandate.md)")
echo "== its first chat, $chat: the link above, then #$chat"
node dev/drive.mjs settle --brain scripted "$chat" >/dev/null
node dev/drive.mjs log --brain scripted "$chat"
echo
echo "== a reply of only a thought, then Max writes again: the request after it"
echo "   ends at that thought, and its cache breakpoint goes on a block that takes one (#320)"
node dev/drive.mjs say --brain scripted "$chat" 'think "Thinking, and saying nothing." say'
node dev/drive.mjs settle --brain scripted "$chat" >/dev/null
node dev/drive.mjs say --brain scripted "$chat" "say Carried on after a reply of only a thought."
node dev/drive.mjs settle --brain scripted "$chat" >/dev/null
node dev/drive.mjs log --brain scripted "$chat" | tail -4
echo
echo "end it with: node dev/drive.mjs down --brain scripted"
