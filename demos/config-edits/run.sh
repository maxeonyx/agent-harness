#!/usr/bin/env bash
# Max edits what the `config` set says while a chat runs: here, the skills
# it offers, by taking `check` out of the roles' skills.txt. Within a few
# seconds, with no call made, the limb describes the set again: a chat
# started after the edit has no `check` in its root's skills index, and
# the chat from before compacts onto a new root without it too.
# Scripted: no model call.
set -euo pipefail
cd "$(dirname "$0")/../.."
node dev/drive.mjs down --brain config-edits --wipe
roles=$PWD/.drive.ignore/config-edits-roles
dir=$PWD/.drive.ignore/config-edits-dir
mkdir -p "$dir"
rm -rf "$roles"
cp -r roles "$roles"
node dev/drive.mjs up --brain config-edits --roles "$roles"
port=$(cat .drive.ignore/config-edits/port)
index() { # whether a chat's root offers `check`
  local view head system
  view=$(curl -s "http://127.0.0.1:$port/view")
  head=$(jq -r ".rows[\"task:$1\"].Task.head" <<<"$view")
  system=$(curl -s "http://127.0.0.1:$port/context/$head?after=" | jq -r '.entries[0].system.value')
  if curl -s "http://127.0.0.1:$port/value/$system" | grep -q 'check: When work'; then
    echo "$2: its root offers check"
  else
    echo "$2: its root does not offer check"
  fi
}
before=$(node dev/drive.mjs chat --brain config-edits chat "$dir" "say Hello.")
node dev/drive.mjs settle --brain config-edits "$before" >/dev/null
index "$before" "the chat from before the edit"
sed -i '/^check$/d' "$roles/skills.txt"
sleep 4
after=$(node dev/drive.mjs chat --brain config-edits chat "$dir" "say Hello again.")
node dev/drive.mjs settle --brain config-edits "$after" >/dev/null
index "$after" "a chat started after the edit"
node dev/drive.mjs say --brain config-edits "$before" $'tool compact_and_continue {"carry":"Rechecking my instructions.\\nsay Done."}'
node dev/drive.mjs settle --brain config-edits "$before" >/dev/null
index "$before" "the chat from before, compacted"
echo
echo "end it with: node dev/drive.mjs down --brain config-edits"
