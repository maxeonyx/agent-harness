#!/usr/bin/env bash
# The forecast's silence means something: "every promise fits" only when
# every promise has a date its replay allows and that date fits, and no
# bad input silences the rest; and telling someone anything ends a line
# no date can check, until his last working day by the date told. On demos/forecast/inputs.json (made up; see
# demos/forecast/lib.sh), as of Mon 21 Dec 09:00, away Thu 24 Dec, back
# Mon 11 Jan. Each case edits the inputs and reads the words.
. "$(dirname "$0")/forecast/lib.sh"

only() { jq --arg id "$1" '.promises |= map(select(.id == $id)) | .told |= map(select(.promise == $id))' "$inputs"; }
fri_10=1797541200000 # Fri 18 Dec 10:00

echo "== No date can be given, and it is expected before he goes: a line as soon as it exists"
out=$(jq --argjson t "$fri_10" '.promises = [{id: "question/gus", person: "Gus", what: "your question on the logs", kind: "answer", since: {at: $t}}] | .told = []' "$inputs" |
  forecast --words)
echo "$out" | grep -E '^  (Gus|question/gus)'
must '  Gus: question/gus (no date can be given, and it is expected before you go' "a question expected Wed 23 Dec, his last working day, is a line now"
must_not 'every promise fits' "never \"fits\" without a date"

echo
echo "== Too short a history: Cleo's review has no date, so a line"
out=$(only web#90 | jq '.reviews |= .[-12:]' | forecast --words)
echo "$out" | grep -E '^  (Cleo|web#90)'
must '  Cleo: web#90 (no date can be given' "a review with no date, expected before he goes, is a line"

echo
echo "== Fay was told Wed 13 Jan, and no date can check it: no line, but not \"fits\" either"
out=$(only question/cache-design | forecast --words)
echo "$out" | sed '/^Every promise/,$d'
must 'Nothing to tell.' "telling her ended his part"
must '  Fay: question/cache-design, told Wed 13 Jan; back Wed 13 Jan' "and it is shown as told but unchecked, with the day it comes back"
must_not 'every promise fits' "never \"fits\" without a date"

echo
echo "== An ordinary week (no leave): each undated promise is one line, until he tells its holder anything"
week=$(jq '.away = []' "$inputs")
out=$(forecast --words <<<"$week" | action)
echo "$out" | grep -E '^  [A-Z][a-z]*: '
must_not '  Fay: question/cache-design (' "Fay, told Wed 13 Jan, is not told again"
told_all='.told += [{promise: "question/deploy-checklist", person: "Dan", date: null, at: .as_of}, {promise: "request/staging-access", person: "Eve", date: null, at: .as_of}, {promise: "tools#141", person: "Ana", date: "2027-01-29", at: .as_of}, {promise: "web#88", person: "Ben", date: "2027-01-29", at: .as_of}, {promise: "web#90", person: "Cleo", date: "2027-01-29", at: .as_of}]'
echo "   ... then he tells Dan and Eve he has no date yet, and Ana, Ben and Cleo Fri 29 Jan"
out=$(jq "$told_all" <<<"$week" | forecast --words | action)
echo "$out"
must 'Nothing to tell.' "nothing to tell"
must_not 'Tell these people' "and no line at all"
must '  Dan: question/deploy-checklist, told no date yet; back Thu 24 Dec' "told no date yet, Dan's question comes back when he would have expected it"
must '  Ana: tools#141, told Fri 29 Jan; back Fri 29 Jan' "what no date can check is listed, with the day it comes back"

echo
echo "== Only Cleo, told Fri 29 Jan, after her 85% date: the one case that may say \"fits\""
out=$(only web#90 | jq '.told = [{promise: "web#90", person: "Cleo", date: "2027-01-29", at: .as_of}]' | forecast --words)
echo "$out" | sed '/^Replay/,$d'
must 'Nothing to tell: every promise fits.' "every promise has a date that fits"

echo
echo "== Told a date before the 85% date: Cleo told Wed 30 Dec, 85% by the week of 11 Jan"
out=$(jq '.told += [{promise: "web#90", person: "Cleo", date: "2026-12-30", at: .as_of}]' "$inputs" | forecast --words)
echo "$out" | grep -E '^  (Cleo|web#90)'
must '  Cleo: web#90 (its 85% date is after the date expected)' "a told date is tested against the 85% date"

echo
echo "== Not told: Cleo is 75% likely by Wed 23 Dec, but a miss costs his whole leave"
out=$(forecast --words <"$inputs")
echo "$out" | grep -E '^  (Cleo|web#90)'
must '  Cleo: web#90 (its 85% date is after the date expected)' "her 85% date is after he is back, so she is told now"

echo
echo "== The leave's edges, on Dan's question (no date can check what he tells him)"
for told in 2026-12-23 2027-01-10 2027-01-11; do
  out=$(jq --arg d "$told" '.told += [{promise: "question/deploy-checklist", person: "Dan", date: $d, at: .as_of}]' "$inputs" | forecast --words)
  echo "  told $told: $(grep '^  Dan: question/deploy-checklist' <<<"$out")"
  case $told in
  2026-12-23) must "Dan: question/deploy-checklist, told Wed 23 Dec; back Wed 23 Dec" "Wed 23 Dec, his last working day, comes back that day" ;;
  2027-01-10) must "Dan: question/deploy-checklist, told Sun 10 Jan; back Wed 23 Dec" "Sun 10 Jan, the day before he is back, comes back on his last working day before he goes" ;;
  2027-01-11) must "Dan: question/deploy-checklist, told Mon 11 Jan; back Mon 11 Jan" "Mon 11 Jan, the day he is back, comes back that day" ;;
  esac
