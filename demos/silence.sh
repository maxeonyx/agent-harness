#!/usr/bin/env bash
# The forecast's silence means something: nothing is ever said to fit, a
# promise that cannot be judged is a line until he tells its holder
# anything, what he tells is kept as he gave it, for the wait he told it
# for, and no bad input silences the rest. On demos/forecast/inputs.json
# (made up; see demos/forecast/lib.sh), as of Mon 21 Dec 09:00, away Thu
# 24 Dec, back Mon 11 Jan. Each case edits the inputs and reads the words.
. "$(dirname "$0")/forecast/lib.sh"

only() { jq --arg id "$1" '.promises |= map(select(.id == $id)) | .told |= map(select(.promise == $id))' "$inputs"; }
fri_10=1797541200000 # Fri 18 Dec 10:00

echo "== An answer nobody can date: a line as soon as it exists"
out=$(edit --argjson t "$fri_10" '.promises = [promise("question/gus"; "Gus"; "your question on the logs"; "answer"; {at: $t})] | .told = []' "$inputs" |
  forecast --words)
echo "$out" | grep -E '^  (Gus|question/gus)' || true
must '  Gus: question/gus (when they expect it is not known; only reviews have a history to date from yet)' "a line, saying why"

echo
echo "== Too short a history: Cleo's review has no date and no date expected, so a line"
out=$(only web#90 | jq '.reviews |= .[-12:]' | forecast --words)
echo "$out" | grep -E '^  (Cleo|web#90)' || true
must '  Cleo: web#90 (when they expect it is not known; only 9 reviews answered in the history, fewer than 10)' "a line, with how few reviews were answered"

echo
echo "== Only open reviews read: no review is dated, and the title says why"
out=$(jq '.complete_since = null' "$inputs" | forecast --words)
echo "$out" | sed '/^Every promise/,$d' | head -3
must "(no review can be dated until your closed reviews are read)" "the title says the history is open reviews only"
must "  Cleo: web#90 (when they expect it is not known; the reader has not yet said since when it holds every review asked of you" "each review says so"
must_not 'likely by' "no date is given from it"

echo
echo "== Fay was told Wed 13 Jan, and no date can check it: no line, and not \"fits\""
out=$(only question/cache-design | forecast --words)
echo "$out" | sed '/^Every promise/,$d'
must 'Nothing to tell.' "telling her ended his part"
must '  Fay: question/cache-design, told Wed 13 Jan on Mon 21 Dec; back Wed 13 Jan' "shown as told but unchecked, with the day it comes back"

echo
echo "== Only Cleo, told Fri 29 Jan, after her 85% date: not late on its own, and not \"fits\" while the check with the others fails its replay"
out=$(only web#90 | edit '.told = [told("web#90"; "Cleo"; "2027-01-29"; .as_of)]' | forecast --words)
echo "$out" | sed '/^Replay/,$d'
must 'Nothing to tell. Not every promise below is known to fit with the others' "it says not every promise is known to fit"
must 'NOT LATE ON ITS OWN; it fits with the others, but the check with the others kept 0 of 0 in its replay (0 asks), too few to tell anyone' "and what it computed, and why that is not said to fit"
must_not 'FITS' "so never that it fits"

echo
echo "== An ordinary week (no leave): each undated promise is one line, until he tells its holder anything"
week=$(jq '.away = []' "$inputs")
out=$(forecast --words <<<"$week" | action)
echo "$out" | grep -E '^  [A-Z][a-z]*: ' || true
must_not '  Fay: question/cache-design (' "Fay, told Wed 13 Jan, is not told again"
echo "   ... then he tells Dan and Eve he has no date yet, and Ana, Ben and Cleo Fri 29 Jan"
out=$(edit '.told += [told("question/deploy-checklist"; "Dan"; null; .as_of), told("request/staging-access"; "Eve"; null; .as_of), told("tools#141"; "Ana"; "2027-01-29"; .as_of), told("web#88"; "Ben"; "2027-01-29"; .as_of), told("web#90"; "Cleo"; "2027-01-29"; .as_of)]' <<<"$week" |
  forecast --words | action)
echo "$out"
must 'Nothing to tell.' "nothing to tell"
must '  Dan: question/deploy-checklist, told no date yet on Mon 21 Dec; back Fri 8 Jan' "told no date yet, it comes back ten business days on (four are holidays)"
must '  Ana: tools#141, told Fri 29 Jan on Mon 21 Dec; back Fri 29 Jan' "what no date can check is listed, with the day it comes back"

echo
echo "== Told no date yet with his leave ahead: it comes back before he goes"
out=$(edit '.told += [told("question/deploy-checklist"; "Dan"; null; .as_of)]' "$inputs" | forecast --words)
must '  Dan: question/deploy-checklist, told no date yet on Mon 21 Dec; back Wed 23 Dec' "his last working day before the leave"
out=$(edit '.away = [{from: "2026-12-24", back: "2026-12-29"}] | .told += [told("question/deploy-checklist"; "Dan"; null; .as_of)]' "$inputs" | forecast --words)
must '  Dan: question/deploy-checklist, told no date yet on Mon 21 Dec; back Wed 23 Dec' "and before a short leave, though two weeks on falls after it"
out=$(edit '.told += [told("request/staging-access"; "Eve"; null; .as_of)]' "$inputs" | forecast --words)
must '  Eve: request/staging-access, told no date yet on Mon 21 Dec; back Wed 23 Dec' "even when nobody knows when the wait began"

echo
echo "== Told a date before the 85% date: Cleo told Wed 30 Dec, 85% by the week of 11 Jan"
out=$(edit '.told += [told("web#90"; "Cleo"; "2026-12-30"; .as_of)]' "$inputs" | forecast --words)
echo "$out" | grep -E '^  (Cleo|web#90)' || true
must '  Cleo: web#90 (its 85% date is after the date expected; told Wed 30 Dec on Mon 21 Dec, a day inside your leave' "tested against the 85% date, and the day in his leave said so"

echo
echo "== The leave's edges, on Dan's question (no date can check what he tells him)"
for day in 2026-12-23 2027-01-10 2027-01-11; do
  out=$(edit --arg d "$day" '.told += [told("question/deploy-checklist"; "Dan"; $d; .as_of)]' "$inputs" | forecast --words)
  echo "  told $day: $(grep '^  Dan: question/deploy-checklist' <<<"$out")"
  case $day in
  2026-12-23) must "Dan: question/deploy-checklist, told Wed 23 Dec on Mon 21 Dec; back Wed 23 Dec" "Wed 23 Dec, his last working day, comes back that day" ;;
  2027-01-10) must "Dan: question/deploy-checklist, told Sun 10 Jan on Mon 21 Dec, a day inside your leave (from Thu 24 Dec, back Mon 11 Jan); back Wed 23 Dec" "Sun 10 Jan, the day before he is back, is in his leave and comes back before he goes" ;;
  2027-01-11) must "Dan: question/deploy-checklist, told Mon 11 Jan on Mon 21 Dec; back Mon 11 Jan" "Mon 11 Jan, the day he is back, comes back that day" ;;
  esac
