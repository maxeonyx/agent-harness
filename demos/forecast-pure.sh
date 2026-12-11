#!/usr/bin/env bash
# The forecast is a function of its inputs alone: the same inputs give the
# same bytes, whatever the time, zone or environment it runs in; the order
# the inputs list things in changes nothing; and adding a promise changes no
# other promise. Its dates are Kaplan–Meier quantiles, not random draws, so
# there is no seed to keep.
. "$(dirname "$0")/forecast/lib.sh"

one=$(forecast <"$inputs" | sha256sum)
sleep 1
two=$(TZ=America/New_York LANG=C forecast <"$inputs" | sha256sum)
echo "== Twice, a second apart, the second in another zone and locale"
echo "  $one"
echo "  $two"
out="$one"
must "${two%% *}" "same bytes"

echo
echo "== The inputs' lists reversed"
a=$(forecast <"$inputs" | jq -S 'del(.inputs)')
b=$(jq '.reviews |= reverse | .promises |= reverse | .zone |= . | .holidays |= reverse' "$inputs" | forecast | jq -S 'del(.inputs)')
out=$([ "$a" = "$b" ] && echo same)
must same "the same forecast, only the inputs' digest differs"

echo
echo "== A new promise: Gus asked a question at 08:45"
gus='{id: "question/gus", person: "Gus", what: "your question on the logs", kind: "answer", since: {at: (.as_of - 900000)}}'
c=$(jq ".promises += [$gus]" "$inputs" | forecast)
before=$(jq -S '[.promises[]]' <<<"$a")
after=$(jq -S '[.promises[] | select(.id != "question/gus")]' <<<"$c")
out=$([ "$before" = "$after" ] && echo same)
must same "every other promise is byte for byte as it was"
out=$(jq -r '.promises[] | select(.id == "question/gus") | "\(.expected.words) \(.risk)"' <<<"$c")
echo "  Gus: expected $out"
out=$(jq -r '.inputs' <<<"$c")
must_not "$(forecast <"$inputs" | jq -r .inputs)" "the inputs' digest changed with them"

verdict