done
wed_9=1797969600000 # Wed 23 Dec 09:00
out=$(jq --argjson t "$wed_9" '.as_of = $t | .told += [{promise: "question/deploy-checklist", person: "Dan", date: "2027-01-10", at: 1797796800000}]' "$inputs" | forecast --words)
echo "  told Sun 10 Jan, as of Wed 23 Dec: $(grep '^  Dan: ' <<<"$out")"
must "Dan: question/deploy-checklist (no date can check what you told them, and Wed 23 Dec is your last working day by then)" "on Wed 23 Dec it is a line again, before he goes"

echo
echo "== Taken during the leave, as of Mon 28 Dec: no chance below 0, and the lines wait for him to be back"
out=$(jq '.as_of = 1798405200000' "$inputs" | forecast --words)
echo "$out" | grep -E '^You.re away|^  web#90'
must "You're away until Mon 11 Jan. When you're back, tell these people:" "it says the lines wait for him"
must 'Expected Wed 23 Dec, 0% by then' "a date already behind an unanswered review has no chance"
if grep -qE -- '-[0-9]+% by then' <<<"$out"; then echo "  FAIL: a negative chance"; failed=1; else echo "  ok: no negative chance"; fi

echo
echo "== Two leaves: Ben's 85% date runs past the second, so his sentence names both"
out=$(jq '.away += [{from: "2027-01-12", back: "2027-01-18"}]' "$inputs" | forecast --words)
echo "$out" | grep -A1 '^  Ben:'
must "I'm away from Thu 24 Dec and back Mon 11 Jan, and from Tue 12 Jan and back Mon 18 Jan." "every leave before the date given is named"

echo
echo "== A told date for a promise nobody waits on any more (answered, gone from the list)"
out=$(jq '.promises |= map(select(.id != "question/cache-design"))' "$inputs" | forecast --words)
echo "$out" | sed '/^Every promise/,$d'
must 'question/cache-design, told Fay Wed 13 Jan: Fay does not wait on it now' "it is shown as set aside"
must '  Ana: tools#141' "and every other line is still there"

echo
echo "== Ben's review listed twice, the second time with a later start"
out=$(jq '.promises += [.promises[] | select(.id == "web#88") | .since.at += 3600000]' "$inputs" | forecast --words)
echo "$out" | sed '/^Every promise/,$d'
must 'web#88, for Ben: listed 2 times with different details' "it is shown as wrong"
must '  Ana: tools#141' "and every other line is still there"
must '  Ben: web#88' "and Ben still has his line"

echo
echo "== Ben and Hal both wait on web#88: two promises, each told on its own"
two=$(jq '.promises += [.promises[] | select(.id == "web#88") | .person = "Hal"]' "$inputs")
out=$(forecast --words <<<"$two" | action)
must_not 'listed 2 times' "not set aside: two people are two promises"
must '  Ben: web#88' "Ben has his line"
must '  Hal: web#88' "and Hal has his"
out=$(jq '.told += [{promise: "web#88", person: "Ben", date: "2027-01-29", at: .as_of}]' <<<"$two" | forecast --words | action)
must_not '  Ben: web#88' "telling Ben clears Ben"
must '  Hal: web#88' "and not Hal, who has not been told"

echo
echo "== A date told a day after the forecast's moment is not known yet"
out=$(jq '.told += [{promise: "web#88", person: "Ben", date: "2027-01-29", at: (.as_of + 86400000)}]' "$inputs" | forecast --words)
must '  Ben: web#88' "Ben's line stays: that date was told after this forecast's moment"

verdict
