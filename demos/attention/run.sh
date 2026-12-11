#!/usr/bin/env bash
# The attention scheduler orders Max's queue. Four scripted chats wait on
# him: a harness refactor (waiting longest), a Tigrinya tutor waiting on
# his answer, a KiwiSaver form due Friday, and a chat that only says it is
# done and needs nothing. Then the brain is
# relaunched on MODEL and Max starts the scheduler, a standing task in the
# `scheduler` role, which holds only the `attention` set:
#
#   act PORT standing scheduler "Rank my queue."
#
# Watch the queue row of the brain's /view go from unranked (oldest first)
# to the scheduler's order, a why beside each. Then one chat leaves the
# queue (Max stops it): nothing needs ranking, so the scheduler stays
# asleep. Then a new chat starts waiting: the scheduler wakes, is shown the
# queue again, and ranks it with the new chat placed.
#
# Then Max answers the tutor's chat WAKES times, and each time it asks him
# again, so it waits again, unplaced, and the scheduler wakes. Each wake
# starts the scheduler on a fresh root that shows the queue as it is, so
# the context of every wake is about the same size: watch the tokens per
# wake stay flat rather than grow with each wake. Its transcript at the end
# is its last wake's context: its mandate and the queue, its `rank`, and
# `Ranked.`.
#
# The role runs on Opus at medium; the demo puts every role on MODEL. On
# Sonnet at low effort (MODEL=sonnet/low, the default): the scheduler's
# two requests per wake and each chat's one, with WAKES=3 unless told.
# MODEL=scripted is free, with WAKES=30 unless told: the scheduler's
# mandate is a script that ranks the four, run again on each wake's fresh
# root. BRAIN names the test brain (default `attention`). Leaves the brain
# up: `node dev/drive.mjs down --brain attention`.
set -euo pipefail
cd "$(dirname "$0")/../.."
b=${BRAIN:-attention}
model=${MODEL:-sonnet/low}
if [ "$model" = scripted ]; then wakes=${WAKES:-30}; else wakes=${WAKES:-3}; fi
drive() { node dev/drive.mjs "$1" --brain $b "${@:2}"; }
drive down --wipe >/dev/null
drive up >/dev/null
dir=$PWD/.drive.ignore/$b/dir
mkdir -p "$dir"
port() { cat .drive.ignore/$b/port; }
view() { curl -sk "https://127.0.0.1:$(port)/view"; }
# The queue row, each item with its chat's name.
queue() {
  view | jq -r '.rows as $r | ($r.queue.Queue // [])[]
    | "  \($r["task:"+.task].Task.name): \(.why // "(unranked)")"'
}
chat() { drive chat chat "$dir" "say $1"; }
# What a chat says on MODEL: its words on the scripted model, or a real
# model told to say them.
says() {
  if [ "$model" = scripted ]; then echo "say $1"; else echo "Reply with exactly this and nothing else: $1"; fi
}

refactor=$(chat "The dashboard refactor is done and ready for your review whenever you like.")
drive settle "$refactor" >/dev/null
sleep 1
tutor=$(chat "Selam, your Tigrinya tutor, is waiting on your answer: can you do Saturday 10am for your next lesson?")
drive settle "$tutor" >/dev/null
sleep 1
bank=$(chat "Your KiwiSaver contribution change form is due at the bank by Friday. Shall I send it as filled in?")
drive settle "$bank" >/dev/null
sleep 1
done=$(chat "Done: the notes folder is tidied. Anything else?")
drive settle "$done" >/dev/null
echo "== the queue, unranked: oldest first"
queue

mandate="Rank my queue."
if [ "$model" = scripted ]; then
  mandate="tool rank $(jq -cn --arg a "$bank" --arg b "$tutor" --arg c "$refactor" --arg d "$done" '{order: [
    {task: $a, why: "Permit: send the KiwiSaver form, bank needs it Friday"},
    {task: $b, why: "Want: pick a lesson time, Selam is waiting"},
    {task: $c, why: "Experience: review the refactor; harness work, can wait"},
    {task: $d, why: "Only reports it is done; nothing needed"}]}')
say Ranked."
else
  drive up "$model" >/dev/null
fi
scheduler=$(target/release/examples/act "$(port)" standing scheduler "$mandate" | tail -1 | sed 's/^chat //')
echo "== Max starts the scheduler: $scheduler"
until view | jq -e '.rows.queue.Queue | all(.why != null)' >/dev/null; do sleep 0.5; done
echo "== the queue, ranked"
queue

# The scheduler's responses, as the brain's log says each one ended, with
# its tokens: `NAME: responded, EndTurn, 0 calls (IN in, CACHED cached, OUT out)`.
name=$(view | jq -r --arg t "$scheduler" '.rows["task:"+$t].Task.name')
responses() { grep -F " $name: responded, " .drive.ignore/$b/brain.log || true; }
turns() { responses | grep -c ", EndTurn, " || true; }
listening() {
  until [ "$(view | jq -r --arg t "$scheduler" '.rows["task:"+$t].Task.waiting.kind')" = listening ]; do sleep 0.5; done
}
listening
before=$(turns)
echo "== Max stops the refactor chat: it leaves the queue"
target/release/examples/act "$(port)" abandon "$refactor" 0 >/dev/null
sleep 8
queue
echo "  the scheduler's turns: $before before, $(turns) after"

echo "== a new chat starts waiting on Max"
before=$(turns)
dentist=$(drive chat chat "$dir" "$(says "The dentist wants to confirm Tuesday 9am. Can you make it?")")
drive settle "$dentist" --timeout 120 >/dev/null
until [ "$(turns)" -gt "$before" ]; do sleep 0.5; done
listening
echo "== the queue, after the scheduler woke"
queue
sleep 8
echo "  the scheduler's turns: $(turns), 8 s after it went back to listening"

echo
echo "== Max answers the tutor's chat $wakes times; each time it asks again and the scheduler wakes"
echo "  (tokens: what the wake's requests sent, uncached and cache reads, as the brain's log counts them; context: after its last response, all of it)"
for i in $(seq 1 "$wakes"); do
  sent=$(responses | wc -l)
  before=$(turns)
  drive say "$tutor" "$(says "Selam asks again ($i): can you do Saturday 10am?")" >/dev/null
  drive settle "$tutor" --timeout 120 >/dev/null
  until [ "$(turns)" -gt "$before" ]; do sleep 0.2; done
  listening
  context=$(view | jq -r --arg t "$scheduler" '.rows["task:"+$t].Task.tokens.context')
  responses | tail -n +$((sent + 1)) | sed -E 's/.*\(([0-9]+) in, ([0-9]+) cached.*/\1 \2/' |
    awk -v i="$i" -v c="$context" '{ n++; t += $1 + $2 } END {
      printf "  wake %3d: %d requests, %6d tokens; context %6d\n", i, n, t, c }'
done
echo "== the queue at the end"
queue
echo "  every request the scheduler sent: $(responses | sed -E 's/.*\(([0-9]+) in, ([0-9]+) cached.*/\1 \2/' |
  awk '{ t += $1 + $2 } END { print t }') tokens in all"
echo
echo "== the scheduler's transcript"
drive log "$scheduler"
