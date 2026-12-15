#!/usr/bin/env bash
# How smoothly the home brain's map pans and zooms, on a phone and a
# desktop, in one headless Chromium, read-only (frames.mjs's top comment
# says how). Watch each gesture's frames, where the main thread's time goes
# ("gl" is the session blobs' WebGL in software, which a real GPU does
# itself), then each bar pass or fail. `PAGE=DIR` measures another page,
# e.g. main's crates/face-web/src/page, which fails.
set -euo pipefail
cd "$(dirname "$0")/../.."
node demos/map-smooth/frames.mjs --check ${PAGE:+--page "$PAGE"} "$@" 2> >(grep -v "NODE_TLS_REJECT_UNAUTHORIZED\|trace-warnings" >&2)
