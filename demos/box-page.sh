#!/usr/bin/env bash
# His box on the page (crates/face-web/src/page/box.js), driven in a
# headless Chromium on the scratch brain `box-page`. Free: every role on
# the scripted model; synthetic words only. A stretch's script cuts the
# stretch before it, by its label.
# - He types a stretch with the tab's store made slow: the field still
#   holds his words until the tab has stored them, then clears. The
#   stretch starts the splitter.
# - The network drops. He types a second stretch: it shows "kept here".
#   The page is reloaded while the network is down, and again once it is
#   back: the stretch survives in the tab, reaches the brain once, and the
#   splitter cuts the first stretch into three rows (a chat, another chat,
#   nothing).
# - A second tab opens: it shows the same rows, and nothing is said twice.
#   It says a stretch as if it had not yet seen the splitter, so it starts
#   one: the brain refuses a second splitter, and the tab says the stretch
#   again beside the one running. One splitter, the stretch said once, and
#   nothing shows "not taken".
# - The chat's piece waits, its hairline shortening. The brain is killed
#   -9 before the wait ends: both tabs state the piece sent while it is
#   down, each kept in the tab. The brain is launched again: it includes
#   one and refuses the other, and the chat hears the piece once.
# - The tab's link drops just as it links afresh (as it does on coming
#   back to front): it ends with one link, not two.
# - What the splitter put on nothing stays on his box, red, as lost, long
#   after the rows that went to chats have gone, until he drops it himself.
# - The tab's store fails a write: the stretch shows "not kept" and stays in
#   the field. The link is made afresh, and nothing reaches the brain. After
#   a reload he sends the field again, and the brain has the stretch once.
# - Each piece shows on one row, at every step.
# - A stretch the brain refuses shows "not taken", still after a reload,
#   until he sends it again.
# Each step's check is in the page; a failed one stops the demo.
brain=box-page
set -euo pipefail
cd "$(dirname "$0")/.."
drive() { node dev/drive.mjs "$1" --brain "$brain" "${@:2}"; }
at=.drive.ignore/$brain
work=$PWD/.drive.ignore/$brain-work && mkdir -p "$work"
trap 'drive down >/dev/null 2>&1 || true' EXIT
drive down --wipe >/dev/null 2>&1 || true
nice -n 19 cargo build -q --release -p harness-brain --example act
drive up scripted >/dev/null
act() { target/release/examples/act "$(cat "$at/port")" "$@" 2>/dev/null | tail -1; }
chat=$(act chat chat "$work" "say On it." | cut -d' ' -f2)
intake=$(act chat chat "$work" "say On it too." | cut -d' ' -f2)

# Helpers in the page, defined again after each load.
helpers='window.d = {
  mod: (n) => import(document.querySelector("script[type=module]").src.replace(/[^/]*$/, n)),
  // The rows the tab has, or none before the first view arrives.
  view: async () => (await d.mod("map.js")).view ?? { box: { stretches: [] } },
  tab: async () => (await d.mod("tab.js")).tab,
  field: () => document.querySelector("#box textarea").value,
  set(text) { const f = document.querySelector("#box textarea"); f.value = text; f.dispatchEvent(new Event("input")); },
  // Each row as he reads it: his words, then where they go.
  rows: () => [...document.querySelectorAll("#box .rows .row")].map((r) => {
    const to = r.querySelector("select")?.selectedOptions[0]?.text ?? r.querySelector(".to")?.innerText;
    return r.querySelector(".words").innerText.replace(/\s+/g, " ").trim() + " -> " + to;
  }),
  // Each piece shows on one row.
  once() {
    const ids = [...document.querySelectorAll("#box .row[data-piece]")].map((r) => r.dataset.piece);
    return d.check(new Set(ids).size === ids.length, "each piece shows on one row");
  },
  // Every button in the box draws its icon.
  drawn() {
    const bare = [...document.querySelectorAll("#box button.icon")].filter((b) => !b.querySelector("svg path, svg circle, svg rect"));
    return d.check(bare.length === 0, "every button in the box draws its icon, bare: " + bare.map((b) => b.title));
  },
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

