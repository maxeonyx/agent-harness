#!/usr/bin/env bash
# What Max owes leaves by itself, on the scratch brain `ask-leaves`, with
# the reader stand-in in place of GitHub (demos/owed-lib.sh). Free: no
# model is called.
# - Sam asks Max for a review of #21 by name, and Max's own #22 is
#   approved: both are his, #21 first, since Sam is blocked on him.
# - He approves #21 in GitHub's page: the next reading says it is Sam's
#   move, and #21 leaves within that one pass; #22 is in front.
# - He merges #22 in GitHub's page: it leaves; nothing is owed.
# - A review of #23 is asked; he says it is done at his face, but GitHub
#   still says it is his: it stays, marked said-done, never gone.
# - GitHub's login expires: #23 stays, aged (stale: Unseen). Nothing
#   leaves by silence.
# - He says #21 is done after it left: kept, never refused (a word of his
#   that does not apply now is a view's to judge), and nothing moves.
# The line telling people what won't fit is left out (without_tell):
# demos/tell-before-leave.sh is its demo.
brain=ask-leaves
source "$(dirname "$0")/owed-lib.sh"
without_tell
up
sam=$(gh sam-example)
t0=1796700000000

echo "== Sam asks Max to review #21 by name; Max's #22 is approved"
read_pr 21 "$(pr 21 "Retry a failed load" "review requested" '"Max"' "[$sam]" $((t0 + 60000)))" $((t0 + 60000))
read_pr 22 "$(pr 22 "Cache the parsed plan" approved '"Max"' '[]' $((t0 + 30000)))" $((t0 + 30000))
until_owed '.lines | length == 2'
owed
check "[[ \$(attention | jq -r '.lines[0].owed') == '$(thing 21)' ]]" "#21 is in front: a person waits on it"

echo
echo "== He approves #21 in GitHub's page; the reader's next pass says it is Sam's move"
start=$(date +%s%3N)
read_pr 21 "$(pr 21 "Retry a failed load" approved "{Person: $sam}")" $((t0 + 120000))
until_owed '.lines | length == 1'
echo "  left $(($(date +%s%3N) - start)) ms after the pass was stated"
owed
check "[[ \$(attention | jq -r '.lines[0].owed') == '$(thing 22)' ]]" "#22 is in front"

echo
echo "== He merges #22 in GitHub's page"
read_pr 22 "$(pr 22 "Cache the parsed plan" merged '"Nobody"' '[]' null '{Done: null}')" $((t0 + 180000))
until_owed '.lines | length == 0'
owed

echo
echo "== A review of #23 is asked; he says it is done, but GitHub still says it is his"
read_pr 23 "$(pr 23 "Name the sweep's outcome" "review requested" '"Max"' "[$sam]" $((t0 + 240000)))" $((t0 + 240000))
until_owed '.lines | length == 1'
max finished "$(thing 23)"
until_owed '.lines[0].said_done != null'
owed
check "[[ \$(attention | jq -r '.lines[0].ready') == false ]]" "said done is not done: it waits for the reading"

echo
echo "== GitHub's login expires"
state '{sweep: {source: "github.com", unseen: {SignedOut: "gh: Bad credentials (HTTP 401)"}}}'
until_owed '.lines[0].known.stale.Unseen != null'
owed
check "[[ \$(attention | jq '.lines | length') == 1 ]]" "#23 stays while the reader cannot read"

echo
echo "== He says #21 is done after it left: kept, never refused, and nothing moves"
said=$(max finished "$(thing 21)" | tail -1 || true)
echo "  $said"
check "[[ '$said' == included ]]" "his word is not refused for a reason that can change"
check "[[ \$(attention | jq -c '[.lines[].owed]') == '[\"$(thing 23)\"]' ]]" "#21 does not come back; #23 is still the one line"
echo "PASS"
