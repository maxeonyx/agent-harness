#!/usr/bin/env bash
# What his box shows, as pictures of the real page at 1400 px wide, in
# .drive.ignore/shots/: headless Chromium on the scratch brain `box-shots`.
# Free: every role on the scripted model; synthetic words only.
# He says three things in one breath. The splitter puts the first two in
# each other's chat, he corrects both, and it puts the third on nothing,
# which stays red, as lost. The scripted splitter takes its script from a
# second stretch, which the demo drops as he would and waits out, so the
# pictures hold only a person's words.
# 2-three-rows-placed.png   two pieces waiting on their hairlines, one lost
# 3-piece-sent.png          both sent; the lost piece still there, red
# 4-what-went-nowhere.png   the sent rows gone; the lost piece alone, red
# 5-refused-stretch.png     a stretch the brain refused, red, not taken
# 1-kept-here-offline.png   the network down: a stretch kept in the tab
brain=box-shots
set -euo pipefail
cd "$(dirname "$0")/.."
drive() { node dev/drive.mjs "$1" --brain "$brain" "${@:2}"; }
at=.drive.ignore/$brain
work=$PWD/.drive.ignore/$brain-work && mkdir -p "$work"
shots=.drive.ignore/shots
mkdir -p "$shots"
trap 'drive down >/dev/null 2>&1 || true' EXIT
drive down --wipe >/dev/null 2>&1 || true
nice -n 19 cargo build -q --release -p harness-brain --example act
drive up scripted >/dev/null
act() { target/release/examples/act "$(cat "$at/port")" "$@" 2>/dev/null | tail -1; }
dash=$(act chat chat "$work" "Dashboard colours
say On it." | cut -d' ' -f2)
intake=$(act chat chat "$work" "Intake form
say On it." | cut -d' ' -f2)

helpers='window.d = {
  mod: (n) => import(document.querySelector("script[type=module]").src.replace(/[^/]*$/, n)),
  view: async () => (await d.mod("map.js")).view ?? { box: { stretches: [] } },
  tab: async () => (await d.mod("tab.js")).tab,
  set(text) { const f = document.querySelector("#box textarea"); f.value = text; f.dispatchEvent(new Event("input")); },
  rows: () => [...document.querySelectorAll("#box .rows .row")].map((r) => r.innerText.replace(/\s+/g, " ").trim()),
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
    const s = [...document.querySelectorAll("#box .row")].find((r) => r.innerText.startsWith(start)).querySelector("select");
    s.value = to; s.dispatchEvent(new Event("change"));
  },
}; "helpers ready"'

said='The dashboard colours are too dark, the text is hard to read. Oh, and the intake form should ask for the team first. Hmm, where was I.'
script='(async () => {
  const v = await d.view(), label = "max-" + v.box.stretches[0].words.slice(0, 8);
  const pieces = [
    { ends: "hard to read.", to: "'"$intake"'", about: "Dashboard colours" },
    { ends: "team first.", to: "'"$dash"'", about: "Intake form" },
    { ends: "where was I.", to: "nothing", about: "Thinking aloud" },
  ];
  d.set("tool cut " + JSON.stringify({ words: label, pieces }) + "\nsay Cut.");
  return "the script is in the field";
})()'
# His drop of the script stretch's words: a cut of them to nothing, his.
drop='(async () => {
  const { act } = await d.mod("tab.js"), s = (await d.view()).box.stretches[1];
  for (const u of s.uncut) await act([{ Cut: { span: { saying: { at: s.at, words: s.words }, version: s.words, range: { start: u.start, end: u.end } }, to: "Nothing", about: "" } }], [s.text]);
  return "the script is dropped, as he would drop it";
})()'
# He corrects both, late enough that the dropped script leaves the box
# before either is sent.
correct='(async () => {
  await Promise.all([d.place("The dashboard", "'"$dash"'", 50000), d.place("Oh, and", "'"$intake"'", 50000)]);
  return "he puts each piece in its own chat";
})()'
offline='{"offline":true,"latency":0,"downloadThroughput":-1,"uploadThroughput":-1}'

page=(
  wait "#box textarea" eval "$helpers"
  click "#box textarea" eval "d.set($(jq -Rs . <<<"$said"))" key Enter
  eval 'd.until(() => d.rows().some((r) => r.endsWith("cutting")), "his words wait on the splitter")'
  eval "$script" key Enter
  eval 'd.until(async () => (await d.view()).box.stretches[0]?.pieces.length === 3, "the splitter cuts his words in three")'
  eval 'd.until(async () => (await d.view()).box.stretches[1]?.uncut.length > 0, "the script is in the brain")'
  eval "$drop"
  eval "$correct"
  eval 'd.until(() => !d.rows().some((r) => r.includes("tool cut")), "the dropped script has left the box")'
  shot "$shots/2-three-rows-placed.png"
  eval 'd.until(async () => (await d.piece("Oh, and"))?.sent != null && (await d.piece("The dashboard"))?.sent != null, "both pieces are sent")'
  sleep 1500
  shot "$shots/3-piece-sent.png"
  eval 'd.until(() => d.rows().length === 1, "the sent rows have left; the lost piece stays")'
  shot "$shots/4-what-went-nowhere.png"
  eval '(async () => { (await d.view()).box.splitter = "0000000000000007.1.0"; d.set("Water the plants on Friday."); return "the box will write beside a splitter that does not exist"; })()'
  key Enter
  eval 'd.until(() => d.rows().some((r) => r.startsWith("Water the plants") && r.includes("not taken")), "the refused stretch shows, not taken")'
  shot "$shots/5-refused-stretch.png"
  click "#box .refused button[title='Drop']"
  cdp Network.enable '{}' cdp Network.emulateNetworkConditions "$offline"
  eval '(async () => { (await d.tab()).ws.close(); return "the tab'"'"'s link is cut"; })()'
  click "#box textarea" eval 'd.set("Book the dentist for Thursday.")' key Enter
  eval 'd.until(() => d.rows().some((r) => r.startsWith("Book the dentist") && r.includes("kept here")), "the stretch shows kept here")'
  shot "$shots/1-kept-here-offline.png"
)
CHROME=${CHROME:-$HOME/.cache/puppeteer/chrome/linux-152.0.7977.54/chrome-linux64/chrome} \
  nice -n 19 node dev/drive.mjs page --brain "$brain" --size 1400x900 --timeout 400 "${page[@]}" | grep -v '^  \|^console, its last\|^the run' | sed 's/^"\(.*\)"$/\1/'
