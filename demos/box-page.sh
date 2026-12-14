#!/usr/bin/env bash
# His box on the page (crates/face-web/src/page/box.js), driven in a real
# browser on the scratch brain `box-page`. Free: every role on the scripted
# model, whose script is the words he says, so each stretch carries its
# splitter's cut on its last line, and the splitter cuts that line too, onto
# nothing. Synthetic words only.
# - He types a stretch with the tab's store made slow, and presses Enter
#   twice: the field holds his words, read-only, until the tab has stored
#   them, then clears; the brain has the stretch once. Its splitter cuts it
#   into three rows: a chat, another chat, nothing. The piece on nothing
#   is the box's first row, in red; his words are in his colour; the
#   splitter is not drawn on the map.
# - A second tab shows the same rows, and nothing is said twice.
# - The chat's piece waits, its hairline shortening. The brain is killed -9
#   before the wait ends: both tabs state the piece sent while it is down,
#   each kept in the tab. The brain is launched again: it includes one and
#   refuses the other; the row says where it was sent.
# - The network drops. He types a stretch: it shows "kept here". The page
#   is reloaded while the network is down, and again once it is back: the
#   stretch reaches the brain once, and shows "cutting" while its splitter
#   works.
# - A second tab, offline, says a stretch the brain will refuse, and is
#   closed. A new tab adopts what the closed one held; the brain refuses it,
#   and it shows "not taken" in every tab, still after a reload. He presses
#   Send again twice: the brain has it once, and the row goes.
# - The tab's store fails a write: one red line says so and that a reload
#   keeps his words; nothing shows as kept; the words stay in the field.
#   The link is made afresh, and nothing reaches the brain. After a reload
#   he sends the field again, and the brain has the stretch once.
# - The tab's link drops just as it links afresh (as it does on coming
#   back to front): it ends with one link, not two.
# - What the splitter put on nothing stays on his box, red, long after the
#   rows that went to chats have gone, until he drops it himself.
# - Each piece shows on one row, every button draws its icon, at every step.
# Each step's check is in the page; a failed one stops the demo.
# The browser: DRIVE_CDP (default 127.0.0.1:9226), one already running.
brain=box-page
set -euo pipefail
cd "$(dirname "$0")/.."
export DRIVE_CDP=${DRIVE_CDP-127.0.0.1:9226} DRIVE_HOST=${DRIVE_HOST:-localhost}
drive() { node dev/drive.mjs "$1" --brain "$brain" "${@:2}"; }
at=.drive.ignore/$brain
work=$PWD/.drive.ignore/$brain-work && mkdir -p "$work"
trap 'drive down >/dev/null 2>&1 || true' EXIT
drive down --wipe >/dev/null 2>&1 || true
nice -n 19 cargo build -q --release -p harness-brain --example act
drive up scripted >/dev/null
act() { target/release/examples/act "$(cat "$at/port")" "$@" 2>>"$at-act.log" | tail -1; }
chat=$(act chat chat "$work" "say On it." | cut -d' ' -f2)
intake=$(act chat chat "$work" "say On it too." | cut -d' ' -f2)

