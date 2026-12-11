#!/usr/bin/env bash
# No date is shown whose replay has not passed, and each "No date" says why.
# On demos/forecast/inputs.json (made up; see demos/forecast/lib.sh), the
# replay of every weekday 09:00 since July finds dates for reviews waiting
# under 3 working days kept often enough, and for those waiting longer not.
# - Ana's review has waited 3+ working days: no date, with the replay's
#   numbers; it is still at risk, by its expected date.
# - Each replay row counts the asks behind its mornings: the pass rule's
#   minimum is 10 asks, not 10 mornings.
# - Cleo's fresh review: a range, because its replay passes.
# - Dan's question is not a review: no date, by kind.
# - With only the last 12 reviews of the history: no date, too few answered.
. "$(dirname "$0")/forecast/lib.sh"

echo "== As of Mon 21 Dec 09:00"
out=$(forecast --words <"$inputs" | sed -n '/^Every promise:/,$p')
echo "$out"
must "tools#141 (Ana): the review of tools#141. Expected Tue 15 Dec. No date: reviews waiting 3 working days or more kept their dates" \
  "Ana's review has no date, and says its replay"
must "3 working days or more: kept 34 of 52 (15 asks), fails" "the replay that failed"
must "tools#141 (Ana): the review of tools#141. Expected Tue 15 Dec. No date: reviews waiting 3 working days or more kept their dates 34 of 52 in the replay, too few to tell anyone. LATE" \
  "still late without a date: its expected date has passed"
must "web#90 (Cleo): the review of web#90. Expected Mon 21 Dec, 49% by then. Mon 21 Dec afternoon – week of 11 Jan." \
  "Cleo's review has a range"
must "under a working day: kept 68 of 76 (76 asks), passes" "because its replay passes"
must "question/deploy-checklist (Dan): your question on the deploy checklist. Expected not known. No date: only reviews have a history to date from yet." \
  "Dan's question has no date, by kind"

echo
echo "== The history cut to its last 12 reviews"
out=$(jq '.reviews |= .[-12:]' "$inputs" | forecast --words | grep -E '^  (web|tools)#')
echo "$out"
must "No date: only 9 reviews answered in the history, fewer than 10" "too short a history says so, before its replay"
must_not "week of" "no review has a range"

verdict
