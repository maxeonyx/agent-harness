#!/usr/bin/env bash
# His box across tabs and their store (crates/face-web/src/page/tab.js,
# box.js), driven in a real browser on the scratch brain `box-tabs`. Free:
# the scripted model. Synthetic words only. What is kept is read from the
# browser's store, which every tab shares, so:
# - A tab offline stores a stretch: every tab shows it kept. It is closed;
#   the tab still open takes it over, and the brain has it once.
# - The store takes a write but never finishes it: nothing shows kept, the
#   words stay in the field, and after 10 s one red line says the tab could
#   not store them. Another tab never shows them kept.
# - He types on while his words are being stored: what he typed stays in
#   the field, and only the stored words leave it.
# - A stretch the brain refused shows not taken in two tabs; both press
#   Send again, the second while the first is still looking (it shows
#   "sending again"), and the first is closed while its write is
#   reporting: the brain has the stretch once.
# - Two tabs, offline, each say a stretch the brain refuses; back online
#   together, both show not taken in both tabs.
# - The store throws on Send again: the stretch is still not taken, in
#   another tab, which sends it: the brain has it once.
# Each check is in the page; a failed one stops the demo.
# The browser: DRIVE_CDP (default 127.0.0.1:9226), one already running.
brain=box-tabs
set -euo pipefail
cd "$(dirname "$0")/.."
export DRIVE_CDP=${DRIVE_CDP-127.0.0.1:9226} DRIVE_HOST=${DRIVE_HOST:-localhost}
drive() { node dev/drive.mjs "$1" --brain "$brain" "${@:2}"; }
trap 'drive down >/dev/null 2>&1 || true' EXIT
drive down --wipe >/dev/null 2>&1 || true
drive up scripted >/dev/null

