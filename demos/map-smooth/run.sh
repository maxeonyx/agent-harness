#!/usr/bin/env bash
# How smoothly the home brain's map pans and zooms, on a phone and a
# desktop, in one headless Chromium, read-only. It needs the home brain
# answering on http://127.0.0.1:4320 (or $BRAIN), for its map and its
# wasm; frames.mjs's top comment says what else. Watch each gesture's
# frames and where the main thread's time goes, then each bar pass or
# fail; a gesture over a bar is tried again, up to three times. `PAGE=DIR`
# measures another page, e.g. main's page built by crates/face-web/page.mjs, which fails.
set -euo pipefail
cd "$(dirname "$0")/../.."
node demos/map-smooth/frames.mjs --check ${PAGE:+--page "$PAGE"} "$@"
