# What the owed demos share: a scratch brain whose machine limb is the
# reader stand-in (crates/limb-machine/examples/reader-limb.rs), granted
# `github.com` and a tracker `tracker.example`, and ways to state readings
# into its inbox, act as Max at a tab, and print what he owes from /view.
# Source it with `brain` set; synthetic data only.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
drive() { node dev/drive.mjs "$1" --brain "$brain" "${@:2}"; }
at=.drive.ignore/$brain
trap 'drive down >/dev/null 2>&1 || true' EXIT
drive down --wipe >/dev/null 2>&1 || true

nice -n 19 cargo build -q --release -p harness-limb-machine --example reader-limb
nice -n 19 cargo build -q --release -p harness-brain --example act
mkdir -p "$at/limbs"
ln -sf "$PWD/target/release/examples/reader-limb" "$at/limbs/harness-limb"
inbox=$PWD/$at/inbox.jsonl
: >"$inbox"
reader=$(jq -cn --arg inbox "$inbox" '{reads: [{source: "github.com", every: 600000}, {source: "tracker.example", every: 600000}], inbox: $inbox}')
up() { drive up scripted --limbs "$PWD/$at/limbs" --offer "reader=$reader" >/dev/null; }

# The reader stand-in states one line, as code reading the source would.
state() { jq -cn "$1" >>"$inbox"; }
# A pull request's Says: pr N TITLE STATE WHOSE [WAITS] [SINCE] [ENDED].
# WHOSE is jq: "Max", {Person: ...}, {Outside: ...}.
pr() {
  echo "{name: \"#$1\", title: \"$2\", url: \"https://github.com/octo-org/widgets/pull/$1\",
    state: \"$3\", whose: $4, parties: [], failing: false, ended: ${7:-null}, due: null,
    not_before: null, details: [], waits: ${5:-[]}, since: ${6:-null}}"
}
gh() { echo "{source: \"github.com\", name: \"$1\"}"; }
thing() { echo "github.com/pr:octo-org/widgets#$1"; }
# A reading of pull request N, and a sweep confirming it with every pull
# request read so far: one pass.
read=()
read_pr() {
  state "{reading: {thing: \"$(thing "$1")\", says: $2, changed_at: ${3:-null}}}"
  [[ " ${read[*]} " == *" $1 "* ]] || read+=("$1")
  local all
  all=$(for n in "${read[@]}"; do thing "$n"; done | jq -Rc . | jq -sc .)
  state "{sweep: {source: \"github.com\", read: $all}}"
}

port() { cat "$at/port"; }
attention() { curl -sk "https://127.0.0.1:$(port)/view" | jq '.rows.attention.Attention'; }
# For a demo about something else, the row with the line telling people
# what won't fit left out (demos/tell-before-leave.sh is its demo).
without_tell() {
  attention() { curl -sk "https://127.0.0.1:$(port)/view" | jq '.rows.attention.Attention | .lines |= map(select(.owed != "tell"))'; }
}
# What he owes, one line each: number, what, title, place, said done, stale.
owed() {
  attention | jq -r '.lines | to_entries[] | "  \(.key + 1). \(.value.owed)  \"\(.value.title)\"  place: \(.value.place | tostring)\(if .value.said_done then "  (he said done)" else "" end)\(if .value.known.stale then "  stale: \(.value.known.stale | tostring)" else "" end)\(if .value.ready | not then "  not ready" else "" end)"'
  attention | jq -r '"  taken: \(.taken // "nothing")"'
}
# Wait until the jq test $1 holds of the attention row.
until_owed() {
  for _ in $(seq 150); do
    if attention | jq -e "$1" >/dev/null 2>&1; then return; fi
    sleep 0.2
  done
  echo "timed out waiting for: $1" >&2
  attention >&2
  exit 1
}
# Max acts at a tab: `max took OWED`, `max goal NAME`... (crates/brain/examples/act.rs).
max() { "$PWD/target/release/examples/act" "$(port)" "$@"; }
check() { if eval "$1"; then echo "  ok: $2"; else echo "  FAILED: $2" >&2; exit 1; fi; }
