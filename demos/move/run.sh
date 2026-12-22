#!/usr/bin/env bash
# A chat started in one directory moves itself to another with
# `compact_and_continue`'s `dir`: the directory doesn't exist yet, the
# limb makes it, and the chat carries on in a new context built there,
# told where it now works; `pwd` prints the new directory. Asked to move
# again to where it already is, it is refused in band. A second chat
# asks to move under a file: it compacts where it is and is told why it
# could not move. Scripted: no model call.
set -euo pipefail
cd "$(dirname "$0")/../.."
node dev/drive.mjs down --brain move --wipe
node dev/drive.mjs up --brain move
home=$PWD/.drive.ignore/move/home
mkdir -p "$home"
echo "not a directory" >"$home/file"
script() {
  printf 'tool compact_and_continue {"carry":"Moving to where the work is.\\ntool bash {\\"command\\":\\"pwd\\",\\"summary\\":\\"Where am I\\"}\\nsay Done.","dir":"%s"}' "$1"
}
moves=$(node dev/drive.mjs chat --brain move chat "$home" "$(script "$home/clone")")
node dev/drive.mjs settle --brain move "$moves" >/dev/null
node dev/drive.mjs log --brain move "$moves"
echo
stays=$(node dev/drive.mjs chat --brain move chat "$home" "$(script "$home/file/clone")")
node dev/drive.mjs settle --brain move "$stays" >/dev/null
node dev/drive.mjs log --brain move "$stays"
echo
echo "end it with: node dev/drive.mjs down --brain move"