# Helpers in the page, defined again after each load.
helpers='window.d = {
  mod: (n) => import(document.querySelector("script[type=module]").src.replace(/[^/]*$/, n)),
  // The rows the tab has, or none before the first view arrives.
  view: async () => (await d.mod("map.js")).view ?? { box: { stretches: [] }, roles: [] },
  tab: async () => (await d.mod("tab.js")).tab,
  field: () => document.querySelector("#box textarea"),
  set(text) { const f = d.field(); f.value = text; f.dispatchEvent(new Event("input")); },
  // Each row as he reads it: his words, then where they go.
  rows: () => [...document.querySelectorAll("#box .rows .row")].map((r) => {
    const to = r.querySelector("select")?.selectedOptions[0]?.text ?? r.querySelector(".to")?.innerText;
    return (r.querySelector(".words")?.innerText ?? "").replace(/\s+/g, " ").trim() + " -> " + (to ?? r.innerText);
  }),
  // Each piece of the brain shows on one row.
  async once() {
    const texts = d.rows();
    const pieces = (await d.view()).box.stretches.flatMap((s) => s.pieces.map((p) => p.text.replace(/\s+/g, " ")));
    const twice = pieces.filter((p) => texts.filter((r) => r.startsWith(p + " -> ")).length > 1);
    return d.check(twice.length === 0, "each piece shows on one row, twice: " + JSON.stringify(twice));
  },
  // Every button in the box draws its icon.
  drawn() {
    const bare = [...document.querySelectorAll("#box button.icon")].filter((b) => !b.querySelector("svg path, svg circle, svg rect"));
    return d.check(bare.length === 0, "every button in the box draws its icon, bare: " + bare.map((b) => b.title));
  },
  // The colour a token of the harness comes to, as a computed colour.
  token(name) { const p = document.createElement("i"); p.style.color = `var(${name})`; document.body.append(p); const c = getComputedStyle(p).color; p.remove(); return c; },
  fail(what) { throw new Error("FAILED: " + what + "; the rows: " + JSON.stringify(d.rows())); },
  check(ok, what) { if (!ok) d.fail(what); return "ok: " + what; },
  async until(f, what, ms = 90000) {
    const end = Date.now() + ms;
    while (!(await f())) { if (Date.now() > end) d.fail("waited for: " + what); await new Promise((r) => setTimeout(r, 200)); }
    return "ok: " + what;
  },
  // The tab store commits as before, and reports it MS later.
  slow(ms) {
    const was = d.was ??= Object.getOwnPropertyDescriptor(IDBTransaction.prototype, "oncomplete");
    Object.defineProperty(IDBTransaction.prototype, "oncomplete", !ms ? was : {
      configurable: true, get() { return was.get.call(this); },
      set(f) { was.set.call(this, (e) => setTimeout(() => f(e), ms)); },
    });
    return ms ? `the tab store reports each write ${ms} ms late` : "the tab store reports writes at once";
  },
  // Its records stating the piece `cut` sent.
  async sends(cut) {
    const t = await d.tab();
    return t.records().filter((r) => r.what.Said?.facts?.some((f) => f.Sent?.cut === cut)).map((r) => Number(r.at.split(".")[1]));
  },
  // The stretches the brain holds with these words.
  async said(text) { return (await d.view()).box.stretches.filter((s) => s.text === text).length; },
}; "helpers ready"'

cut() { jq -c -n --arg chat "$chat" --arg intake "$intake" "$1"; }
first="The dashboard colours are too dark. Oh, and answer the design question on the intake agent.
tool cut $(cut '{pieces: [{ends: "too dark.", to: $chat}, {ends: "intake agent.", to: $intake}, {to: "nothing"}]}')"
second="Book the dentist for Thursday.
slow 4000 tool cut $(cut '{pieces: [{ends: "Thursday.", to: $chat}, {to: "nothing"}]}')"
online='{"offline":false,"latency":0,"downloadThroughput":-1,"uploadThroughput":-1}'
offline='{"offline":true,"latency":0,"downloadThroughput":-1,"uploadThroughput":-1}'
piece='(await d.view()).box.stretches[0]?.pieces.find((p) => p.to.chat)'
refusedRow='"Water the plants. -> not taken"'

