#!/usr/bin/env bash
# What won't fit before Max's leave is one action: a line per person with
# anything at risk, the sentence ready, and no line for what fits.
# On demos/forecast/inputs.json (made up; see demos/forecast/lib.sh):
# - Ana's review, waiting since Tue 15 Dec, expected Thu 17: passed.
# - Ben's review, expected Mon 21 11:00, 6% by then: unlikely.
# - Dan's question, expected Thu 24 Dec: falls in the leave.
# - Eve's request, waiting since some time before Fri 18: when is not known.
# - Cleo's review, 75% by Wed 23 Dec, and Fay's question, told Wed 13 Jan:
#   both fit, so no line.
# Then: telling Ben a date at or after his 85% date clears his line, an
# earlier date does not; and a promise already at risk stays so until its
# chance passes 85%, so it does not flicker.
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
must_not 'Cleo' "no line for Cleo's review, which fits"
must_not 'Fay' "no line for Fay's question, told a date after the leave"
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
echo "== Cleo's review was at risk in the forecast before (75%, under 85%)"
out=$(jq '.at_risk = ["web#90"]' "$inputs" | forecast --words | action)
must '  Cleo: web#90' "it stays at risk until its chance passes 85%"

verdict
