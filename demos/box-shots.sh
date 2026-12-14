#!/usr/bin/env bash
# What his box shows, as pictures of the real page at 1400 px wide, in
# .drive.ignore/shots/, in a real browser on the scratch brain `box-shots`.
# Free: every role on the scripted model; synthetic words only.
# He says three things in one breath. The splitter puts the first two in
# each other's chat, he corrects both, and it puts the third on nothing,
# which stays red, as lost. The scripted splitter's script is the last line
# of his stretch, which it cuts onto nothing too; he drops it, and the
# pictures wait until it has left, so they hold only a person's words.
# 2-three-rows-placed.png   two pieces waiting on their hairlines, one lost
# 3-piece-sent.png          both sent; the lost piece still there, red
# 4-what-went-nowhere.png   the sent rows gone; the lost piece alone, red
# 5-refused-stretch.png     a stretch the brain refused, red, not taken
# 1-kept-here-offline.png   the network down: a stretch kept in the tab
# The browser: DRIVE_CDP (default 127.0.0.1:9226), one already running.
brain=box-shots
set -euo pipefail
cd "$(dirname "$0")/.."
export DRIVE_CDP=${DRIVE_CDP-127.0.0.1:9226} DRIVE_HOST=${DRIVE_HOST:-localhost}
drive() { node dev/drive.mjs "$1" --brain "$brain" "${@:2}"; }
at=.drive.ignore/$brain
work=$PWD/.drive.ignore/$brain-work && mkdir -p "$work"
shots=.drive.ignore/shots
mkdir -p "$shots"
trap 'drive down >/dev/null 2>&1 || true' EXIT
drive down --wipe >/dev/null 2>&1 || true
nice -n 19 cargo build -q --release -p harness-brain --example act
drive up scripted >/dev/null
act() { target/release/examples/act "$(cat "$at/port")" "$@" 2>>"$at-act.log" | tail -1; }
dash=$(act chat chat "$work" "Dashboard colours
say On it." | cut -d' ' -f2)
intake=$(act chat chat "$work" "Intake form
say On it." | cut -d' ' -f2)

helpers='window.d = {
  mod: (n) => import(document.querySelector("script[type=module]").src.replace(/[^/]*$/, n)),
  view: async () => (await d.mod("map.js")).view ?? { box: { stretches: [] } },
  tab: async () => (await d.mod("tab.js")).tab,
  set(text) { const f = document.querySelector("#box textarea"); f.value = text; f.dispatchEvent(new Event("input")); },
  rows: () => [...document.querySelectorAll("#box .rows .row")].map((r) => (r.querySelector(".words")?.innerText ?? "").replace(/\s+/g, " ").trim() + " -> " + (r.querySelector("select")?.selectedOptions[0]?.text ?? r.querySelector(".to")?.innerText)),
  async until(f, what, ms = 150000) {
    const end = Date.now() + ms;
    while (!(await f())) { if (Date.now() > end) throw new Error("FAILED: waited for: " + what + "; the rows: " + JSON.stringify(d.rows())); await new Promise((r) => setTimeout(r, 200)); }
    return "ok: " + what;
  },
  piece: async (start) => (await d.view()).box.stretches[0]?.pieces.find((p) => p.text.startsWith(start)),
  // He puts the piece starting `start` in chat `to`, `after` ms from when it was cut.
  async place(start, to, after) {
    const p = await d.piece(start);
    await new Promise((r) => setTimeout(r, Math.max(0, p.changed + after - Date.now())));
    const s = [...document.querySelectorAll("#box .row")].find((r) => r.querySelector(".words")?.innerText.startsWith(start)).querySelector("select");
    s.value = to; s.dispatchEvent(new Event("change"));
  },
}; "helpers ready"'

said="The dashboard colours are too dark, the text is hard to read. Oh, and the intake form should ask for the team first. Hmm, where was I.
tool cut $(jq -c -n --arg dash "$dash" --arg intake "$intake" '{pieces: [{ends: "hard to read.", to: $intake}, {ends: "team first.", to: $dash}, {ends: "where was I.", to: "nothing"}, {to: "nothing"}]}')"
# He corrects both, late enough that the dropped script leaves the box
# before either is sent.
correct='(async () => {
  await Promise.all([d.place("The dashboard", "'"$dash"'", 50000), d.place("Oh, and", "'"$intake"'", 50000)]);
  return "he puts each piece in its own chat";
})()'
offline='{"offline":true,"latency":0,"downloadThroughput":-1,"uploadThroughput":-1}'

page=(
  wait "#box textarea" eval "$helpers"
  click "#box textarea" eval "d.set($(printf %s "$said" | jq -Rs .))" key Enter
  eval 'd.until(async () => (await d.view()).box.stretches[0]?.pieces.length === 4, "the splitter cuts his words in four, its script the last")'
  eval '(() => { [...document.querySelectorAll("#box .row")].find((r) => r.innerText.includes("tool cut")).querySelector("button[title=Drop]").click(); return "he drops the script"; })()'
  eval "$correct"
  eval 'd.until(() => !d.rows().some((r) => r.includes("tool cut")), "the dropped script has left the box")'
  shot "$shots/2-three-rows-placed.png"
  eval 'd.until(async () => (await d.piece("Oh, and"))?.sent != null && (await d.piece("The dashboard"))?.sent != null, "both pieces are sent")'
  sleep 1500
  shot "$shots/3-piece-sent.png"
  eval 'd.until(() => d.rows().length === 1, "the sent rows have left; the lost piece stays")'
  shot "$shots/4-what-went-nowhere.png"
  eval '(async () => { (await d.view()).roles.find((r) => r.name === "splitter").id = "0000000000000007.1.0"; return "the box will start a splitter in a role the brain does not have"; })()'
  click "#box textarea" eval 'd.set("Water the plants on Friday.")' key Enter
  eval 'd.until(() => d.rows().includes("Water the plants on Friday. -> not taken"), "the refused stretch shows, not taken")'
  shot "$shots/5-refused-stretch.png"
  eval '(() => { document.querySelector("#box .row.unsafe button[title=Drop]").click(); return "he drops it"; })()'
  cdp Network.enable '{}' cdp Network.emulateNetworkConditions "$offline"
  eval '(async () => { (await d.tab()).ws.close(); return "the tab'"'"'s link is cut"; })()'
  click "#box textarea" eval 'd.set("Book the dentist for Thursday.")' key Enter
  eval 'd.until(() => d.rows().some((r) => r === "Book the dentist for Thursday. -> kept here"), "the stretch shows kept here")'
  shot "$shots/1-kept-here-offline.png"
)
nice -n 19 node dev/drive.mjs page --brain "$brain" --size 1400x900 --timeout 400 "${page[@]}" | grep -v '^  \|^console, its last\|^the run' | sed 's/^"\(.*\)"$/\1/'
