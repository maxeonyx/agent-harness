#!/usr/bin/env bash
# A browser agent clicks and types on a page that records whether each
# event came from a person (`isTrusted`): first a script's own
# `el.click()`, which a site like PayPal can ignore, then the browser
# tools' real clicks and typing, including inside another site's frame
# (where a reCAPTCHA box or a card field lives), a click on a covered
# button, which fails saying what covers it, and `front`. It runs on
# the scripted model, in the harness's own headless browser, on the test
# brain `browser-trusted` (dev/drive.mjs).
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain browser-trusted "${@:2}"; }
page="file://$PWD/demos/browser-trusted/page.html"
program=$(cat <<'JS'
const tab = 't';
await wait_for({ tab, element: '#ready' });
await evaluate({ tab, script: "document.querySelector('#code').click()" });
await click({ tab, element: '#code' });
try { await click({ tab, element: '#hidden' }); } catch (e) { console.log('Refused: ' + e.message); }
await fill({ tab, element: '#name', text: 'Max' });
const f = await evaluate({ tab, script: "const r = document.querySelector('iframe').getBoundingClientRect(); return { x: r.x, y: r.y }" });
await click({ tab, x: f.x + 21, y: f.y + 21 });
await click({ tab, x: f.x + 101, y: f.y + 21 });
await type({ tab, text: '4242' });
await front({ tab });
// The frame reports by message, which lands a moment later.
await wait_for({ tab, script: "seen.some(s => s.what === 'frame field input')", timeout_ms: 3000 });
return evaluate({ tab, script: 'seen' });
JS
)
mandate=$(node -e '
const [page, program] = process.argv.slice(1);
console.log(`tool tab ${JSON.stringify({ url: page, background: "t" })} tool run ${JSON.stringify({ program })}`);
console.log("say Done.");' "$page" "$program")
trap 'drive down' EXIT
drive down --wipe
drive up
chat=$(drive chat browser - "$mandate")
drive settle "$chat"
drive log "$chat" --full | sed -n '/→ run/,$p'
