#!/usr/bin/env bash
# Earlier contexts drawn by a fling. A scripted chat compacts fourteen
# times over fifteen turns of Max's: back to his message each turn, and
# twice into a new context (a move to another directory), whose earlier
# context holds the ones before it, so the placeholders nest three deep.
# A headless page, each request 300 ms slower as through the tunnel, opens
# it at the live end and flings to the top and back: at 390 px with raw
# touch swipes (Input.dispatchTouchEvent), at 1280 px with a fast wheel
# stream. Each run counts the entries the chat's contexts hold against
# those the log drew, and the "Earlier context" lines that showed in the
# view though they could be drawn; screenshots at the top and back at the
# live end go to $SHOTS (default .drive.ignore/earlier-scroll/). Then it
# opens the chat at an entry one and two earlier contexts deep
# (#CHAT@ENTRY). Fails if an entry was never drawn, a line showed, a fling
# stopped short, or an opening did not land on its entry. Leaves the brain
# `earlier-scroll` up:
# `node dev/drive.mjs down --brain earlier-scroll` ends it.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain earlier-scroll "${@:2}"; }
out=$PWD/.drive.ignore/earlier-scroll shots=${SHOTS:-$PWD/.drive.ignore/earlier-scroll}
mkdir -p "$out/wd" "$shots"
drive down --wipe
drive up
# Turn N: a paragraph and two commands, then a compaction whose carry
# scripts a 4-line reply; turns 5 and 10 move, so compact into a new
# context. Short contexts put several placeholders on a screen.
turn() {
  python3 - "$1" "$out/wd/$1" <<'PY'
import json, sys
n, move = int(sys.argv[1]), sys.argv[2]
para = "\n\n".join(f"Turn {n}, note {k}: what this step found, in a sentence or two." for k in range(1, 3))
compact = {"carry": "long 4", "summary": f"Compact turn {n}"}
if n in (5, 10): compact["dir"] = move
print(f'text {json.dumps(para)} tool bash ' + json.dumps({"command": f"seq -f 'Turn {n} line %g' 1 20", "summary": f"Turn {n}, step 1"}))
print('tool bash ' + json.dumps({"command": f"echo Turn {n} step 2", "summary": f"Turn {n}, step 2"}))
print('tool compact_and_continue ' + json.dumps(compact))
PY
}
chat=$(drive chat chat "$out/wd" "$(turn 1)")
drive settle "$chat" >/dev/null
for n in $(seq 2 14); do
  drive say "$chat" "$(turn $n)"
  drive settle "$chat" >/dev/null
done
drive say "$chat" "long 30"
drive settle "$chat" >/dev/null
port=$(cat .drive.ignore/earlier-scroll/port)
failed=0
node demos/earlier-scroll/fling.mjs "$port" "$chat" 390 touch "$shots/phone" || failed=1
node demos/earlier-scroll/fling.mjs "$port" "$chat" 1280 wheel "$shots/desktop" || failed=1
echo "== the chat: https://mx-hv-mj.local:$port/#$chat"
exit $failed
