#!/usr/bin/env bash
# Pages are off: Max starts a chat the way he does on his page, and its
# agent answers him in a markdown message that ends its turn, with no page,
# no `present` and no ask; and an engineer, whose report reaches him too,
# is told its report is the message itself, not a page to go and read. It
# runs on the test brain `pages-off` (dev/drive.mjs), Sonnet at low effort
# unless MODEL names another; fails if the chat holds any page or ask tool,
# or the engineer is not told that; prints the chat's log, takes a
# screenshot of the chat window into demos/pages-off/shots.ignore, and
# leaves the brain serving: `node dev/drive.mjs down --brain pages-off`
# ends it.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain pages-off "${@:2}"; }
shots=$PWD/demos/pages-off/shots.ignore
dir=$PWD/target/pages-off
mkdir -p "$shots" "$dir"
drive down --wipe
drive up "${MODEL:-sonnet/low}"
out=$(drive page --timeout 300 chat chat "$dir" "Give me a short markdown list of three Rust testing crates, one line each. No tools needed." reply shot "$shots/chat.png")
chat=$(sed -n 's/^chat //p' <<<"$out")
drive log "$chat"
port=$(cat .drive.ignore/pages-off/port)
head=$(curl -sk "https://localhost:$port/view" | jq -r --arg id "$chat" '.rows[] | select(.Task.id == $id) | .Task.head')
tools=$(curl -sk "https://localhost:$port/context/$head" | grep -oE '\\*"name\\*":\\*"[a-z_]+' | sed 's/.*"//' | sort -u | tr '\n' ' ')
echo
echo "== its tools: $tools"
if grep -qwE 'page_write|page_edit|describe|present|ask|cite|withdraw|pass_on' <<<"$tools"; then
  echo "FAIL: the chat holds a page or ask tool" >&2
  exit 1
fi
echo "== no page or ask tools; the chat window: $shots/chat.png"
eng=$(drive chat engineer "$dir" "Reply with the one word: ready. No tools needed.")
drive settle "$eng" --timeout 300
head=$(curl -sk "https://localhost:$port/view" | jq -r --arg id "$eng" '.rows[] | select(.Task.id == $id) | .Task.head')
line=$(curl -sk "https://localhost:$port/context/$head" | grep -oE 'Your report is the message itself[^\\]*' | head -1)
if [ -z "$line" ]; then
  echo "FAIL: the engineer is not told its report is the message itself" >&2
  exit 1
fi
echo "== the engineer is told: $line"
echo "end it with: node dev/drive.mjs down --brain pages-off"
