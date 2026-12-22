#!/usr/bin/env bash
# The chat and its page as one scroll, with a stop at the page's top that
# holds only going up (demos/one-scroll/scroll.mjs says each scene): a
# scripted chat with a long history presents a long page, and another has
# no page; then the scenes play on a 412x915 phone by finger, on a
# 1280x900 desktop by CDP wheel events, and, where xvfb-run and xdotool are
# on PATH (`nix shell nixpkgs#xvfb-run nixpkgs#xdotool`), in a Chromium
# window wheeled by real X clicks, whose ticks reach the page in the
# browser's runs as a real wheel's do. Prints each scene's numbers, writes
# its frames as a strip into $SHOTS (default demos/one-scroll/shots.ignore),
# and fails if a scene does. Runs on the test brain `one-scroll`
# (dev/drive.mjs) on the scripted model, and leaves it serving:
# `node dev/drive.mjs down --brain one-scroll` ends it.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain one-scroll "${@:2}"; }
shots=${SHOTS:-demos/one-scroll/shots.ignore}
dir=target/one-scroll-demo
mkdir -p "$shots" "$dir"
drive up

body=$(for n in $(seq 1 24); do printf '## Section %s\n\nParagraph %s of the page: what the agent found, said at enough length that each section takes a few lines on a phone and a couple on a desktop, so the page runs well past one screen.\n\n' "$n" "$n"; done)
paged=$(drive chat chat "$dir" "long 40")
drive settle "$paged" --timeout 120 >/dev/null
for _ in 1 2 3; do drive say "$paged" "long 40" >/dev/null; drive settle "$paged" --timeout 120 >/dev/null; done
drive say "$paged" "tool write $(jq -cn --arg body "$body" '{path: "page", content: $body}')
tool present {}" >/dev/null
drive settle "$paged" --timeout 120 >/dev/null
plain=$(drive chat chat "$dir" "long 40")
drive settle "$plain" --timeout 120 >/dev/null
port=$(cat .drive.ignore/one-scroll/port)
echo "chats: paged $paged, plain $plain"

failed=0
for how in touch wheel; do node demos/one-scroll/scroll.mjs "$port" "$paged" "$plain" "$how" "$shots/$how" || failed=1; done
if command -v xvfb-run >/dev/null && command -v xdotool >/dev/null; then
  xvfb-run -a -s "-screen 0 1280x1000x24" node demos/one-scroll/scroll.mjs "$port" "$paged" "$plain" clicks "$shots/clicks" || failed=1
else
  echo "skipped the real X clicks: no xvfb-run and xdotool on PATH"
fi
echo "strips in $shots; end the brain with: node dev/drive.mjs down --brain one-scroll"
exit "$failed"