first='The dashboard colours are too dark. Oh, and answer the design question on the intake agent.
say Waiting.'
# The second stretch's script, made in the page from the first's label and the chat's id.
second='(async () => {
  const v = await d.view(), label = "max-" + v.box.stretches[0].words.slice(0, 8);
  const pieces = [
    { ends: "too dark.", to: "'"$chat"'", about: "Dashboard colours" },
    { ends: "intake agent.", to: "'"$intake"'", about: "Answer the intake design question" },
    { to: "nothing", about: "The script" },
  ];
  d.set("Book the dentist for Thursday.\ntool cut " + JSON.stringify({ words: label, pieces }) + "\nsay Cut.");
  return "his second stretch is in the field";
})()'
online='{"offline":false,"latency":0,"downloadThroughput":-1,"uploadThroughput":-1}'
offline='{"offline":true,"latency":0,"downloadThroughput":-1,"uploadThroughput":-1}'
piece='(await d.view()).box.stretches[0]?.pieces.find((p) => p.to.chat)'

page=(
  wait "#box textarea" eval "$helpers"
  eval "'== He types a stretch; the tab stores it slowly'"
  eval 'd.slow(3000)'
  click "#box textarea" eval "d.set($(jq -Rs . <<<"$first"))" key Enter
  sleep 500
  eval 'd.check(d.field() !== "", "half a second on, the field still holds his words: the tab has not stored them")'
  eval 'd.until(() => d.field() === "", "the field clears once the tab has stored them", 10000)'
  eval 'd.slow(0)'
  eval 'd.until(async () => (await d.view()).box.stretches.length === 1, "the stretch reaches the brain and starts the splitter")'

  eval "'== The network drops; he types a second stretch'"
  cdp Network.enable '{}' cdp Network.emulateNetworkConditions "$offline"
  eval '(async () => { (await d.tab()).ws.close(); return "the tab'"'"'s link is cut"; })()'
  eval "$second" key Enter
  eval 'd.until(() => d.rows().some((r) => r.startsWith("Book the dentist") && r.endsWith("-> kept here")), "the stretch shows kept here")'
  eval 'd.check(d.field() === "", "the field is clear: the tab holds the stretch")'
  eval "'== The page reloads while the network is down, and again once it is back'"
  cdp Page.reload '{}' sleep 1500
  cdp Network.emulateNetworkConditions "$online"
  cdp Page.reload '{}' wait "#box textarea" eval "$helpers"
  eval 'd.until(async () => (await d.view()).box.stretches.length === 2, "the stretch kept in the tab reaches the brain")'
  eval 'd.until(async () => (await d.view()).box.stretches[0].pieces.length === 3, "the splitter cuts the first stretch in three")'
  eval 'd.until(() => d.rows().some((r) => r === "The dashboard colours are too dark. -> say On it"), "its first piece shows the chat it goes to")'
  eval 'd.check(!d.rows().some((r) => r.endsWith("-> kept here")), "nothing is left kept here")'
  eval 'd.once()' eval 'd.drawn()'

  eval "'== A second tab opens'"
  tab new eval "$helpers"
  eval 'd.until(() => d.rows().some((r) => r.startsWith("The dashboard colours are too dark.")), "the second tab shows the same rows")'
  eval 'd.once()'
  eval '(async () => d.check((await d.view()).box.stretches.length === 2, "the brain still holds two stretches: nothing was said twice"))()'
  eval '"== The second tab starts a splitter as if it had not seen the one running"'
  click "#box textarea"
  eval '(async () => { (await d.view()).box.splitter = null; d.set("Also, the meeting moved to Friday."); return "the box will start a splitter"; })()'
  key Enter
  eval 'd.until(async () => (await d.said("Also, the meeting moved to Friday.")) === 1, "the stretch reaches the brain")'
  eval '(async () => { const v = await d.view(); return d.check(v.box.splitters.length === 1, "one splitter: the brain refused the second, " + JSON.stringify(v.box.splitters)); })()'
  eval 'd.check(!d.rows().some((r) => r.endsWith("-> not taken")), "nothing shows not taken: the tab said it again beside the running splitter")'
  sleep 2000
  eval '(async () => d.check((await d.said("Also, the meeting moved to Friday.")) === 1, "it is said once"))()'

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
  eval 'd.until(() => d.rows().some((r) => r === "The dashboard colours are too dark. -> sent to say On it"), "its row says where it was sent")'
  eval 'd.once()'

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
  eval 'window.lost = () => [...document.querySelectorAll("#box .row.lost")].filter((r) => r.innerText.startsWith("say Waiting.")); "the rows of the piece on nothing"'
  eval 'd.check(lost().length === 1 && lost()[0].querySelector("select").selectedOptions[0].text === "went nowhere", "the piece on nothing shows once, lost: went nowhere")'
  eval 'd.until(() => !d.rows().some((r) => r.includes("-> sent to")), "the pieces sent to chats have left the box", 150000)'
  eval 'd.check(lost().length === 1, "the piece on nothing is still there, lost")'
  eval 'd.once()'
  eval 'lost()[0].querySelector("button[title=Drop]").click(); "he drops it"'
  eval 'd.until(() => lost().length === 0 && d.rows().includes("say Waiting. -> nothing"), "dropped by him, it is his: on nothing, no longer lost")'

  eval '"== The tab cannot store a stretch: nothing of it reaches the brain"'
  click "#box textarea"
  eval 'IDBObjectStore.prototype.put = () => { throw new DOMException("the disk is full", "QuotaExceededError"); }; d.set("Ring the bank."); "the tab store refuses every write"'
  key Enter
  eval 'd.until(() => d.rows().some((r) => r.startsWith("Ring the bank. -> not kept")), "the stretch shows not kept")'
  eval 'd.check(d.field() === "Ring the bank.", "the field still holds it")'
  eval '(async () => { (await d.tab()).relink(); await new Promise((r) => setTimeout(r, 3000)); return "the tab links afresh"; })()'
  eval '(async () => d.check((await d.said("Ring the bank.")) === 0, "nothing of it reached the brain"))()'
  cdp Page.reload '{}' wait "#box textarea" eval "$helpers"
  eval 'd.check(d.field() === "Ring the bank.", "after a reload the field still holds it")'
  click "#box textarea" key Enter
  eval 'd.until(async () => (await d.said("Ring the bank.")) === 1, "sent again, it reaches the brain")'
  sleep 2000
  eval '(async () => d.check((await d.said("Ring the bank.")) === 1, "the brain has it once"))()'

  eval '"== The brain refuses a stretch: it stays until he deals with it"'
  click "#box textarea"
  eval '(async () => { (await d.view()).box.splitter = "0000000000000007.1.0"; d.set("Water the plants."); return "the box will write beside a splitter that does not exist"; })()'
  key Enter
  eval 'd.until(() => d.rows().includes("Water the plants. -> not taken"), "the refused stretch shows, not taken")'
  cdp Page.reload '{}' wait "#box textarea" eval "$helpers"
  eval 'd.until(() => d.rows().includes("Water the plants. -> not taken"), "after a reload it still shows")'
  eval 'd.drawn()'
  click "#box .refused button[title='Send again']"
  eval 'd.until(async () => (await d.said("Water the plants.")) === 1 && !d.rows().some((r) => r.endsWith("-> not taken")), "sent again, it reaches the brain, and the row goes")'
)
CHROME=${CHROME:-$HOME/.cache/puppeteer/chrome/linux-152.0.7977.54/chrome-linux64/chrome} \
  nice -n 19 node dev/drive.mjs page --brain "$brain" --size 1400x900 --timeout 120 "${page[@]}" | grep -v '^  \|^console, its last\|^the run' | sed 's/^"\(.*\)"$/\1/'

echo "== What the brain did"
drive settle "$chat" >/dev/null
heard=$(drive log "$chat" --full | grep -cxF "max: The dashboard colours are too dark." || true)
if [ "$heard" != 1 ]; then echo "FAILED: the chat heard the piece $heard times" >&2; exit 1; fi
echo "  ok: the chat heard the piece once"
echo "== Done"
