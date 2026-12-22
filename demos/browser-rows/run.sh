#!/usr/bin/env bash
# A browser agent does one chore in a list of rows that look alike: seven
# rows set and saved, two deleted through a menu every row shares, one
# archived through the browser's own confirm. Prints what the server then
# holds against what was asked, and what it cost: requests, tokens, time.
#
#   demos/browser-rows/run.sh [RUNS]    (HARNESS_BUILD=DIR for another build, LOGIN=DB for another login)
set -euo pipefail
cd "$(dirname "$0")/../.."
brain=${BRAIN:-browser-rows}
drive() { node dev/drive.mjs "$1" --brain "$brain" "${@:2}"; }
port=${SITE_PORT:-4781}
node demos/browser-rows/site.mjs "$port" > "target/$brain-site.log" 2>&1 &
site=$!
trap 'kill $site; drive down' EXIT
drive down --wipe
drive up "${MODEL:-sonnet}" ${LOGIN:+--login "$LOGIN"}
view=http://127.0.0.1:$(cat ".drive.ignore/$brain/port")/view
for _ in $(seq "${1:-1}"); do
  curl -s "http://127.0.0.1:$port/reset" > /dev/null
  chat=$(drive chat browser - "$(sed "s/PORT/$port/" demos/browser-rows/mandate.md)")
  from=$(date +%s)
  drive settle "$chat" --timeout 600
  echo "== $(($(date +%s) - from)) s"
  drive log "$chat" --full
  curl -s "$view" | jq -c --arg id "$chat" '.rows[] | .Task // empty | select(.id == $id) | {usage, cost, requests, context} | with_entries(select(.value != null))'
  curl -s "http://127.0.0.1:$port/state"
  echo
done
