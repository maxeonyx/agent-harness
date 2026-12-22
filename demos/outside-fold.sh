#!/usr/bin/env bash
# What the harness knows of an outside thing, read by code with its source
# and time, on the test brain `outside` (dev/drive.mjs). Its machine's limb
# is crates/limb-machine/examples/reader-limb.rs, whose scripted `reader`
# set offers to read `github.com` and states each line of an inbox file as
# code reading GitHub would. Step by step, /outside shows:
# - a reading of pull request 12 and two sweeps that confirm it: unchanged
#   as of the second;
# - a sweep that finds GitHub signed out: `stale: Unseen`, last read at the
#   second sweep, still unchanged as of it;
# - a reading the brain cannot parse, then a sweep that finds that new
#   state: `stale: Untaken`, never shown as fresh;
# - the reading it holds, stated again, then a sweep that does not list the
#   PR: the restated reading is skipped and counted (`skipped` in the
#   source's `health`), the refusal that says why the new state was not taken
#   stays, and the PR is marked `Unwatched`, never fresh;
# - a reading of a state the source changed before the one held: skipped,
#   the held state unchanged; then a newer one and its sweep: fresh again;
# - a second pull request, then a pass that cannot read it: only it is
#   marked `Unread` with GitHub's cause, keeping its reading, while the
#   first stays fresh;
# - the link cut while the reader reads: `read_at` is when the reader saw
#   it, not when the brain got it;
# - a sweep that reads the PR but reports two search results GitHub would
#   not show: the source's `health` lists them (partly seen), and the PR
#   stays fresh;
# - a transcript's watermark with the two sayings it passes, and a person
#   Max states at the page;
# - the brain restarting onto the same database: the same rows;
# - a second source, swept every 4 s, whose sweep falls due while the brain
#   is down: `Late` from its last sweep as soon as the brain is back, until
#   the next sweep lands.
# Free: no model is called. Needs Chromium, for `drive.mjs page`.
set -euo pipefail
cd "$(dirname "$0")/.."
drive() { node dev/drive.mjs "$1" --brain outside "${@:2}"; }
at=.drive.ignore/outside
trap 'drive down' EXIT
drive down --wipe

cargo build --locked -q --release -p harness-limb-machine --example reader-limb
mkdir -p "$at/limbs"
ln -sf "$PWD/target/release/examples/reader-limb" "$at/limbs/harness-limb"
inbox=$PWD/$at/inbox.jsonl
: >"$inbox"
reader=$(jq -cn --arg inbox "$inbox" '{reads: [{source: "github.com", every: 600000}, {source: "claude-code.demo-box", every: 600000}, {source: "tracker.example", every: 4000}], inbox: $inbox}')
up() { drive up scripted --limbs "$PWD/$at/limbs" --offer "reader=$reader" >/dev/null; }

