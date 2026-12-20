#!/usr/bin/env bash
# A browser agent clicks and types on a page that records whether each
# event came from a person (`isTrusted`): first a script's own
# `el.click()`, which a site like PayPal can ignore, then the browser
# API's real clicks and typing, including inside another site's frame
# (where a reCAPTCHA box or a card field lives), a click on a covered
# button, which fails saying what covers it, and `front()`. It runs on
# the scripted model, in the harness's own headless browser, on the test
# brain `browser-trusted` (dev/drive.mjs).
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain browser-trusted "${@:2}"; }
page="file://$PWD/demos/browser-trusted/page.html"
script=$(cat <<'JS'
// The tab opens in the background: wait for it to be listed.
let open = tabs();
for (const end = Date.now() + 30000; !open.length && Date.now() < end; ) open = tabs();
const t = tab(open[0].tab);
t.waitFor('#ready');
t.eval(() => document.querySelector('#code').click());
t.click('#code');
try { t.click('#hidden'); } catch (e) { console.log('Refused: ' + e.message); }
t.fill('#name', 'Max');
const f = t.eval(() => { const r = document.querySelector('iframe').getBoundingClientRect(); return { x: r.x, y: r.y }; });
t.click(f.x + 21, f.y + 21);
t.click(f.x + 101, f.y + 21);
t.type('4242');
t.front();
// The frame reports by message, which lands a moment later.
try { t.waitFor(() => seen.some(s => s.what === 'frame field input'), 3000); } catch (e) { console.log(e.message); }
return t.eval(() => window.seen);
JS
)
mandate=$(node -e '
const [page, script] = process.argv.slice(1);
console.log(`tool tab ${JSON.stringify({ url: page })}`);
console.log(`tool browser ${JSON.stringify({ script })}`);
console.log("say Done.");' "$page" "$script")
trap 'drive down' EXIT
drive down --wipe
drive up
chat=$(drive chat browser - "$mandate")
drive settle "$chat"
drive log "$chat" --full | sed -n '/tool browser/,$p'
