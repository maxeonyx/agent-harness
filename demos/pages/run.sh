#!/usr/bin/env bash
# Pages: a chat Max starts writes its page as one free markdown body, shows
# it to him, then changes it and shows it again, and the page is drawn in the
# chat window each time. It runs on the test brain `pages` (dev/drive.mjs)
# on the scripted model, so the chat's words are its script; fails if the
# chat lacks read, write, run or present, or holds a page tool besides, or
# an ask tool, or if an engineer is not told its report is the message
# itself; takes screenshots of the window before and after the change into
# demos/pages/shots.ignore, and leaves the brain serving.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain pages "${@:2}"; }
shots=$PWD/demos/pages/shots.ignore
dir=$PWD/target/pages
mkdir -p "$shots" "$dir"
drive down --wipe
drive up "${MODEL:-scripted}"
write='tool write {"path":"page:staged","content":"The build is green on all three clones.\n\n| Clone | Build | Time |\n| --- | --- | --- |\n| ah-pageson | green | 41 s |\n| ah-ui | green | 38 s |\n| ah-graph | green | 44 s |\n\n```mermaid\nflowchart TB\n  edit[\"write\"] --> present[\"present\"] --> max[\"Max reads, dictates\"] --> edit\n```\n\n<details><summary>The log line each build ended on</summary>\n\n```\nFinished `dev` profile in 41.2s\n```\n\n</details>"}'
out=$(drive page --timeout 120 chat chat "$write
tool present {}" reply text "The build is green on all three clones." sleep 4000 shot "$shots/written.png")
chat=$(sed -n 's/^chat //p' <<<"$out")
echo "$out"
drive say "$chat" 'tool run {"program":"const text = await read({ path: \"page:staged\" }); await write({ path: \"page:staged\", content: text.replace(\"green on all three clones\", () => \"green on all three clones, and ah-graph is 3 s slower\") });"}
tool present {}'
drive settle "$chat" --timeout 120
drive page --timeout 60 open "$chat" text "ah-graph is 3 s slower" sleep 4000 shot "$shots/edited.png"
drive log "$chat"
port=$(cat .drive.ignore/pages/port)
head=$(curl -s "http://127.0.0.1:$port/view" | jq -r --arg id "$chat" '.rows[] | select(.Task.id == $id) | .Task.head')
tools=$(curl -s "http://127.0.0.1:$port/value/$(curl -s "http://127.0.0.1:$port/context/$head?after=" | jq -r '.entries[0].tools.value')" | jq -r '.[].name' | sort -u | tr '\n' ' ')
echo
echo "== its tools: $tools"
for t in read write run present; do
  grep -qw "$t" <<<"$tools" || { echo "FAIL: the chat does not hold $t" >&2; exit 1; }
done
if grep -qwE 'edit|page_write|page_edit|page_read|describe|ask|cite|withdraw|pass_on' <<<"$tools"; then
  echo "FAIL: the chat holds a tool it should not" >&2
  exit 1
fi
version=$(curl -s "http://127.0.0.1:$port/view" | jq -r --arg id "$chat" '.rows[] | select(.Task.id == $id) | .Task.page.version')
echo "== its page is at version $version: $shots/written.png, then $shots/edited.png"
eng=$(drive chat engineer "$dir" "say ready")
drive settle "$eng" --timeout 120
head=$(curl -s "http://127.0.0.1:$port/view" | jq -r --arg id "$eng" '.rows[] | select(.Task.id == $id) | .Task.head')
line=$(curl -s "http://127.0.0.1:$port/value/$(curl -s "http://127.0.0.1:$port/context/$head?after=" | jq -r '.entries[0].system.value')" | grep -oE 'Your report is the message itself[^\\"]*' | head -1)
if [ -z "$line" ]; then
  echo "FAIL: the engineer is not told its report is the message itself" >&2
  exit 1
fi
echo "== the engineer is told: $line"
