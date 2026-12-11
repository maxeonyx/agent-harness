#!/usr/bin/env bash
# What won't fit together, whichever he picks: the reviews expected by each
# date that need him, against the most he has ever done in as many of his
# working days, shown only while the check's replay over his history
# passes. Nothing is ever said to fit. A made-up record (nobody real in
# it), adapted from the diagram's 13:45 example ("two 40-minute jobs each
# fit before 15:00; together they do not"): since July he is asked one
# review each working day at 08:00 and answers it at 11:00, and every other
# Monday a second at 08:00 that waits to Tuesday 11:00 (that Tuesday brings
# none of its own). So he has never done more than one a day, and his usual
# turnaround is three hours. As of Mon 14 Dec 09:45 in Auckland.
. "$(dirname "$0")/forecast/lib.sh"

mon_08=1797188400000 # Mon 14 Dec 08:00
mon_0830=1797190200000
# record MODE: the inputs, with the history above. MODE "few": the second
# Monday review only every fourth Monday, so the check has had too few
# claims to show one. "burst": once, in August, he answered both Monday
# reviews that Monday. "ended": every Wednesday a third review is asked and
# merged on someone else's approval before he gets to it.
record() {
  jq --arg mode "$1" '
    def H: 3600000; def D: 86400000;
    def utc($n; $h): ($n * D + $h * H) as $l | if $l - 13 * H >= 1790431200000 then $l - 13 * H else $l - 12 * H end;
    def day($n): $n * 86400 | strftime("%Y-%m-%d");
    ("2026-07-06T00:00:00Z" | fromdate / 86400) as $n0
    | ("2026-12-12T00:00:00Z" | fromdate / 86400) as $n1
    | ("2026-08-17T00:00:00Z" | fromdate / 86400) as $burst
    | .holidays as $off
    | def working($n): ($n + 3) % 7 < 5 and ($off | index(day($n))) == null;
      def doubled($n): working($n) and ($n + 3) % 7 == 0
        and ((($n - $n0) / 7 | floor) % (if $mode == "few" then 4 else 2 end)) == 0;
    .as_of = 1797194700000 | .away = [] | .told = [] | .promises = []
    | .complete_since = utc($n0; 0)
    | .reviews = [range($n0; $n1) as $n | select(working($n))
        | (select(doubled($n - 1) | not) | {pr: "r\($n)", asked: utc($n; 8), answered: utc($n; 11), gone: null}),
          (select(doubled($n)) | {pr: "x\($n)", asked: utc($n; 8),
             answered: (if $mode == "burst" and $n == $burst then utc($n; 10.5) else utc($n + 1; 11) end), gone: null}),
          (select($mode == "ended" and ($n + 3) % 7 == 2) | {pr: "y\($n)", asked: utc($n; 8), answered: null, gone: utc($n; 10)})]
  ' "$inputs"
}
ana='promise("web#1"; "Ana"; "the review of web#1"; "review"; {at: $a})'
ben='promise("web#2"; "Ben"; "the review of web#2"; "review"; {at: $b})'
both() { edit --argjson a "$mon_08" --argjson b "$mon_0830" ".promises = [$ana, $ben] $1"; }

echo "== Ana's review alone, then Ben's alone: no line, and never that it fits"
for p in "$ana" "$ben"; do
  out=$(record held | edit --argjson a "$mon_08" --argjson b "$mon_0830" ".promises = [$p]" | forecast --words)
  echo "$out" | grep -E '^  web#|^Checked' || true
  must 'Nothing to tell.' "no line"
  must 'no more reviews need you by then than you have done in as many days, which says nothing of what you will pick' "what the check found, and what it does not say"
  must_not 'FITS' "nothing is said to fit"
done

echo
echo "== Both, due by 11:30 today: he has never done two in a day, so one line, on the later in row 1's order"
out=$(record held | both '' | forecast --words)
echo "$out" | sed '/^Replay/,$d'
must "  Ben: web#2 (won't fit with your other reviews: 2 reviews are expected by Mon 14 Dec, and 2 of them need you; the most you have done in 1 of your working days is 1, so at least 1 will miss their dates whichever you pick)" "Ben's line says why, in what he has done and the days left"
must "The review of web#2: I won't get to it by Mon 14 Dec, and I can't give you a date yet." "with the sentence ready"
must_not '  Ana: web#1' "Ana, first in row 1's order, has no line"
must 'Checked with the others against the most you have done in a run of your working days with a review waiting (' "what it rests on is shown"
must 'so it is shown' "and the check's replay over his history passes"

