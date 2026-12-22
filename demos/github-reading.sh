#!/usr/bin/env bash
# Code reading GitHub into a test brain, with no agent and no model: the
# limb's `github` set reads this repository's open pull requests, with
# Max's `gh` login, on the test brain `github` (dev/drive.mjs). /outside shows:
# - pull request 344 as a reading: its state, whose move, as of when;
# - the next projection: nothing new stated, the same reading unchanged
#   as of a later time;
# - the search dropped from the settings: every pull request held is
#   still read, by name, since a held reading that has not ended stays
#   watched;
# - a bad token: GitHub `Unseen` (signed out), last read where it was,
#   the reading still there;
# - the token restored: read again at the next try (within GitHub's poll
#   interval after the failed pass: a minute unless GitHub asks for
#   longer, plus the pass's own time), unchanged as of now, with no relaunch.
# Then the GraphQL calls and rate-limit points it used, from the limb's log.
# The token is `gh auth token`'s output, run by the limb before each pass
# and sent only in the Authorization header; while the file `$bad` exists
# the demo's token command prints `bad` instead, so the token goes bad and
# comes back with the brain and its settings untouched. Free: no model is
# called. Needs a `gh` login.
set -euo pipefail
cd "$(dirname "$0")/.."
drive() { node dev/drive.mjs "$1" --brain github "${@:2}"; }
at=.drive.ignore/github
bad=$PWD/.drive.ignore/github-token-bad
trap 'drive down --wipe >/dev/null; rm -f "$bad"' EXIT
drive down --wipe >/dev/null
rm -f "$bad"
gh auth token >/dev/null || { echo "needs a gh login: gh auth login" >&2; exit 1; }

pr=github.com/pr:maxeonyx/agent-harness#344
# A projection every 20 s, so the demo need not wait ten minutes.
search='["repo:maxeonyx/agent-harness is:pr is:open"]'
token=$(jq -cn --arg bad "$bad" '["sh", "-c", "if [ -e \"$1\" ]; then printf bad; else gh auth token; fi", "token", $bad]')
settings() { jq -cn --argjson token "$1" --argjson searches "$2" '{searches: $searches, every: 20000, token: $token}'; }
up() { drive up scripted --offer "github=$(settings "$1" "${2:-$search}")" >/dev/null; }
view() { curl -s "http://127.0.0.1:$(cat "$at/port")/outside" | jq .; }
# What it knows of outside things, once the jq test `$1` holds of it.
until_view() {
  for _ in $(seq 600); do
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
it() { jq -c --arg pr "$pr" '.known[] | select(.thing == $pr) | {thing, name: .known.says.name, title: .known.says.title, state: .known.says.state, whose: .known.says.whose, read_at: .known.read_at, as_of: .known.as_of, stale: .known.stale}'; }
read_sweep() { jq '[.sweeps[] | select(.sweep.outcome.Read) | .at] | max // 0'; }

echo "== The github set reads this repository's open pull requests"
up "$token"
out=$(until_view "[.known[].thing] | index(\"$pr\") != null")
echo "$out" | it
echo "$out" | jq -c '{readers, read: (.known | length), account: [.sweeps[].sweep.account.name]}'
first=$(echo "$out" | read_sweep)
echo "read at $(when "$(echo "$out" | it | jq .read_at)"), unchanged as of $(when "$(echo "$out" | it | jq .as_of)")"

echo
echo "== The next projection, 20 s later: nothing new is stated"
out=$(until_view "([.sweeps[] | select(.sweep.outcome.Read) | .at] | max) > $first")
echo "$out" | it
echo "read at $(when "$(echo "$out" | it | jq .read_at)") still, unchanged as of $(when "$(echo "$out" | it | jq .as_of)"); refused: $(echo "$out" | jq -c .refused)"

echo
echo "== The search is dropped: what the brain holds is still read, by name"
held=$(echo "$out" | jq '.known | length')
before=$(echo "$out" | read_sweep)
up "$token" '[]'
out=$(until_view "([.sweeps[] | select(.sweep.outcome.Read) | .at] | max) > $before")
echo "$out" | it
echo "$held held; the sweep with no search confirmed $(echo "$out" | jq '[.sweeps[] | select(.sweep.outcome.Read) | .sweep.outcome.Read.confirmed | length] | max'); stale: $(echo "$out" | jq -c '[.known[].known.stale] | unique')"

echo
echo "== The token goes bad"
touch "$bad"
out=$(until_view '.sweeps[] | select(.sweep.outcome.Unseen) | .sweep.outcome.Unseen.SignedOut != null')
echo "$out" | it
echo "signed out: $(echo "$out" | jq -r '.sweeps[] | select(.sweep.outcome.Unseen) | .sweep.outcome.Unseen.SignedOut'); last read $(when "$(echo "$out" | it | jq .stale.Unseen.last_read)"), unchanged as of $(when "$(echo "$out" | it | jq .as_of)")"

echo
echo "== The token is restored: read again at the next try"
before=$(echo "$out" | read_sweep)
rm "$bad"
restored=$(date +%s%3N)
out=$(until_view "(([.sweeps[] | select(.sweep.outcome.Read) | .at] | max) > $before) and ([.known[] | select(.thing == \"$pr\") | .known.stale] == [null])")
echo "$out" | it
echo "restored at $(when "$restored"), unchanged as of $(when "$(echo "$out" | it | jq .as_of)")"

echo
echo "== What it cost, from the limb's log"
grep -h "^github: " "$at"/state/harness/limbs/*/log | sed 's/^/  /'