page=(
  wait "#box textarea" eval "$helpers"
  eval "'== He types a stretch; the tab stores it slowly; he presses Enter twice'"
  eval 'd.slow(3000)'
  click "#box textarea" eval "d.set($(printf %s "$first" | jq -Rs .))" key Enter sleep 300 key Enter
  sleep 300
  eval 'd.check(d.field().value !== "" && d.field().readOnly, "the field still holds his words, read-only: the tab has not stored them")'
  eval 'd.until(() => d.field().value === "" && !d.field().readOnly, "the field clears once the tab has stored them", 10000)'
  eval 'd.slow(0)'
  eval "d.until(async () => (await d.said($(printf %s "$first" | jq -Rs .))) === 1, 'the stretch reaches the brain')"
  eval "d.until(async () => (await d.view()).box.stretches[0]?.pieces.length === 3, 'its splitter cuts it in three')"
  sleep 2000
  eval "(async () => d.check((await d.view()).box.stretches.length === 1, 'two Enters, one stretch'))()"
  eval 'd.until(() => d.rows().includes("The dashboard colours are too dark. -> say On it"), "its first piece shows the chat it goes to")'
  eval 'd.check(document.querySelector("#box .rows .row").matches(".lost") && d.rows()[0].endsWith("-> went nowhere"), "the piece on nothing is the first row: went nowhere")'
  eval 'd.check(getComputedStyle(document.querySelector("#box .row.lost .to")).color === d.token("--red"), "it says so in the harness'"'"'s red")'
  eval 'd.check([...document.querySelectorAll("#box .row .words")].every((w) => getComputedStyle(w).color === d.token("--yours")), "his words are in his colour")'
  eval '(async () => d.check((await d.view()).tasks.every((t) => t.role !== "splitter"), "no splitter is drawn on the map: the box is its face"))()'
  eval 'd.once()' eval 'd.drawn()'

  eval "'== A second tab opens'"
  tab new eval "$helpers"
  eval 'd.until(() => d.rows().includes("The dashboard colours are too dark. -> say On it"), "the second tab shows the same rows")'
  eval 'd.once()'
  eval '(async () => d.check((await d.view()).box.stretches.length === 1, "the brain still holds one stretch: nothing was said twice"))()'

  eval '"== The chat piece waits; the brain is killed before the wait ends"'
  tab 1
  eval "(async () => { const p = $piece; return d.check(p && p.sent == null, 'the piece is not sent yet'); })()"
  eval 'd.check([...document.querySelectorAll("#box .row")].some((r) => r.innerText.startsWith("The dashboard") && Number(r.style.getPropertyValue("--left")) > 0), "its hairline shows the wait left")'
  run "kill -9 \$(cat $at/pid)"
  eval "(async () => { const p = $piece; const left = p.changed + 60000 - Date.now(); await new Promise((r) => setTimeout(r, left + 3000)); return 'the wait has ended, with the brain down'; })()"
  eval "d.until(async () => (window.mine = await d.sends(($piece).id)).length === 1, 'this tab states the piece sent, and keeps it', 30000)"
  tab 2
  eval "d.until(async () => (window.mine = await d.sends(($piece).id)).length === 1, 'the second tab states it sent too, and keeps it', 30000)"
  run "node dev/drive.mjs up scripted --brain $brain >/dev/null && echo '\"the brain is launched again\"'"
  eval "d.until(async () => ($piece)?.sent != null, 'the piece is sent')"
  eval 'd.until(async () => (await d.tab()).status(window.mine[0]) !== "pending", "the brain has decided this tab'"'"'s send")'
  eval '(async () => { localStorage.setItem("demo-second", JSON.stringify((await d.tab()).status(window.mine[0]))); return "noted"; })()'
  tab 1
  eval "d.until(async () => ($piece)?.sent != null, 'the first tab sees it sent')"
  eval 'd.until(async () => (await d.tab()).status(window.mine[0]) !== "pending", "the brain has decided this tab'"'"'s send")'
  eval '(async () => { const both = [(await d.tab()).status(window.mine[0]), JSON.parse(localStorage.getItem("demo-second"))]; return d.check(both.filter((s) => s === "included").length === 1 && both.some((s) => s?.refused), "of the two tabs'"'"' sends the brain included one and refused the other: " + JSON.stringify(both)); })()'
  eval 'd.until(() => d.rows().includes("The dashboard colours are too dark. -> sent to say On it"), "its row says where it was sent")'
  eval 'd.once()'

  eval "'== The network drops; he types a stretch'"
  cdp Network.enable '{}' cdp Network.emulateNetworkConditions "$offline"
  eval '(async () => { (await d.tab()).ws.close(); return "the tab'"'"'s link is cut"; })()'
  click "#box textarea" eval "d.set($(printf %s "$second" | jq -Rs .))" key Enter
  eval 'd.until(() => d.rows().some((r) => r.startsWith("Book the dentist") && r.endsWith("-> kept here")), "the stretch shows kept here")'
  eval 'd.check(d.field().value === "", "the field is clear: the tab holds the stretch")'
  eval "'== The page reloads while the network is down, and again once it is back'"
  cdp Page.reload '{}' sleep 1500
  cdp Network.emulateNetworkConditions "$online"
  cdp Page.reload '{}' wait "#box textarea" eval "$helpers"
  eval "d.until(async () => (await d.said($(printf %s "$second" | jq -Rs .))) === 1, 'the stretch kept in the tab reaches the brain')"
  eval 'd.until(() => d.rows().some((r) => r.startsWith("Book the dentist") && r.endsWith("-> cutting")), "it shows cutting while its splitter works")'
  eval 'd.until(() => d.rows().includes("Book the dentist for Thursday. -> say On it"), "then its piece shows the chat it goes to")'
  eval 'd.check(!d.rows().some((r) => r.endsWith("-> kept here")), "nothing is left kept here")'
  sleep 2000
  eval "(async () => d.check((await d.said($(printf %s "$second" | jq -Rs .))) === 1, 'the brain has it once'))()"

  eval "'== An offline tab says a stretch the brain will refuse, and is closed'"
  tab 2
  cdp Network.enable '{}' cdp Network.emulateNetworkConditions "$offline"
  eval '(async () => { (await d.tab()).ws.close(); const v = await d.view(); v.roles.find((r) => r.name === "splitter").id = "0000000000000007.1.0"; return "the tab will start a splitter in a role the brain does not have"; })()'
  click "#box textarea" eval 'd.set("Water the plants.")' key Enter
  eval "d.until(() => d.rows().includes('Water the plants. -> kept here'), 'it shows kept here')"
  tab close
  eval "'== A new tab adopts what the closed tab held'"
  tab new eval "$helpers"
  eval "d.until(() => d.rows().includes($refusedRow), 'the brain refuses it, and it shows not taken')"
  eval 'd.check(document.querySelector("#box .rows .row").matches(".unsafe"), "first in the box")'
  tab 1
  eval "d.until(() => d.rows().includes($refusedRow), 'the first tab shows it too')"
  cdp Page.reload '{}' wait "#box textarea" eval "$helpers"
  eval "d.until(() => d.rows().includes($refusedRow), 'still after a reload')"
  eval 'd.drawn()'
  eval '(() => { const b = document.querySelector("#box .row.unsafe button[title=\"Send again\"]"); b.click(); b.click(); return "he presses Send again twice"; })()'
  eval "d.until(async () => (await d.said('Water the plants.')) === 1 && !d.rows().includes($refusedRow), 'it reaches the brain, and the row goes')"
  sleep 2000
  eval "(async () => d.check((await d.said('Water the plants.')) === 1, 'the brain has it once'))()"

  eval '"== The tab cannot store a stretch: nothing of it reaches the brain"'
  click "#box textarea"
  eval 'IDBObjectStore.prototype.put = () => { throw new DOMException("the disk is full", "QuotaExceededError"); }; d.set("Ring the bank."); "the tab store refuses every write"'
  key Enter
  eval 'd.until(() => document.querySelector("#box .rows .row.banner")?.innerText === "This tab could not store your words. Reload to keep them.", "one red line, first, says so")'
  eval 'd.check(!d.rows().some((r) => r.startsWith("Ring the bank.")), "nothing shows it as kept")'
  eval 'd.check(d.field().value === "Ring the bank.", "the field still holds it")'
  eval '(async () => { (await d.tab()).relink(); await new Promise((r) => setTimeout(r, 3000)); return "the tab links afresh"; })()'
  eval '(async () => d.check((await d.said("Ring the bank.")) === 0, "nothing of it reached the brain"))()'
  cdp Page.reload '{}' wait "#box textarea" eval "$helpers"
  eval 'd.check(d.field().value === "Ring the bank.", "after a reload the field still holds it")'
  click "#box textarea" key Enter
  eval 'd.until(async () => (await d.said("Ring the bank.")) === 1, "sent again, it reaches the brain")'
  sleep 2000
  eval '(async () => d.check((await d.said("Ring the bank.")) === 1, "the brain has it once"))()'

  eval '"== His link drops just as the tab links afresh"'
  eval '(async () => {
    const t = await d.tab(), Real = window.WebSocket, made = [];
    window.WebSocket = class extends Real { constructor(...a) { super(...a); made.push(this); } };
    t.ws.close();
    while (t.ws.readyState !== Real.CLOSED) await new Promise((r) => setTimeout(r, 50));
    await new Promise((r) => setTimeout(r, 100));
    t.relink();
    await new Promise((r) => setTimeout(r, 4000));
    window.WebSocket = Real;
    const open = made.filter((w) => w.readyState === Real.OPEN).length;
    return d.check(open === 1, `the tab holds one link, not ${open}`);
  })()'

  eval '"== What the splitter put on nothing stays, red, until he drops it"'
  eval 'window.lost = () => [...document.querySelectorAll("#box .row.lost")].filter((r) => r.innerText.includes("tool cut")); "the rows of the pieces on nothing"'
  eval 'd.until(() => !d.rows().some((r) => r.includes("-> sent to")), "the pieces sent to chats have left the box", 150000)'
  eval 'd.check(lost().length === 2, "the pieces on nothing are still there, lost")'
  eval 'd.once()'
  eval 'lost()[0].querySelector("button[title=Drop]").click(); "he drops one"'
  eval 'd.until(() => lost().length === 1 && d.rows().some((r) => r.includes("tool cut") && r.endsWith("-> dropped")), "dropped by him, it is his: dropped, no longer lost")'
)
nice -n 19 node dev/drive.mjs page --brain "$brain" --size 1400x900 --timeout 120 "${page[@]}" | grep -v '^  \|^console, its last\|^the run' | sed 's/^"\(.*\)"$/\1/'

echo "== What the brain did"
drive settle "$chat" >/dev/null
heard=$(drive log "$chat" --full | grep -cxF "max: The dashboard colours are too dark." || true)
if [ "$heard" != 1 ]; then echo "FAILED: the chat heard the piece $heard times" >&2; exit 1; fi
echo "  ok: the chat heard the piece once"
echo "== Done"
