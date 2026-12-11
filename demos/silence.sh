#!/usr/bin/env bash
# The forecast's silence means something: "every promise fits" only when
# every promise has a date its replay allows and that date fits, and no
# bad input silences the rest. On demos/forecast/inputs.json (made up; see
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
echo "== Fay was told Wed 13 Jan, after he is back: no line, but not \"fits\" either"
out=$(only question/cache-design | forecast --words)
echo "$out" | sed '/^Replay/,$d'
must 'Nobody to tell now' "nobody needs telling yet"
must "CAN'T TELL YET: no date can be given; it is expected after you're back" "and it says why it is silent"
must_not 'every promise fits' "never \"fits\" without a date"

echo
echo "== Only Cleo, told Fri 29 Jan, after her 85% date: the one case that may say \"fits\""
out=$(only web#90 | jq '.told = [{promise: "web#90", date: "2027-01-29", at: .as_of}]' | forecast --words)
echo "$out" | sed '/^Replay/,$d'
must 'Nothing to tell: every promise fits.' "every promise has a date that fits"

echo
echo "== Told a date before the 85% date: Cleo told Wed 30 Dec, 85% by the week of 11 Jan"
out=$(jq '.told += [{promise: "web#90", date: "2026-12-30", at: .as_of}]' "$inputs" | forecast --words)
echo "$out" | grep -E '^  (Cleo|web#90)'
must '  Cleo: web#90 (its 85% date is after the date expected)' "a told date is tested against the 85% date"

echo
echo "== Not told: Cleo is 75% likely by Wed 23 Dec, but a miss costs his whole leave"
out=$(forecast --words <"$inputs")
echo "$out" | grep -E '^  (Cleo|web#90)'
must '  Cleo: web#90 (its 85% date is after the date expected)' "her 85% date is after he is back, so she is told now"

echo
echo "== The leave's edges, on Dan's question (no date can be given)"
for told in 2026-12-23 2027-01-10 2027-01-11; do
  out=$(jq --arg d "$told" '.told += [{promise: "question/deploy-checklist", date: $d, at: .as_of}]' "$inputs" | forecast --words)
  echo "  told $told: $(grep '^  question/deploy-checklist' <<<"$out" | sed 's/.*\. //')"
  case $told in
  2026-12-23) must "Dan: question/deploy-checklist (no date can be given, and it is expected before you go" "Wed 23 Dec, his last working day, is before he goes" ;;
  2027-01-10) must "Dan: question/deploy-checklist (no date can be given, and it is expected while you're away" "Sun 10 Jan, the day before he is back, is while he is away" ;;
  2027-01-11) must_not "Dan: question/deploy-checklist" "Mon 11 Jan, the day he is back, needs no line yet" ;;
  esac
done

echo
echo "== A told date for a promise nobody waits on any more (answered, gone from the list)"
out=$(jq '.promises |= map(select(.id != "question/cache-design"))' "$inputs" | forecast --words)
echo "$out" | sed '/^Every promise/,$d'
must 'question/cache-design, told Wed 13 Jan: nobody waits on it now' "it is shown as set aside"
must '  Ana: tools#141' "and every other line is still there"

echo
echo "== Ben's review listed twice, the second time with a later start"
out=$(jq '.promises += [.promises[] | select(.id == "web#88") | .since.at += 3600000]' "$inputs" | forecast --words)
echo "$out" | sed '/^Every promise/,$d'
must 'web#88: listed 2 times with different details' "it is shown as wrong"
must '  Ana: tools#141' "and every other line is still there"
must '  Ben: web#88' "and Ben still has his line"

echo
echo "== A date told a day after the forecast's moment is not known yet"
out=$(jq '.told += [{promise: "web#88", date: "2027-01-29", at: (.as_of + 86400000)}]' "$inputs" | forecast --words)
must '  Ben: web#88' "Ben's line stays: that date was told after this forecast's moment"

verdict
