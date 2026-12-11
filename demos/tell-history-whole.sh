#!/usr/bin/env bash
# The forecast dates reviews only from a history the reader says is whole:
# on a scratch brain whose reader stand-in states made-up GitHub readings
# (demos/owed-lib.sh), forty past reviews of Max's and two open ones. While
# the reader's sweeps say nothing of since when they hold every review
# asked of him, each open review says why it has no date and nothing is
# checked with the others; once a sweep says since when, what he has done
# and the check's replay are shown; a later sweep that cannot say takes it
# back.
# Free: no model is called.
brain=tell-history-whole
source "$(dirname "$0")/owed-lib.sh"
nice -n 19 cargo build -q --release --bins --example act
up

now=$(($(date +%s) * 1000))
hour=3600000
morning() { echo $(($(date -d "$(date -d "-$1 days" +%F) 08:00" +%s) * 1000)); }
pr_hist() {
  local parties
  parties=$(printf '%s\n' "${@:7}" | jq -sc .)
  jq -cn --argjson p "$parties" "$(pr "$1" "$2" "$3" "$4" "$5" null "$6") | .parties = \$p"
}
party() { jq -cn --arg who "$1" --arg rel "$2" --argjson since "$3" '{who: {source: "github.com", name: $who}, relation: $rel, since: $since}'; }
tell() { attention | jq -r "$1"; }
# A sweep of every pull request read so far, saying since when the history is whole (jq: null or ms).
sweep() {
  local all
  all=$(for n in "${read[@]}"; do thing "$n"; done | jq -Rc . | jq -sc .)
  state "{sweep: {source: \"github.com\", read: $all, complete_since: $1}}"
}

echo "== Readings: forty past reviews, and Ana's and Ben's open"
n=0
for ago in $(seq 3 70); do
  (($(date -d "-$ago days" +%u) <= 5)) || continue
  ((n < 40)) || break
  n=$((n + 1))
  asked=$(morning "$ago")
  answered=$((asked + (1 + n % 4) * hour))
  oldest=$asked # the loop walks back in time
  says=$(pr_hist $((100 + n)) "Old change $n" merged '{"Outside": {"source": "github.com", "name": "sam"}}' '[]' '{"Done": null}' \
    "$(party sam author null)" "$(party max asked "$asked")" "$(party max "reviewed: approved" "$answered")")
  read_pr $((100 + n)) "$(jq -cn "$says")" $((answered + hour))
done
for who in ana:61 ben:62; do
  name=${who%:*} num=${who#*:}
  asked=$((now - (num - 59) * hour / 4))
  read_pr "$num" "$(jq -cn "$(pr_hist "$num" "Change $num" "review requested" '"Max"' "[$(gh "$name")]" null \
    "$(party "$name" author null)" "$(party max asked "$asked")")")" "$asked"
done
until_owed '.tell.people | length == 2'
tell '.tell.people[] | "  \(.name): \(.promises[0].why)"'
check "[[ \$(tell '.tell.people[0].promises[0].why') == *'has not yet said since when it holds every review'* ]]" "with no claim from the reader, no review is dated, and each says why"
check "[[ \$(tell '.tell.title') == *'(no review can be dated until your closed reviews are read)'* ]]" "the title says so"

echo
echo "== The reader's sweep says its readings hold every review asked of him since the first"
since=$((oldest - 24 * hour))
sweep "$since"
until_owed '.tell.open_only == false'
tell '.tell | (.people[] | "  \(.name): \(.promises[0].why)"), (.alone[] | "  \(.name): \(.together)"), "  \(.bound)"'
check "[[ \$(tell '.tell.bound') == 'Checked with the others against the most you have done in a run of your working days'* ]]" "what he has done is measured from the history and shown, with the check's replay"
check "[[ \$(tell '[.tell.people[].promises[].why, .tell.alone[].why] | join(\" \")') != *'has not yet said'* ]]" "and no review says the history is not known whole"

echo
echo "== A later sweep cannot say since when: the history is not known whole again"
sweep null
until_owed '.tell.open_only == true'
check "[[ \$(tell '.tell.people[0].promises[0].why') == *'has not yet said since when it holds every review'* ]]" "the newest sweep that read GitHub decides"
echo "PASS"