helpers="$(cat demos/box-helpers.js)
Object.assign(d, {
  // The next stretch this tab says starts a splitter in a role the brain
  // does not have, so the brain refuses it.
  bogus: async () => { (await d.view()).roles.find((r) => r.name === \"splitter\").id = \"0000000000000007.1.0\"; return \"the next stretch names a role the brain does not have\"; },
  down: async () => { (await d.tab()).ws.close(); return \"the link is down\"; },
  online: async () => { (await d.tab()).relink(); return \"the link is up\"; },
  ready: () => d.until(async () => (await d.view()).roles.length > 0, \"the view\"),
  // Each read of the store reports MS late, so a tab checks, then acts.
  slowReads(ms) { const was = Object.getOwnPropertyDescriptor(IDBRequest.prototype, \"onsuccess\"); Object.defineProperty(IDBRequest.prototype, \"onsuccess\", { configurable: true, get() { return was.get.call(this); }, set(f) { was.set.call(this, (e) => setTimeout(() => f(e), ms)); } }); return \"each read of the store reports \" + ms + \" ms late\"; },
  again: () => { const b = document.querySelector(\"#box .row.unsafe button[title='Send again']\"); b.click(); return \"Send again\"; },
}); \"more helpers ready\""
online='{"offline":false,"latency":0,"downloadThroughput":-1,"uploadThroughput":-1}'
offline='{"offline":true,"latency":0,"downloadThroughput":-1,"uploadThroughput":-1}'
fresh=(cdp Page.reload '{}' wait "#box textarea" eval "$helpers" eval 'd.ready()')

page=(
  wait "#box textarea" eval "$helpers" eval 'd.ready()'

  eval "'== A tab already open shows and ships what a closed tab kept'"
  tab new eval "$helpers" eval 'd.ready()'
  cdp Network.enable '{}' cdp Network.emulateNetworkConditions "$offline" eval 'd.down()'
  click "#box textarea" eval "d.set('Xray twenty four.')" key Enter
  eval "d.until(() => d.rows().includes('Xray twenty four. -> kept here') && d.field().value === '', 'tab 2, offline, stored it')"
  tab 1
  eval "d.until(() => d.rows().includes('Xray twenty four. -> kept here'), 'tab 1 shows it kept too', 5000)"
  tab close
  tab 1
  eval "d.until(async () => (await d.said('Xray twenty four.')) === 1, 'tab 2 closed: tab 1 takes it over, and the brain has it', 20000)"
  eval "d.until(() => !d.rows().includes('Xray twenty four. -> kept here'), 'it no longer shows kept', 5000)"

  eval "'== The store takes a write and never finishes it'"
  tab new eval "$helpers" eval 'd.ready()'
  eval 'IDBObjectStore.prototype.put = function () { return {}; }; Object.defineProperty(IDBTransaction.prototype, "oncomplete", { configurable: true, set(f) {}, get() {} }); "the store never finishes a write"'
  click "#box textarea" eval "d.set('Whiskey twenty three.')" key Enter sleep 1500
  eval "d.check(!d.rows().some((r) => r.startsWith('Whiskey')) && d.field().value === 'Whiskey twenty three.', 'nothing shows it kept; the field holds it')"
  eval 'd.until(() => document.querySelector("#box .rows .row.banner")?.innerText === "This tab could not store your words. Reload to keep them.", "after 10 s one red line says the tab could not store them", 15000)'
  tab close
  tab 1
  eval "(async () => d.check(!d.rows().some((r) => r.startsWith('Whiskey')) && (await d.said('Whiskey twenty three.')) === 0, 'the other tab never showed it kept, and the brain has nothing'))()"

  eval "'== He types on while his words are stored'"
  eval 'd.slow(3000)'
  click "#box textarea" eval "d.set('Oscar fifteen.')" key Enter sleep 200
  cdp Input.insertText '{"text":" Papa sixteen."}'
  eval "d.until(() => d.field().value === 'Papa sixteen.', 'stored: his stored words leave the field, what he typed since stays', 10000)"
  eval 'd.slow(0)'
  eval "d.until(async () => (await d.said('Oscar fifteen.')) === 1, 'the brain has the stored words')"
  sleep 2000
  eval "(async () => d.check((await d.said('Papa sixteen.')) === 0 && (await d.said('Oscar fifteen.')) === 1, 'once, and not what he typed since'))()"
  eval "d.set('')"

  eval "'== Send again in two tabs, the first closed while its write reports'"
  eval 'd.bogus()' click "#box textarea" eval "d.set('Foxtrot six.')" key Enter
  eval "d.until(() => d.rows().includes('Foxtrot six. -> not taken'), 'the brain refused it: not taken')"
  "${fresh[@]}"
  tab new eval "$helpers" eval 'd.ready()'
  eval "d.until(() => d.rows().includes('Foxtrot six. -> not taken'), 'tab 2 shows it not taken')"
  tab 1 eval 'window.b1 = document.querySelector("#box .row.unsafe button[title=\"Send again\"]"); "tab 1 has its Send again in hand"'
  tab 2 eval 'd.slowReads(3000)' eval 'd.slow(8000)' eval 'd.again()' sleep 300
  tab 1 eval "d.until(() => d.rows().includes('Foxtrot six. -> sending again'), 'tab 2 has it in hand: tab 1 shows it being sent again', 2500)"
  eval 'window.b1.click(); "tab 1 presses Send again"'
  sleep 4000
  tab close
  tab 1
  eval "d.until(async () => (await d.said('Foxtrot six.')) === 1 && !d.rows().some((r) => /^Foxtrot six. -> (not taken|sending again|kept here)$/.test(r)), 'tab 2 closed: the brain has it, and it is no longer refused', 30000)"
  sleep 5000
  eval "(async () => d.check((await d.said('Foxtrot six.')) === 1, 'the brain has it once'))()"

  eval "'== Two tabs offline, each refused; back online together'"
  cdp Network.enable '{}' cdp Network.emulateNetworkConditions "$offline" eval 'd.down()'
  eval 'd.bogus()' click "#box textarea" eval "d.set('India nine.')" key Enter
  tab new eval "$helpers" eval 'd.ready()'
  cdp Network.enable '{}' cdp Network.emulateNetworkConditions "$offline" eval 'd.down()'
  eval 'd.bogus()' click "#box textarea" eval "d.set('Juliet ten.')" key Enter
  eval "d.until(() => d.rows().includes('India nine. -> kept here') && d.rows().includes('Juliet ten. -> kept here'), 'both kept, in tab 2')"
  cdp Network.emulateNetworkConditions "$online" eval 'd.online()'
  tab 1 cdp Network.emulateNetworkConditions "$online" eval 'd.online()'
  eval "d.until(() => d.rows().includes('India nine. -> not taken') && d.rows().includes('Juliet ten. -> not taken'), 'both not taken, in tab 1')"
  tab 2 eval "d.until(() => d.rows().includes('India nine. -> not taken') && d.rows().includes('Juliet ten. -> not taken'), 'both not taken, in tab 2')"
  tab close
  tab 1 "${fresh[@]}"

  eval "'== The store throws on Send again'"
  eval "d.until(() => d.rows().includes('India nine. -> not taken'), 'India nine. not taken', 5000)"
  eval 'IDBObjectStore.prototype.put = () => { throw new DOMException("the disk is full", "QuotaExceededError"); }; "the store refuses every write"'
  eval "(() => { [...document.querySelectorAll('#box .row.unsafe')].find((r) => r.innerText.startsWith('India nine.')).querySelector('button[title=\"Send again\"]').click(); return 'Send again on India nine.'; })()"
  eval 'd.until(() => document.querySelector("#box .rows .row.banner"), "one red line says the tab could not store")'
  tab new eval "$helpers" eval 'd.ready()'
  eval "d.until(() => d.rows().includes('India nine. -> not taken'), 'another tab still shows it not taken', 5000)"
  eval "(() => { [...document.querySelectorAll('#box .row.unsafe')].find((r) => r.innerText.startsWith('India nine.')).querySelector('button[title=\"Send again\"]').click(); return 'tab 2: Send again'; })()"
  eval "d.until(async () => (await d.said('India nine.')) === 1, 'the brain has it')"
  sleep 3000
  eval "(async () => d.check((await d.said('India nine.')) === 1, 'once'))()"
)
nice -n 19 node dev/drive.mjs page --brain "$brain" --size 1400x900 --timeout 180 "${page[@]}" | grep -v '^  \|^console, its last\|^the run' | sed 's/^"\(.*\)"$/\1/'
echo "== Done"
