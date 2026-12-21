#!/usr/bin/env bash
# What a node tap costs on a phone: the card opening and the map's fly
# around it, on the home brain's map, read-only. It needs the home brain
# answering on http://127.0.0.1:4320 (or $BRAIN); measure.mjs's top
# comment says what else. Each tap prints its main thread's longest task
# and frame callback, then pass or fail. `PAGE=DIR` measures another page,
# e.g. main's page built by crates/face-web/page.mjs, which fails.
set -euo pipefail
cd "$(dirname "$0")/../.."
node demos/fly-cost/measure.mjs --check ${PAGE:+--page "$PAGE"} "$@"
