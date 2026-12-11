#!/usr/bin/env bash
# What won't fit before Max's leave is one action: a line per person with
# anything at risk, the sentence ready, and no line for what fits.
# On demos/forecast/inputs.json (made up; see demos/forecast/lib.sh):
# - Ana's review, waiting since Tue 15 Dec, expected Thu 17: passed.
# - Ben's review, expected Mon 21 11:00, 6% by then: unlikely.
# - Dan's question, expected Thu 24 Dec: falls in the leave.
# - Eve's request, waiting since some time before Fri 18: when is not known.
# - Cleo's review, 75% by Wed 23 Dec, his last working day: a miss costs
#   his whole leave, so her 85% date is the week of 11 Jan: a line.
# - Fay's question, told Wed 13 Jan: no line; told, and nothing can check it.
# Then: telling Ben a date at or after his 85% date clears his line, and
# telling Ana a date already passed does not; and a promise at risk before
# stays so until he tells its holder a date, so it does not flicker.
. "$(dirname "$0")/forecast/lib.sh"

echo "== The action, as of Mon 21 Dec 09:00"
out=$(forecast --words <"$inputs" | action)
echo "$out"
must '  Ana: tools#141' "Ana's review, its expected date passed"
must '  Ben: web#88' "Ben's review, unlikely by Monday"
must "The review of web#88: likely by week of 11 Jan" "Ben's sentence carries the 85% date"
must '  Dan: question/deploy-checklist' "Dan's question, expected in the leave"
must '  Eve: request/staging-access' "Eve's request, when she began waiting not known"
must "I'm away from Thu 24 Dec and back Mon 11 Jan." "the sentence says when he is away"
must '  Cleo: web#90' "Cleo's review, its 85% date after the leave"
must_not '  Fay: question/cache-design (' "no line for Fay's question: she was told a date"
echo "$out" | grep -c '^  [A-Z][a-z]*: ' | xargs -I{} echo "  {} lines, one per person"

echo
echo "== Ben told Fri 29 Jan, after his 85% date; Ana told Wed 16 Dec, a date already passed"
out=$(jq '.told += [{promise: "web#88", date: "2027-01-29", at: .as_of}, {promise: "tools#141", date: "2026-12-16", at: .as_of}]' "$inputs" |
  forecast --words)
echo "$out" | grep -E 'web#88|tools#141'
out=$(action <<<"$out")
must_not 'Ben' "Ben's line is gone: the told date holds"
must '  Ana: tools#141' "Ana's line stays: the date told has passed"

echo
echo "== With no leave and a 4-day turnaround, Cleo's review fits (87% by Tue 29 Dec)"
fits=$(jq '.away = [] | .turnaround.review = 4' "$inputs")
out=$(forecast --words <<<"$fits" | action)
must_not 'Cleo' "no line for Cleo"
echo "   ... but it was at risk in the forecast before, and she has not been told a date"
out=$(jq '.at_risk = ["web#90"]' <<<"$fits" | forecast --words | action)
must '  Cleo: web#90 (at risk before, and no date told since)' "it stays at risk until he tells her a date"
out=$(jq '.at_risk = ["web#90"] | .told = [{promise: "web#90", date: "2026-12-29", at: .as_of}]' <<<"$fits" | forecast --words | action)
must_not 'Cleo' "and a date told that holds clears it"

verdict
