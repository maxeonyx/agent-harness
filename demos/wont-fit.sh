#!/usr/bin/env bash
# What won't fit before Max's leave is one action: a line per person to
# tell, the people computed to miss their date apart from the people no
# date can be given, each with why, the sentence ready, and no promise
# said to fit that is not checked with the others. On demos/forecast/inputs.json (made up; see
# demos/forecast/lib.sh), as of Mon 21 Dec 09:00, away Thu 24 Dec, back Mon
# 11 Jan. Reviews are expected his usual turnaround after the ask: the
# median of his history's curve.
# - Ana's and Ben's reviews: their expected dates have passed.
# - Cleo's review: her 85% date runs past his leave, after the date expected.
# - Dan's question and Eve's request: nothing but reviews has a history, so
#   no date can be given and none is expected: each is a line.
# - Fay's question, told Wed 13 Jan: no line; told, and nothing can check it.
# Then: telling Ben a date at or after his 85% date clears his line; a date
# he gives that is already over keeps Ana's line, and says so.
. "$(dirname "$0")/forecast/lib.sh"

echo "== The action, as of Mon 21 Dec 09:00"
out=$(forecast --words <"$inputs" | action)
echo "$out"
must "Before you go on Thu 24 Dec, tell 5 people: 3 won't get it by when they expect, 2 you can't give a date yet." "the title says what was computed of whom"
must "Won't get it by when they expect:" "the late, apart"
must "No date can be given:" "from those no date can be given"
must '  Ana: tools#141 (the date expected has passed)' "Ana's review, its expected date passed"
must '  Ben: web#88 (the date expected has passed)' "Ben's review, likewise"
must "The review of web#88: likely by week of 11 Jan" "Ben's sentence carries the 85% date"
must '  Cleo: web#90 (its 85% date is after the date expected)' "Cleo's review, its 85% date after the leave"
must '  Dan: question/deploy-checklist (when they expect it is not known; only reviews have a history to date from yet)' "Dan's question, with why"
must '  Eve: request/staging-access (when they expect it is not known' "Eve's request"
must "I'm away from Thu 24 Dec and back Mon 11 Jan." "the sentence says when he is away"
must_not '  Fay: question/cache-design (' "no line for Fay's question: she was told a date"
must_not 'FITS' "nothing is said to fit"

echo
echo "== Ben told Fri 29 Jan, after his 85% date; Ana told Wed 16 Dec, a day already over"
out=$(edit '.told += [told("web#88"; "Ben"; "2027-01-29"; .as_of), told("tools#141"; "Ana"; "2026-12-16"; .as_of)]' "$inputs" |
  forecast --words)
echo "$out" | grep -E 'web#88|tools#141' || true
must 'told Wed 16 Dec on Mon 21 Dec, a day already over when you gave it' "the date he gave is kept, and shown as already over"
out=$(action <<<"$out")
must_not 'Ben' "Ben's line is gone: the told date holds"
must '  Ana: tools#141 (the date expected has passed; told Wed 16 Dec on Mon 21 Dec, a day already over' "Ana's line stays, saying why"

verdict
