#!/usr/bin/env bash
# One entry that cannot be drawn costs only itself. Two scripted chats:
# in the first the agent reads a .md file, replies, and Max writes more,
# which it answers; the log must draw every entry after the read. In the
# second, drawing one of Max's messages is made to throw (injected
# through DevTools, demos/log-crash/look.mjs), and the log must draw a
# line saying so in its place and every entry after it. In the third the
# agent compacts back to its mandate, and drawing the carry is made to
# throw: the compaction drawn above it, with the call that compacted,
# must still draw. Each page error must reach the brain's log with where in log.js
# it was thrown. Each chat is looked at 390 and 1280 px
# wide, screenshots into $SHOTS (default demos/log-crash/shots.ignore).
# Fails if any look fails. Runs on the test brain `log-crash`
# (dev/drive.mjs) on the scripted model, and leaves it serving:
# `node dev/drive.mjs down --brain log-crash` ends it.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain log-crash "${@:2}"; }
shots=${SHOTS:-$PWD/demos/log-crash/shots.ignore}
dir=$PWD/target/log-crash
mkdir -p "$shots" "$dir"
printf '# Notes\n\nThe kettle is on.\n' >"$dir/notes.md"
drive down --wipe
drive up scripted
port=$(cat .drive.ignore/log-crash/port)
look() { node demos/log-crash/look.mjs "$port" "$@"; }

read=$(drive chat chat "$dir" $'tool read {"path":"notes.md"}\nsay The notes say the kettle is on.')
drive settle "$read" --timeout 120
drive say "$read" $'Max writes more.\nsay Drawn after Max wrote more.'
drive settle "$read" --timeout 120

broken=$(drive chat chat "$dir" 'say First reply.')
drive settle "$broken" --timeout 120
drive say "$broken" $'Draw this message broken.\nsay Reply after the broken message.'
drive settle "$broken" --timeout 120
drive say "$broken" 'say Last reply.'
drive settle "$broken" --timeout 120

compacted=$(drive chat chat "$dir" 'tool compact_and_continue {"carry": "Draw this message broken.\nsay After the compaction.", "summary": "start again"}')
drive settle "$compacted" --timeout 120

failed=0
for width in 390 1280; do
  echo "== a read of notes.md, then more"
  look "$read" "$width" "$shots/read-$width.png" "The notes say the kettle is on." "Max writes more." "Drawn after Max wrote more." || failed=1
  echo "== one message that throws while drawing"
  look "$broken" "$width" "$shots/contained-$width.png" --break "Draw this message broken" "First reply." "Reply after the broken message." "Last reply." || failed=1
  echo "== a compaction whose carry throws while drawing"
  look "$compacted" "$width" "$shots/compacted-$width.png" --break "Draw this message broken" "start again" "Compacted back to a checkpoint" "After the compaction." || failed=1
done
echo "== the brain's log, its page errors:"
grep -F 'page error' .drive.ignore/log-crash/brain.log || { echo "none"; failed=1; }
echo "== where the injected error was thrown, in the brain's log:"
grep -F 'injected: drawing these words fails' .drive.ignore/log-crash/brain.log | grep -o ' at .*log\.js:[0-9:]*.*' || { echo "no log.js frame"; failed=1; }
echo "== any trouble in the brain's log but the injected error:"
drive log "$read" --allow 'injected: drawing these words fails' >/dev/null && echo "none" || failed=1
echo "end it with: node dev/drive.mjs down --brain log-crash"
exit "$failed"
