#!/usr/bin/env bash
# What won't fit before his leave, as one line of what he owes, on the
# scratch brain `tell-before-leave`, with the reader stand-in in place of
# GitHub and a tracker (demos/owed-lib.sh). Synthetic people and things;
# dates are relative to now, so it runs on any day. No model is called.
# - Readings alone: 40 reviews of his from open pull requests, each
#   answered within hours; Ana asked him to review #61 half an hour ago;
#   Ben waits on an answer on #62; Cleo asked him to review #63 six
#   weekdays ago; a different ben, on the tracker, waits on T-7. He says he
#   is away from ten days on.
# - One line appears: "Before you go on …, tell 4 people: 4 you can't give
#   a date yet (no review can be dated until your closed reviews are
#   read)": the reader reads only open pull requests, so his history leaves
#   out the quick reviews, and nothing is dated from it. Each person is
#   there with why.
# - He told Dan about #64 before the reader saw Dan waiting: kept, and when
#   the reading lands Dan is not in the line.
# - He takes the line and sends Ben his sentence as written: Ben leaves,
#   the sentence is kept, and the tracker's ben, another person, stays.
# - He gives Ana a date already over: kept, and she stays, with that said.
# - He gives Cleo a date inside his leave: kept, she leaves, and it is said;
#   she asks again, and his telling holds.
# - Readings say Ana's and Cleo's reviews are done, and he tells the
#   tracker's ben: nobody is left, and the line leaves.
# - He takes the line while there is none (as a record from a build whose
#   forecast differed would hold): kept, and the brain relaunches on it.
# Each check fails with its rule removed: without `State::tell` in what he
# owes no line appears; with `Told` refused for a wait not yet read, Dan's
# telling is refused; keyed by bare name, the tracker's ben leaves with Ben;
# with a re-request starting a new wait, Cleo comes back; with `Took` of
# the line checked against the forecast, the last take is refused.
brain=tell-before-leave
source "$(dirname "$0")/owed-lib.sh"
nice -n 19 cargo build -q --release --bins --example act
up

now=$(($(date +%s) * 1000))
hour=3600000
# 08:00 here, N days ago, in milliseconds.
morning() { echo $(($(date -d "$(date -d "-$1 days" +%F) 08:00" +%s) * 1000)); }
# A pull request's Says with its review history: pr_hist N TITLE STATE WHOSE WAITS ENDED PARTY...
pr_hist() {
  local parties
  parties=$(printf '%s\n' "${@:7}" | jq -sc .)
  jq -cn --argjson p "$parties" "$(pr "$1" "$2" "$3" "$4" "$5" null "$6") | .parties = \$p"
}
party() { jq -cn --arg who "$1" --arg rel "$2" --argjson since "$3" '{who: {source: "github.com", name: $who}, relation: $rel, since: $since}'; }
tell() { attention | jq -r "$1"; }
names() { tell '[.tell.people[].name] | sort | join(",")'; }
# Max states FACT (jq) as his page would.
fact() { max fact "$(jq -cn "$1")" | tail -1; }
told() { # THING SOURCE NAME DATE WAIT WORDS (jq values)
  fact "{Told: {thing: $(jq -cn --arg t "$1" '$t | capture("(?<source>[^/]+)/(?<kind>[^:]+):(?<name>.+)")'), person: {source: \"$2\", name: \"$3\"}, date: $4, wait: $5, words: $6}}"
}

echo "== Readings: his review history, and four people waiting on him"
n=0
for ago in $(seq 3 70); do
  dow=$(date -d "-$ago days" +%u)
  ((dow <= 5)) || continue
  ((n < 40)) || break
  n=$((n + 1))
  asked=$(morning "$ago")
  answered=$((asked + (1 + n % 4) * hour))
  says=$(pr_hist $((100 + n)) "Old change $n" merged '{"Outside": {"source": "github.com", "name": "sam"}}' '[]' '{"Done": null}' \
    "$(party sam author null)" "$(party max asked "$asked")" "$(party max "reviewed: approved" "$answered")")
  read_pr $((100 + n)) "$(jq -cn "$says")" $((answered + hour))
done
echo "  $n past reviews, each answered within four hours"
ana=$((now - hour / 2))
read_pr 61 "$(jq -cn "$(pr_hist 61 "Tidy the parser" "review requested" '"Max"' "[$(gh ana)]" null \
  "$(party ana author null)" "$(party max asked "$ana")")")" "$ana"
ben=$((now - 2 * hour))
read_pr 62 "$(pr 62 "Which reader owns retries?" "commented" '"Max"' "[$(gh ben)]" $ben)" $ben
cleo=$(morning "$(for d in $(seq 1 12); do (($(date -d "-$d days" +%u) <= 5)) && echo "$d"; done | sed -n 6p)")
cleo_says() { pr_hist 63 "Split the limb" "$1" "$2" "$3" null "$(party cleo author null)" "$(party max asked "$cleo")" "${@:4}"; }
read_pr 63 "$(jq -cn "$(cleo_says "review requested" '"Max"' "[$(gh cleo)]")")" "$cleo"
t7='tracker.example/issue:T-7'
state "{reading: {thing: \"$t7\", says: ($(pr 7 "Export the audit log" open '"Max"' '[{source: "tracker.example", name: "ben"}]' $((now - 3 * hour))) | .name = \"T-7\" | .url = \"https://tracker.example/T-7\"), changed_at: null}}"
state "{sweep: {source: \"tracker.example\", read: [\"$t7\"]}}"
from=$(date -d "+10 days" +%F)
back=$(date -d "+28 days" +%F)
fact "{Away: {from: \"$from\", back: \"$back\", off: \"Max\", holds: true}}"
until_owed '.tell.people | length == 4'
owed
attention | jq -r '.tell.people[] | "  \(.name): \(.promises | map("\(.what): \(.why)") | join("; "))\n    \"\(.sentence)\""'
check "[[ \$(tell '.lines[0].title') == 'Before you go on '*', tell 4 people: 4 you can'\\''t give a date yet (no review can be dated until your closed reviews are read)' ]]" "the line appears from readings alone, first, saying what the code knows"
check "[[ \$(names) == 'ana,ben,ben,cleo' ]]" "it holds Ana, Ben, the tracker's ben and Cleo"
check "[[ \$(tell '.tell.people[] | select(.name == \"cleo\") | .promises[0].why') == *'has not yet said since when it holds every review'* ]]" "each review says why it has no date"
check "[[ \$(tell '[.tell.people[].late] | any') == false && \$(tell '.tell.alone | length') == 0 ]]" "nobody is said to be late, and nothing to fit"

