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
# queue again, and ranks it with the new chat placed. Its transcript at
# the end shows each turn: one per chat that started waiting, never a loop.
#
# The role runs on Opus at medium; the demo puts every role on MODEL. On
# Sonnet at low effort (MODEL=sonnet/low, the default): the scheduler's
# few requests and the new chat's one. MODEL=scripted is free: the
# scheduler's mandate is a script that ranks the four, and on waking it
# only ends its turn. Leaves the brain up:
# `node dev/drive.mjs down --brain attention`.
set -euo pipefail
cd "$(dirname "$0")/../.."
b=attention
model=${MODEL:-sonnet/low}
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

turns() { curl -sk "https://127.0.0.1:$(port)/context/$(view | jq -r --arg t "$scheduler" '.rows["task:"+$t].Task.head')" | jq '[.[] | select(.role == "assistant")] | length'; }
until [ "$(view | jq -r --arg t "$scheduler" '.rows["task:"+$t].Task.waiting.kind')" = listening ]; do sleep 0.5; done
before=$(turns)
echo "== Max stops the refactor chat: it leaves the queue"
target/release/examples/act "$(port)" abandon "$refactor" 0 >/dev/null
sleep 8
queue
echo "  the scheduler's responses: $before before, $(turns) after"

echo "== a new chat starts waiting on Max"
before=$(turns)
if [ "$model" = scripted ]; then
  dentist=$(chat "The dentist wants to confirm Tuesday 9am. Can you make it?")
else
  dentist=$(drive chat chat "$dir" "Reply with exactly this and nothing else: The dentist wants to confirm Tuesday 9am. Can you make it?")
fi
drive settle "$dentist" --timeout 120 >/dev/null
until [ "$(turns)" -gt "$before" ]; do sleep 0.5; done
until [ "$(view | jq -r --arg t "$scheduler" '.rows["task:"+$t].Task.waiting.kind')" = listening ]; do sleep 0.5; done
echo "== the queue, after the scheduler woke"
queue
sleep 8
echo "  the scheduler's responses: $(turns), 8 s after it went back to listening"
echo
echo "== the scheduler's transcript"
drive log "$scheduler"
