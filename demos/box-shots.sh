#!/usr/bin/env bash
# What his box shows, as pictures of the real page at 1400 px wide, in
# .drive.ignore/shots/: headless Chromium on the scratch brain `box-shots`.
# Free: every role on the scripted model; synthetic words only.
# He says three things in one breath; the splitter sends two to chats and
# puts the third on nothing, which stays red, as lost. The scripted
# splitter takes its script from a second stretch, which the demo drops
# as he would and waits out, so the pictures hold only a person's words.
# 1-cutting.png        his words, kept, while the splitter cuts them
# 2-waiting.png        one piece sent, one waiting on its hairline, one lost
# 3-sent.png           both sent; the lost piece still there, red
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
intake=$(act chat chat "$work" "Intake agent design
say On it." | cut -d' ' -f2)

helpers='window.d = {
  mod: (n) => import(document.querySelector("script[type=module]").src.replace(/[^/]*$/, n)),
  view: async () => (await d.mod("map.js")).view ?? { box: { stretches: [] } },
  set(text) { const f = document.querySelector("#box textarea"); f.value = text; f.dispatchEvent(new Event("input")); },
  rows: () => [...document.querySelectorAll("#box .rows .row")].map((r) => r.innerText.replace(/\s+/g, " ").trim()),
  async until(f, what, ms = 150000) {
    const end = Date.now() + ms;
    while (!(await f())) { if (Date.now() > end) throw new Error("FAILED: waited for: " + what + "; the rows: " + JSON.stringify(d.rows())); await new Promise((r) => setTimeout(r, 200)); }
    return "ok: " + what;
  },
  piece: async (start) => (await d.view()).box.stretches[0]?.pieces.find((p) => p.text.startsWith(start)),
}; "helpers ready"'

said='The dashboard colours are too dark, the text is hard to read. Oh, and I still owe an answer on the intake agent'"'"'s design question. Hmm, where was I.'
script='(async () => {
  const v = await d.view(), label = "max-" + v.box.stretches[0].words.slice(0, 8);
  const pieces = [
    { ends: "hard to read.", to: "'"$dash"'", about: "Dashboard colours" },
    { ends: "design question.", to: "list", about: "Answer the intake design question" },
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
# He corrects the second piece's place, from his list to the intake chat.
replace='(async () => {
  const p = await d.piece("Oh, and");
  await new Promise((r) => setTimeout(r, Math.max(0, p.changed + 80000 - Date.now())));
  const s = [...document.querySelectorAll("#box .row")].find((r) => r.innerText.startsWith("Oh, and")).querySelector("select");
  s.value = "'"$intake"'"; s.dispatchEvent(new Event("change"));
  return "he puts the second piece in the intake chat";
})()'

page=(
  wait "#box textarea" eval "$helpers"
  click "#box textarea" eval "d.set($(jq -Rs . <<<"$said"))" key Enter
  eval 'd.until(() => d.rows().some((r) => r.endsWith("cutting")), "his words wait on the splitter")'
  shot "$shots/1-cutting.png"
  eval "$script" key Enter
  eval 'd.until(async () => (await d.view()).box.stretches[0]?.pieces.length === 3, "the splitter cuts his words in three")'
  eval 'd.until(async () => (await d.view()).box.stretches[1]?.uncut.length > 0, "the script is in the brain")'
  eval "$drop"
  eval "$replace"
  eval 'd.until(async () => (await d.piece("The dashboard"))?.sent != null, "the first piece is sent")'
  eval 'd.until(() => !d.rows().some((r) => r.includes("tool cut")), "the dropped script has left the box")'
  shot "$shots/2-waiting.png"
  eval 'd.until(async () => (await d.piece("Oh, and"))?.sent != null, "the second piece is sent")'
  sleep 1500
  shot "$shots/3-sent.png"
)
CHROME=${CHROME:-$HOME/.cache/puppeteer/chrome/linux-152.0.7977.54/chrome-linux64/chrome} \
  nice -n 19 node dev/drive.mjs page --brain "$brain" --size 1400x900 --timeout 300 "${page[@]}" | grep -v '^  \|^console, its last\|^the run' | sed 's/^"\(.*\)"$/\1/'