echo
echo "== He told Dan about #64 before the reader saw Dan waiting"
dan=$((now - 90 * 60000))
check "[[ \$(told 'github.com/pr:octo-org/widgets#64' github.com dan null null null) == included ]]" "his telling is kept, not refused"
read_pr 64 "$(pr 64 "Bump the parser" "commented" '"Max"' "[$(gh dan)]" $dan)" $dan
until_owed '[.tell.told[] | select(.name == "dan")] | length == 1'
check "[[ \$(names) == 'ana,ben,ben,cleo' ]]" "when the reading lands, Dan is not in the line"
tell '.tell.told[] | "  told, unchecked: \(.name): \(.what), \(.told); back on the list \(.back)"'

echo
echo "== He takes the line and sends Ben his sentence as written"
max took tell | tail -1
sentence=$(tell '.tell.people[] | select(.person == "github.com/ben") | .sentence')
told "$(thing 62)" github.com ben null "$ben" "$(jq -cn --arg s "$sentence" '$s')" >/dev/null
until_owed '[.tell.people[].person] | index("github.com/ben") | not'
check "[[ \$(names) == 'ana,ben,cleo' ]]" "Ben leaves the line; the tracker's ben, another person, stays"
check "[[ \$(tell '.tell.told[] | select(.person == \"github.com/ben\") | .sent') == \"\$sentence\" ]]" "the sentence he sent is kept"
check "[[ \$(tell '.taken') == tell ]]" "the line is still his to work through"

echo
echo "== He gives Ana a date already over"
told "$(thing 61)" github.com ana "\"$(date -d yesterday +%F)\"" "$ana" null >/dev/null
until_owed '.tell.people[] | select(.name == "ana") | .promises[0].told != null'
tell '.tell.people[] | select(.name == "ana") | "  ana: \(.promises[0].why); \(.promises[0].told)"'
check "[[ \$(tell '.tell.people[] | select(.name == \"ana\") | .promises[0].told') == *'a day already over when you gave it'* ]]" "kept, and shown back as already over, so she stays"

echo
echo "== He gives Cleo a date inside his leave, and then she asks again"
told "$(thing 63)" github.com cleo "\"$(date -d "+12 days" +%F)\"" "$cleo" null >/dev/null
until_owed '[.tell.told[] | select(.name == "cleo")] | length == 1'
check "[[ \$(tell '.tell.told[] | select(.name == \"cleo\") | .told') == *'a day inside your leave'* ]]" "kept, she leaves the line, and the day in his leave is said"
again=$((now - 60000))
read_pr 63 "$(jq -cn "$(cleo_says "review requested" '"Max"' "[$(gh cleo)]" "$(party max asked "$again")")")" "$again"
until_owed '[.tell.told[] | select(.name == "cleo") | .told | test("asked again")] | any'
tell '.tell.told[] | select(.name == "cleo") | "  cleo: \(.told); back on the list \(.back)"'
check "[[ \$(names) == 'ana,ben' ]]" "asked again in the same wait, his telling holds"

echo
echo "== Ana's and Cleo's reviews are done, by readings, and he tells the tracker's ben"
done_at=$((now - 30000))
read_pr 61 "$(jq -cn "$(pr_hist 61 "Tidy the parser" approved '{"Outside": {"source": "github.com", "name": "ana"}}' '[]' null \
  "$(party ana author null)" "$(party max asked "$ana")" "$(party max "reviewed: approved" "$done_at")")")" "$done_at"
read_pr 63 "$(jq -cn "$(cleo_says approved '{"Outside": {"source": "github.com", "name": "cleo"}}' '[]' "$(party max asked "$again")" "$(party max "reviewed: approved" "$done_at")")")" "$done_at"
until_owed '[.tell.people[].name] == ["ben"]'
check "[[ \$(names) == ben ]]" "a reading alone takes each out"
told "$t7" tracker.example ben null $((now - 3 * hour)) null >/dev/null
until_owed '[.lines[] | select(.owed == "tell")] | length == 0'
owed
check "[[ \$(attention | jq -r '.taken // \"nothing\"') == nothing ]]" "with nobody left, the line leaves, and his take of it with it"

echo
echo "== He takes the line while the forecast owes none, and the brain relaunches"
check "[[ \$(max took tell | tail -1) == included ]]" "kept: whether the line shows is the forecast's, never the fold's"
drive down >/dev/null
up
until_owed '[.tell.told[]] | length >= 1'
check "[[ \$(tell '[.tell.told[].name] | sort | join(\",\")') == 'ben,ben,dan' ]]" "the brain folds its whole record again, every telling with it"
echo "PASS"
