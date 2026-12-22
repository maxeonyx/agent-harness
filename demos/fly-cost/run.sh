#!/usr/bin/env bash
# What a card's flight costs, on a desktop and on a phone: a chat opened,
# closed, opened again and left for another, and a new agent landing, on the
# home brain's map, read-only. It needs the home brain answering on
# http://127.0.0.1:4320 (or $BRAIN); measure.mjs's top comment says what
# each number is. It fails if a flight's longest task is over a frame on the
# desktop or 50 ms on the phone, or draws any of a log. `PAGE=DIR` measures
# another page, built by crates/face-web/page.mjs.
set -euo pipefail
cd "$(dirname "$0")/../.."
node demos/fly-cost/measure.mjs --check ${PAGE:+--page "$PAGE"} "$@"