done
wed_9=1797969600000 # Wed 23 Dec 09:00
out=$(edit --argjson t "$wed_9" '.told += [told("question/deploy-checklist"; "Dan"; "2027-01-10"; .as_of)] | .as_of = $t' "$inputs" | forecast --words)
echo "  told Sun 10 Jan, as of Wed 23 Dec: $(grep '^  Dan: ' <<<"$out")"
must "Dan: question/deploy-checklist (nothing can check what you told them, and Wed 23 Dec is the day it comes back" "on Wed 23 Dec it is a line again, before he goes"

echo
echo "== Taken during the leave, as of Mon 28 Dec: no chance below 0, and the lines wait for him to be back"
out=$(jq '.as_of = 1798405200000' "$inputs" | forecast --words)
echo "$out" | grep -E '^When|^You.re away|^  web#90' || true
must "When you're back on Mon 11 Jan, tell" "the title says the lines wait for him"
must "You're away: these wait for you to be back." "and so does the action"
must '0% by then' "a date already behind an unanswered review has no chance"
if grep -qE -- '-[0-9]+% by then' <<<"$out"; then echo "  FAIL: a negative chance"; failed=1; else echo "  ok: no negative chance"; fi

echo
echo "== Two leaves: Ben's 85% date runs past the second, so his sentence names both"
out=$(jq '.away += [{from: "2027-01-12", back: "2027-01-18"}]' "$inputs" | forecast --words)
echo "$out" | grep -A1 '^  Ben:' || true
must "I'm away from Thu 24 Dec and back Mon 11 Jan, and from Tue 12 Jan and back Mon 18 Jan." "every leave before the date given is named"

