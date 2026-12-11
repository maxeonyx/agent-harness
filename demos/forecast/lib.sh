# Shared by the forecast demos: builds harness-forecast and runs it on
# demos/forecast/inputs.json, a made-up record (nobody real in it): 200
# reviews asked of Max since July (every one since the first, so the
# history is complete), three still open, three other things people wait on, his leave
# from Thu 24 Dec back Mon 11 Jan, as of Mon 21 Dec 2026 09:00 in Auckland.
set -euo pipefail
root=$(git -C "$(dirname "${BASH_SOURCE[0]}")" rev-parse --show-toplevel)
inputs="$root/demos/forecast/inputs.json"
nice -n 19 cargo build -q --release -p harness-forecast --manifest-path "$root/Cargo.toml"
bin="$root/target/release/harness-forecast"

# The forecast of the inputs on stdin, as JSON (or `forecast --words`).
forecast() { nice -n 19 "$bin" "$@"; }

# jq definitions for the demos' edits: a promise, and a telling as his page
# records one, for the wait the promise shows.
defs='
def promise($id; $who; $what; $kind; $since): {id: $id, person: $who, name: $who, what: $what, kind: $kind, since: $since, asked_again: null};
def told($id; $who; $date; $at): {promise: $id, person: $who, date: $date, at: $at,
  wait: ([.promises[] | select(.id == $id and .person == $who) | .since.at // .since.before] | first // $at), words: null};
'
# edit [--arg(json) NAME VALUE]... JQ [FILE]: FILE (or stdin) edited by JQ, with `defs`.
edit() {
  local args=()
  while [[ $1 == --* ]]; do args+=("$1" "$2" "$3") && shift 3; done
  jq "${args[@]}" "$defs $1" "${@:2}"
}

failed=0
# must TEXT WHAT: TEXT appears in $out.
must() {
  if grep -qF -- "$1" <<<"$out"; then echo "  ok: $2"; else echo "  FAIL: $2 (no \"$1\")"; failed=1; fi
}
# must_not TEXT WHAT: TEXT does not appear in $out.
must_not() {
  if grep -qF -- "$1" <<<"$out"; then echo "  FAIL: $2 (found \"$1\")"; failed=1; else echo "  ok: $2"; fi
}
# The action's part of the words: everything before "Every promise".
action() { sed '/^Every promise:/,$d'; }
verdict() {
  if [ "$failed" = 0 ]; then echo "PASS"; else echo "FAILED"; exit 1; fi
}
