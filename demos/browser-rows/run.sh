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
for _ in $(seq "${1:-1}"); do
  curl -s "http://127.0.0.1:$port/reset" > /dev/null
  said=$(grep -c "responded," ".drive.ignore/$brain/brain.log" || true)
  chat=$(drive chat browser - "$(sed "s/PORT/$port/" demos/browser-rows/mandate.md)")
  from=$(date +%s)
  drive settle "$chat" --timeout 600
  echo "== $(($(date +%s) - from)) s"
  drive log "$chat" --full
  grep "responded," ".drive.ignore/$brain/brain.log" | tail -n "+$((said + 1))" \
    | sed 's/.*(\(.*\) in, \(.*\) cached, \(.*\) out).*/\1 \2 \3/' \
    | awk '{ i += $1; c += $2; o += $3 } END { print "== " NR " requests: " i " tokens in, " c " cached, " o " out" }'
  curl -s "http://127.0.0.1:$port/state"
  echo
done
