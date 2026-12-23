#!/usr/bin/env bash
# An agent in the role browser-max asks for a tab in Max's Edge and gets
# one in his profile's view, beside the tab he has open there; an agent in
# browser-kibra, whose keeper is not there, gets the reason in band. Max's
# Edge is a stand-in here: fake-keeper.mjs speaks the Edge keeper's
# protocol (crates/edge) on a Unix socket, over a browser of its own, and
# bin/ssh, first on the brain's PATH, takes `ssh fake-pc harness-edge
# connect` to it. Kibra's set goes to a host that doesn't exist, through
# the real ssh. Runs on the test brain `edge` (dev/drive.mjs), every role
# on Sonnet at low effort (MODEL=… for another).
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain edge "${@:2}"; }
at=.drive.ignore/edge
dir=$PWD/target/edge-demo
rm -rf "$dir"
mkdir -p "$dir"
export FAKE_KEEPER=$dir/keeper.sock PATH=$PWD/demos/edge-client/bin:$PATH
node demos/edge-client/fake-keeper.mjs "$FAKE_KEEPER" ready > "$dir/keeper.log" 2>&1 &
keeper=$!
trap 'drive down; kill $keeper' EXIT
until [ -S "$FAKE_KEEPER" ]; do sleep 0.2; done
drive down --wipe
drive up "${MODEL:-sonnet/low}" \
  --browser 'browser:max=keeper:fake-pc/maxeonyx@gmail.com' \
  --browser 'browser:kibra=keeper:no-keeper.invalid/Kibra'
port=$(cat "$at/port")
c() { curl -sS "http://127.0.0.1:$port$1"; }
mandate='Open a tab of your own at https://example.com, then with one script list every tab you can use (its name, whose, title, url). Pass your tab to Max, and say what you found in one short paragraph.'

for role in browser-max browser-kibra; do
  echo "== Max starts a $role chat: $mandate"
  chat=$(drive chat "$role" - "$mandate")
  drive settle "$chat" --timeout 180 || true
  drive log "$chat" --full
  echo
done

echo "== What the keeper saw"
cat "$dir/keeper.log"
