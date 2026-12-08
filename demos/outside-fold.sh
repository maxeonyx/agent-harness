#!/usr/bin/env bash
# What the harness knows of an outside thing, read by code with its source
# and time, on the test brain `outside` (dev/drive.mjs). Its machine's limb
# is crates/limb-machine/examples/reader-limb.rs, whose scripted `reader`
# set reads `github.com` and states each line of an inbox file as code
# reading GitHub would. It states a reading of pull request 12 and a
# sweep that confirms it, and /view shows the thing's Known with its
# `as_of`; then a sweep that finds GitHub signed out, and the thing shows
# `stale: Unseen` since then; then the brain restarts, and shows the same.
# Free: no model is called.
set -euo pipefail
cd "$(dirname "$0")/.."
drive() { node dev/drive.mjs "$1" --brain outside "${@:2}"; }
at=.drive.ignore/outside
trap 'drive down' EXIT
drive down --wipe

cargo build -q --release -p harness-limb-machine --example reader-limb
mkdir -p "$at/limbs"
ln -sf "$PWD/target/release/examples/reader-limb" "$at/limbs/harness-limb"
inbox=$PWD/$at/inbox.jsonl
: >"$inbox"
reader=$(jq -cn --arg inbox "$inbox" '{reads: [{source: "github.com", every: 600000}], inbox: $inbox}')
up() { drive up scripted --limbs "$PWD/$at/limbs" --offer "reader=$reader" >/dev/null; }

view() {
  local port
  port=$(cat "$at/port")
  curl -sk "https://127.0.0.1:$port/view" |
    jq '.rows.harness.Harness.outside'
}
# The thing's row, once `test` holds of it.
until_known() {
  for _ in $(seq 100); do
    if view | jq -e ".known[0].known | $1" >/dev/null 2>&1; then
      view | jq '.known'
      return
    fi
    sleep 0.2
  done
  echo "timed out waiting for: $1" >&2
  view >&2
  exit 1
}
at_ms() { date +%s%3N; }
when() { TZ=Pacific/Auckland date -d "@$(($1 / 1000))" '+%H:%M:%S NZT'; }

pr='{source: "github.com", kind: "pr", name: "octo-org/widgets#12"}'
say() { jq -cn "$1" >>"$inbox"; }

echo "== The reader reads pull request 12, and a sweep confirms it"
up
say "{reading: {thing: \"github.com/pr:octo-org/widgets#12\", says: {
  name: \"#12\", title: \"Retry a failed load\", url: \"https://github.com/octo-org/widgets/pull/12\",
  state: \"review requested\", whose: {Person: {source: \"github.com\", name: \"sam-example\"}},
  parties: [{who: {source: \"github.com\", name: \"maxeonyx\"}, relation: \"author\", since: null},
            {who: {source: \"github.com\", name: \"sam-example\"}, relation: \"review requested\", since: null}],
  failing: false, ended: null, due: null, not_before: null,
  details: [{label: \"checks\", value: \"14/14\", tone: null}]}}}"
sleep 1
say "{sweep: {source: \"github.com\", outcome: {Read: {confirmed: [$pr]}}, turned: true}}"
known=$(until_known '.as_of > .read_at')
echo "$known" | jq -c '.[] | {thing, state: .known.says.state, whose: .known.says.whose, read_at: .known.read_at, as_of: .known.as_of, stale: .known.stale}'
echo "read at $(when "$(echo "$known" | jq '.[0].known.read_at')"), unchanged as of $(when "$(echo "$known" | jq '.[0].known.as_of')")"

echo
echo "== GitHub's login expires: the next sweep cannot read it"
sleep 1
say '{sweep: {source: "github.com", outcome: {Unseen: {SignedOut: "gh: Bad credentials (HTTP 401)"}}, turned: true}}'
unseen=$(until_known '.stale.Unseen != null')
echo "$unseen" | jq -c '.[] | {thing, as_of: .known.as_of, stale: .known.stale}'
echo "unseen since $(when "$(echo "$unseen" | jq '.[0].known.stale.Unseen.since')")"
before=$(view)

echo
echo "== The brain restarts onto the same database"
drive down >/dev/null
up
after=$(until_known '.stale.Unseen != null')
echo "$after" | jq -c '.[] | {thing, as_of: .known.as_of, stale: .known.stale}'
if diff <(echo "$before" | jq -S .) <(view | jq -S .); then
  echo "the same rows as before the restart"
else
  echo "the rows changed across the restart" >&2
  exit 1
fi
