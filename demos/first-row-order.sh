#!/usr/bin/env bash
# The first row of what he owes, people waiting on him, in the order of
# when each expects it: soonest first, oldest first where dates are equal or
# unknown, the same dates the telling of what won't fit uses. On the
# scratch brain `first-row-order`, with the reader stand-in in place of
# GitHub (demos/owed-lib.sh). Synthetic people and things; no model called.
# - Readings: Ana has waited on an answer on #71 three hours, Ben on #72
#   two hours, Cleo on #73 one hour. Oldest first: Ana, Ben, Cleo.
# - He tells Ana to expect it in five days and Ben the day after
#   tomorrow. Ben is now first, then Ana, though Ana has waited longer.
#   Cleo, told nothing, has no date: after both, and the tell line holds
#   her alone.
# Fails with the rule removed: with `Line::rank` ignoring `by`, the first
# row stays Ana, Ben and the second check fails.
brain=first-row-order
source "$(dirname "$0")/owed-lib.sh"
nice -n 19 cargo build -q --release --bins --example act
up

now=$(($(date +%s) * 1000))
hour=3600000
fact() { max fact "$(jq -cn "$1")" | tail -1; }
told() { # PR NAME DATE WAIT
  fact "{Told: {thing: $(jq -cn --arg t "$(thing "$1")" '$t | capture("(?<source>[^/]+)/(?<kind>[^:]+):(?<name>.+)")'), person: $(gh "$2"), date: $3, wait: $4, words: null}}"
}
# The first row's things, in order, by number.
row() { attention | jq -r '[.lines[] | select(.place == "person" and .owed != "tell") | .known.says.name] | join(",")'; }

echo "== Readings: three people waiting on his answers"
ana=$((now - 3 * hour)) ben=$((now - 2 * hour)) cleo=$((now - hour))
read_pr 71 "$(pr 71 "Who owns the retry budget?" commented '"Max"' "[$(gh ana)]" $ana)" $ana
read_pr 72 "$(pr 72 "Is the old export still used?" commented '"Max"' "[$(gh ben)]" $ben)" $ben
read_pr 73 "$(pr 73 "Can the cache be per tenant?" commented '"Max"' "[$(gh cleo)]" $cleo)" $cleo
until_owed '[.lines[] | select(.place == "person" and .owed != "tell")] | length == 3'
owed
check "[[ \$(row) == '#71,#72,#73' ]]" "no dates yet: oldest first"

echo
echo "== He tells Ana five days, Ben the day after tomorrow"
told 71 ana "\"$(date -d "+5 days" +%F)\"" $ana >/dev/null
told 72 ben "\"$(date -d "+2 days" +%F)\"" $ben >/dev/null
until_owed '[.lines[] | select(.by != null)] | length == 2'
owed
attention | jq -r '.lines[] | select(.by != null) | "  \(.known.says.name): expected by \(.by / 1000 | strflocaltime("%a %d %b %H:%M"))"'
check "[[ \$(row) == '#72,#71,#73' ]]" "soonest expected first, then what has no date"
check "[[ \$(attention | jq -r '[.tell.people[].name] | join(\",\")') == cleo ]]" "the tell line holds only Cleo, the one with no date"
echo "PASS"