echo
echo "== A span away that is not one: set aside, the rest still computed"
out=$(jq '.away += [{from: "2027-02-01", back: "2027-01-01"}]' "$inputs" | forecast --words)
must 'away from Mon 1 Feb back Fri 1 Jan: not a span of up to two years, so not counted' "shown as set aside"
must "Before you go on Thu 24 Dec, tell 5 people" "and the action is as before"

echo
echo "== A told date for a promise nobody waits on any more (answered, gone from the list)"
out=$(jq '.promises |= map(select(.id != "question/cache-design"))' "$inputs" | forecast --words)
echo "$out" | sed '/^Every promise/,$d' | head -3
must 'question/cache-design, told Fay Wed 13 Jan: Fay does not wait on it now' "it is shown as set aside"
must '  Ana: tools#141' "and every other line is still there"

echo
echo "== Ben's review listed twice, the second time with a later start"
out=$(jq '.promises += [.promises[] | select(.id == "web#88") | .since.at += 3600000]' "$inputs" | forecast --words)
must 'web#88, for Ben: listed 2 times with different details' "it is shown as wrong"
must '  Ana: tools#141' "and every other line is still there"
must '  Ben: web#88' "and Ben still has his line"

echo
echo "== Ben and Hal both wait on web#88: two promises, each told on its own"
two=$(jq '.promises += [.promises[] | select(.id == "web#88") | .person = "Hal" | .name = "Hal"]' "$inputs")
out=$(forecast --words <<<"$two" | action)
must_not 'listed 2 times' "not set aside: two people are two promises"
must '  Ben: web#88' "Ben has his line"
must '  Hal: web#88' "and Hal has his"
out=$(edit '.told += [told("web#88"; "Ben"; "2027-01-29"; .as_of)]' <<<"$two" | forecast --words | action)
must_not '  Ben: web#88' "telling Ben clears Ben"
must '  Hal: web#88' "and not Hal, who has not been told"

echo
echo "== Ben is told Fri 29 Jan, then asks again in the same wait: the telling holds"
out=$(edit '.told += [told("web#88"; "Ben"; "2027-01-29"; (.as_of - 7200000))] | .promises |= map(if .id == "web#88" then .asked_again = 1797793200000 else . end)' "$inputs" | forecast --words)
echo "$out" | grep '^  web#88' || true
must_not '  Ben: web#88 (' "no line: what he told holds for the same wait"
must 'told Fri 29 Jan on Mon 21 Dec, asked again on Mon 21 Dec' "shown with when Ben asked again"
echo "   ... and when a new wait begins after he reviewed, the old telling does not count for it"
out=$(edit '.told += [told("web#88"; "Ben"; "2027-01-29"; (.as_of - 7200000))] | .as_of as $now | .promises |= map(if .id == "web#88" then .since.at = ($now - 3600000) else . end)' "$inputs" | forecast --words)
echo "$out" | grep '^  Ben: ' || true
must '  Ben: web#88' "Ben is a line again"
must 'told Fri 29 Jan on Mon 21 Dec for an earlier request' "and the earlier telling is shown as that"

echo
echo "== A date told a day after the forecast's moment is not known yet"
out=$(edit '.told += [told("web#88"; "Ben"; "2027-01-29"; (.as_of + 86400000))]' "$inputs" | forecast --words)
must '  Ben: web#88' "Ben's line stays: that date was told after this forecast's moment"

verdict
