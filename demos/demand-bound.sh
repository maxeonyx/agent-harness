#!/usr/bin/env bash
# What won't fit together, whichever he picks: the reviews expected by each
# date against how many he does by then at his own measured rate, shown
# only while the check's replay over his history passes. A made-up record
# (nobody real in it), adapted from the diagram's 13:45 example ("two
# 40-minute jobs each fit before 15:00; together they do not"): since July
# he is asked one review each working day at 08:00 and answers it at 11:00,
# and every other Monday a second at 08:00 that waits to the next day at
# 15:00. So he does about one a day, and his usual turnaround is three
# hours. He is asked nothing in the week of Mon 10 Aug, so those days
# count for nothing in his rate. As of Mon 14 Dec 09:45 in Auckland.
. "$(dirname "$0")/forecast/lib.sh"

mon_08=1797188400000 # Mon 14 Dec 08:00
mon_0830=1797190200000
# record MODE: the inputs, with the history above; MODE "missed" answers
# the second Monday review the same morning instead, so the days he was
# asked two never ran over, and the check's claims did not hold.
record() {
  jq --arg mode "$1" '
    def H: 3600000; def D: 86400000;
    def utc($n; $h): ($n * D + $h * H) as $l | if $l - 13 * H >= 1790431200000 then $l - 13 * H else $l - 12 * H end;
    def day($n): $n * 86400 | strftime("%Y-%m-%d");
    ("2026-07-06T00:00:00Z" | fromdate / 86400) as $n0
    | ("2026-12-12T00:00:00Z" | fromdate / 86400) as $n1
    | .holidays as $off
    | .as_of = 1797194700000 | .away = [] | .told = [] | .promises = []
    | .complete_since = utc($n0; 0)
    | .reviews = [range($n0; $n1) as $n
        | select(($n + 3) % 7 < 5 and ($off | index(day($n))) == null)
        | select(day($n) < "2026-08-10" or day($n) > "2026-08-14")
        | {pr: "r\($n)", asked: utc($n; 8), answered: utc($n; 11), gone: null},
          (select(($n + 3) % 7 == 0 and ((($n - $n0) / 7 | floor) % 2) == 0)
            | {pr: "x\($n)", asked: utc($n; 8),
               answered: (if $mode == "missed" then utc($n; 10.5) else utc($n + 1; 15) end), gone: null})]
  ' "$inputs"
}
ana='promise("web#1"; "Ana"; "the review of web#1"; "review"; {at: $a})'
ben='promise("web#2"; "Ben"; "the review of web#2"; "review"; {at: $b})'
both() { edit --argjson a "$mon_08" --argjson b "$mon_0830" ".promises = [$ana, $ben] $1"; }

echo "== Ana's review alone, then Ben's alone: each fits by its date at his rate"
for p in "$ana" "$ben"; do
  out=$(record held | edit --argjson a "$mon_08" --argjson b "$mon_0830" ".promises = [$p]" | forecast --words)
  echo "$out" | grep -E '^  web#|^Checked' || true
  must 'Nothing to tell.' "no line"
  must 'FITS: fits with every review due by then' "it is said to fit, checked with every review due by then"
done

echo
echo "== Both: each fits alone, together they do not, so one line, on the later in row 1's order"
out=$(record held | both '' | forecast --words)
echo "$out" | sed '/^Replay/,$d'
must '  Ben: web#2 (won'"'"'t fit with your other reviews: 2 reviews are expected by Mon 14 Dec; at your rate you do about 1.1 in the 1 working days from today to then)' "Ben's line says why, in his rate and the days left"
must "The review of web#2: I won't get to it by Mon 14 Dec, and I can't give you a date yet." "with the sentence ready"
must_not '  Ana: web#1' "Ana, first in row 1's order, has no line"
must 'Checked with the others at your rate of about 1.1 reviews a working day (120 reviews over the 109 working days from Mon 6 Jul to Sun 13 Dec with a review waiting)' "his rate is shown with the days it rests on: only days a review waited"
must 'in its replay (' "and the check's replay over his history"
must 'so it is shown' "which passes"

echo
echo "== He told Ana, Ben and Cleo today; Cleo's is a question, of a size nobody has measured: counted, never as nothing"
cleo='promise("question/cleo"; "Cleo"; "your question on the logs"; "answer"; {at: $a})'
today='told("web#1"; "Ana"; "2026-12-14"; (.as_of - 600000)), told("web#2"; "Ben"; "2026-12-14"; (.as_of - 600000)), told("question/cleo"; "Cleo"; "2026-12-14"; (.as_of - 600000))'
out=$(record held | both "+ [$cleo] | .told = [$today]" | forecast --words)
echo "$out" | sed '/^Replay/,$d'
must "  Ben: web#2 (won't fit with your other reviews: 2 reviews are expected by Mon 14 Dec" "the bound still fires on the reviews"
must 'and 1 thing of unknown size is due by then too' "and says the unknown only adds to it"
must '  Cleo: question/cleo (nothing can check what you told them' "Cleo's question is can't-tell, a line"
must 'web#1 (Ana): the review of web#1. Expected Mon 14 Dec' "Ana's review"
must 'but not known to fit with 1 of unknown size due by then (question/cleo)' "is not said to fit: the unknown might take the day"
must_not 'FITS' "nothing is said to fit"

echo
echo "== Ana's review needs something of unknown size first: not known to fit"
out=$(record held | edit --argjson a "$mon_08" ".promises = [$ana] | .needs = [{promise: \"web#1\", on: \"deploy/config-change\"}]" | forecast --words)
echo "$out" | grep -E '^  web#' || true
must 'not known to fit with deploy/config-change, which it needs first and whose size is not known' "it says what it waits on"
must_not 'FITS' "and not that it fits"

echo
echo "== Three reviews told for Thu 17 Dec; he is away Tue and Wed: those days have no capacity"
three=".promises = [$ana, $ben, promise(\"web#3\"; \"Gus\"; \"the review of web#3\"; \"review\"; {at: \$b})]
  | .told = [told(\"web#1\"; \"Ana\"; \"2026-12-17\"; .as_of), told(\"web#2\"; \"Ben\"; \"2026-12-17\"; .as_of), told(\"web#3\"; \"Gus\"; \"2026-12-17\"; .as_of)]"
out=$(record held | edit --argjson a "$mon_08" --argjson b "$mon_0830" "$three" | forecast --words | action)
must 'Nothing to tell.' "with no leave, all three fit in Mon to Thu"
out=$(record held | edit --argjson a "$mon_08" --argjson b "$mon_0830" "$three"' | .away = [{from: "2026-12-15", back: "2026-12-17"}]' | forecast --words | action)
echo "$out"
must '3 reviews are expected by Thu 17 Dec; at your rate you do about 2.2 in the 2 working days from today to then' "away Tue and Wed, two days are left, and one won't fit"
must '  Gus: web#3' "on the last in row 1's order"

echo
echo "== The same two reviews over a history where the check's claims did not hold: no won't-fit"
out=$(record missed | both '' | forecast --words)
echo "$out" | sed '/^Replay/,$d'
must '  Ben: web#2 (too many may be due together (2 reviews are expected by Mon 14 Dec' "Ben is a line, can't tell"
must 'too few to tell anyone' "saying why: the check's replay fails"
must_not "won't fit with your other reviews" "and nothing says it won't fit"
must_not "I won't get to it" "nor does his sentence"

verdict