view() {
  local port
  port=$(cat "$at/port")
  curl -s "http://127.0.0.1:$port/outside" | jq .
}
# What it knows of outside things, once the jq test `$1` holds of it.
until_view() {
  for _ in $(seq 100); do
    if view | jq -e "$1" >/dev/null 2>&1; then
      view
      return
    fi
    sleep 0.2
  done
  echo "timed out waiting for: $1" >&2
  view >&2
  exit 1
}
when() { TZ=Pacific/Auckland date -d "@$(($1 / 1000))" '+%H:%M:%S NZT'; }
say() { jq -cn "$1" >>"$inbox"; }
pr=github.com/pr:octo-org/widgets#12
known() { jq -c --arg t "${1:-$pr}" '.known[] | select(.thing == $t) | {thing, state: .known.says.state, changed_at: .known.changed_at, read_at: .known.read_at, as_of: .known.as_of, stale: .known.stale}'; }
reads() { jq -c '[.sweeps[] | select(.sweep.outcome.Read) | .at]'; }
t1=1796700000000
says() { echo "{
  name: \"#12\", title: \"Retry a failed load\", url: \"https://github.com/octo-org/widgets/pull/12\",
  state: \"$1\", whose: {Person: {source: \"github.com\", name: \"sam-example\"}},
  parties: [{who: {source: \"github.com\", name: \"maxeonyx\"}, relation: \"author\", since: null},
            {who: {source: \"github.com\", name: \"sam-example\"}, relation: \"$2\", since: null}],
  failing: false, ended: null, due: null, not_before: null,
  details: [{label: \"checks\", value: \"14/14\", tone: null}]}"; }
says_v1=$(says "review requested" "review requested")
says_v2=$(says "approved" "approved")
says_v3=$(says "merged" "approved")

echo "== The reader reads pull request 12, and two sweeps confirm it"
up
say "{reading: {thing: \"$pr\", says: $says_v1, changed_at: $t1}}"
say "{sweep: {source: \"github.com\", read: [\"$pr\"]}}"
first=$(until_view '.sweeps | length == 1' | reads)
sleep 1
say "{sweep: {source: \"github.com\", read: [\"$pr\"]}}"
out=$(until_view "[.sweeps[].at] != $first")
echo "$out" | known
echo "$out" | jq -c '{readers}'
second=$(echo "$out" | jq '.sweeps[0].at')
echo "first sweep $(when "$(echo "$first" | jq '.[0]')"), second $(when "$second"), unchanged as of $(when "$(echo "$out" | jq '.known[0].known.as_of')")"

echo
echo "== GitHub's login expires: the next sweep cannot read it"
sleep 1
say '{sweep: {source: "github.com", unseen: {SignedOut: "gh: Bad credentials (HTTP 401)"}}}'
out=$(until_view '.known[0].known.stale.Unseen != null')
echo "$out" | known
echo "signed out; last read $(when "$(echo "$out" | jq '.known[0].known.stale.Unseen.last_read')"), unchanged as of $(when "$(echo "$out" | jq '.known[0].known.as_of')")"

echo
echo "== GitHub is back and the PR changed, but the brain cannot parse the new reading"
sleep 1
say "{reading: {thing: \"$pr\", says: {state: \"approved\"}}}"
say "{sweep: {source: \"github.com\", read: [\"$pr\"]}}"
out=$(until_view '.known[0].known.stale.Untaken != null')
echo "$out" | known
echo "$out" | jq -c '.refused[]'

echo
echo "== The reading the brain holds, stated again, then a sweep that does not list the PR"
read_at=$(echo "$out" | jq '.known[0].known.read_at')
say "{reading: {thing: \"$pr\", says: $says_v1, changed_at: $t1}}"
say '{sweep: {source: "github.com", read: []}}'
out=$(until_view '.known[0].known.stale == "Unwatched"')
echo "$out" | known
echo "$out" | jq -c '.refused[]'
echo "$out" | jq -c '{skipped: (.health[] | select(.source == "github.com") | .skipped)}'
echo "read_at before $(when "$read_at"), after $(when "$(echo "$out" | jq '.known[0].known.read_at')")"

echo
echo "== GitHub answers with a state older than the one held, then with the newer one"
say "{reading: {thing: \"$pr\", says: $says_v2, changed_at: $((t1 - 60000))}}"
out=$(until_view '.health[] | select(.source == "github.com") | .skipped == 2')
echo "$out" | known
echo "$out" | jq -c '{skipped: (.health[] | select(.source == "github.com") | .skipped)}'
say "{reading: {thing: \"$pr\", says: $says_v2, changed_at: $((t1 + 60000))}}"
say "{sweep: {source: \"github.com\", read: [\"$pr\"]}}"
out=$(until_view '(.known[0].known.says.state == "approved") and (.known[0].known.stale == null)')
echo "$out" | known
echo "$out" | jq -c '{refused}'

echo
echo "== A second PR, then a pass that reads the first and is refused the second"
pr13=github.com/pr:octo-org/widgets#13
say "{reading: {thing: \"$pr13\", says: $(says "review requested" "review requested" | sed 's/#12/#13/; s|pull/12|pull/13|'), changed_at: $t1}}"
say "{sweep: {source: \"github.com\", read: [\"$pr\", \"$pr13\"]}}"
until_view "[.known[] | select(.thing == \"$pr13\") | .known.stale] == [null]" >/dev/null
say "{sweep: {source: \"github.com\", read: [\"$pr\"], unread: {\"$pr13\": {Forbidden: \"Resource protected by organization SAML enforcement.\"}}}}"
out=$(until_view "[.known[] | select(.thing == \"$pr13\") | .known.stale.Unread] != [null]")
echo "$out" | known
echo "$out" | known "$pr13"

echo
echo "== The link is cut for 5 s while the reader reads the PR merged"
pid=$(cat "$at/pid")
kill -STOP "$pid"
stated=$(date +%s%3N)
say "{reading: {thing: \"$pr\", says: $says_v3, changed_at: $((t1 + 120000))}}"
say "{sweep: {source: \"github.com\", read: [\"$pr\"]}}"
sleep 5
resumed=$(date +%s%3N)
kill -CONT "$pid"
out=$(until_view '(.known[0].known.says.state == "merged") and (.known[0].known.stale == null)')
echo "$out" | known
read_at=$(echo "$out" | jq '.known[0].known.read_at')
echo "stated on the limb after $(when "$stated"), the brain took it in after $(when "$resumed"), read_at $(when "$read_at")"
[ "$read_at" -lt "$resumed" ] || { echo "read_at is the brain's intake time" >&2; exit 1; }

echo
echo "== A sweep reads the PR, but GitHub withholds two results of a search"
say "{sweep: {source: \"github.com\", read: [\"$pr\", \"$pr13\"], withheld: [{asked: \"review requested of the account\", count: 2, why: \"Resource protected by organization SAML enforcement\"}]}}"
out=$(until_view '.health[] | select(.source == "github.com") | .withheld | length == 1')
echo "$out" | jq -c '.health[] | select(.source == "github.com")'
echo "$out" | known
echo "$out" | jq -e '[.known[] | select(.thing | startswith("github.com/")) | .known.stale] | all(. == null)' >/dev/null ||
  { echo "a withheld result marked a thing" >&2; exit 1; }
echo "github.com partly seen; every thing it holds still fresh"

echo
echo "== A transcript's watermark with two of Max's sayings, and a person Max states"
say '{tail: {log: "claude-code.demo-box/session:0f1e2d3c", said: [
  {words: "Can you check 12?", at: 1796700000000, entry: "u1"},
  {words: "Sam is sam-example on GitHub.", at: 1796700060000, entry: "u2"}]}}'
until_view '.tails | length == 1' >/dev/null
drive page eval "import(document.querySelector('script[type=module]').src.replace(/[^/]*\$/, 'tab.js'))
  .then(m => m.act(at => ({Person: {id: at + '.0', name: 'Sam', handles: [{source: 'github.com', name: 'sam-example'}]}})))" >/dev/null
out=$(until_view '.people | length == 1')
echo "$out" | jq -c '{tails, people, sayings}'
before=$(view)

echo
echo "== The brain restarts onto the same database"
drive down >/dev/null
up
after=$(until_view '(.people | length == 1) and (.readers | length == 3)')
echo "$after" | known
if diff <(echo "$before" | jq -S .) <(echo "$after" | jq -S .); then
  echo "the same rows as before the restart"
else
  echo "the rows changed across the restart" >&2
  exit 1
fi

echo
echo "== A source swept every 4 s; its sweep falls due while the brain is down"
issue=tracker.example/issue:7
say "{reading: {thing: \"$issue\", says: {name: \"#7\", title: \"Flaky upload\", url: null, state: \"open\", whose: {Person: {source: \"tracker.example\", name: \"maxeonyx\"}}, parties: [], failing: false, ended: null, due: null, not_before: null, details: []}}}"
say "{sweep: {source: \"tracker.example\", read: [\"$issue\"]}}"
out=$(until_view "[.known[] | select(.thing == \"$issue\") | .known.stale] == [null]")
echo "$out" | known "$issue"
drive down >/dev/null
sleep 5
up
out=$(until_view "[.known[] | select(.thing == \"$issue\") | .known.stale.Late] | length == 1 and .[0] != null")
echo "$out" | known "$issue"
echo "last swept $(when "$(echo "$out" | jq ".known[] | select(.thing == \"$issue\") | .known.stale.Late.last_swept")"), late as soon as the brain is back"
say "{sweep: {source: \"tracker.example\", read: [\"$issue\"]}}"
out=$(until_view "[.known[] | select(.thing == \"$issue\") | .known.stale] == [null]")
echo "$out" | known "$issue"