echo
echo "== The same two, once he did two in a day in August: no line"
out=$(record burst | both '' | forecast --words)
echo "$out" | grep -E '^  web#|^Checked' || true
must 'Nothing to tell.' "the most he has done in a day is two, not his average of about one"
must_not "won't fit" "so nothing says it won't fit"

echo
echo "== The same two, where one in six of his reviews end without him: no line"
out=$(record ended | both '' | forecast --words)
echo "$out" | grep -E '^  web#|^Checked' || true
must 'Nothing to tell.' "only one of the two needs him at least 85% of the time"
must 'the other 23 ended without you' "the share is measured from his record"

echo
echo "== He told Ana, Ben and Cleo today; Cleo's is a question, of a size nobody has measured: counted, never as nothing"
cleo='promise("question/cleo"; "Cleo"; "your question on the logs"; "answer"; {at: $a})'
today='told("web#1"; "Ana"; "2026-12-14"; (.as_of - 600000)), told("web#2"; "Ben"; "2026-12-14"; (.as_of - 600000)), told("question/cleo"; "Cleo"; "2026-12-14"; (.as_of - 600000))'
out=$(record held | both "+ [$cleo] | .told = [$today]" | forecast --words)
echo "$out" | sed '/^Replay/,$d'
must "  Ben: web#2 (won't fit with your other reviews: 2 reviews are expected by Mon 14 Dec" "the bound still fires on the reviews"
must 'and 1 thing of unknown size is due by then too' "and says the unknown only adds to it"
must '  Cleo: question/cleo (nothing can check what you told them' "Cleo's question is can't-tell, a line"
must 'but not counted: 1 of unknown size due by then (question/cleo)' "Ana's says the unknown might take the day"

echo
echo "== Ana's review needs something of unknown size first: said"
out=$(record held | edit --argjson a "$mon_08" ".promises = [$ana] | .needs = [{promise: \"web#1\", on: \"deploy/config-change\"}]" | forecast --words)
echo "$out" | grep -E '^  web#' || true
must 'but not counted: deploy/config-change, which it needs first and whose size is not known' "it says what it waits on"

echo
echo "== Three reviews told for Thu 17 Dec; he is away Tue and Wed: those days have no capacity"
three=".promises = [$ana, $ben, promise(\"web#3\"; \"Gus\"; \"the review of web#3\"; \"review\"; {at: \$b})]
  | .told = [told(\"web#1\"; \"Ana\"; \"2026-12-17\"; .as_of), told(\"web#2\"; \"Ben\"; \"2026-12-17\"; .as_of), told(\"web#3\"; \"Gus\"; \"2026-12-17\"; .as_of)]"
out=$(record held | edit --argjson a "$mon_08" --argjson b "$mon_0830" "$three" | forecast --words | action)
must 'Nothing to tell.' "with no leave, three in Mon to Thu is no more than he has done"
out=$(record held | edit --argjson a "$mon_08" --argjson b "$mon_0830" "$three"' | .away = [{from: "2026-12-15", back: "2026-12-17"}]' | forecast --words | action)
echo "$out"
must '3 reviews are expected by Thu 17 Dec, and 3 of them need you; the most you have done in 2 of your working days is 2' "away Tue and Wed, two days are left, and one won't fit"
must '  Gus: web#3' "on the last in row 1's order"

echo
echo "== The same two reviews, with too few claims in the check's replay to show one: no won't-fit"
out=$(record few | both '' | forecast --words)
echo "$out" | sed '/^Replay/,$d'
must '  Ben: web#2 (too many may be due together (2 reviews are expected by Mon 14 Dec' "Ben is a line, can't tell"
must 'too few to tell anyone' "saying why: the check's replay does not pass"
must_not "won't fit with your other reviews" "and nothing says it won't fit"
must_not "I won't get to it" "nor does his sentence"

verdict
