import { $, capital, el, getJson, panel } from "./base.js";
import { byId, view } from "./map.js";
import { fit } from "./camera.js";
import { drawMap } from "./draw.js";
import { closeFind, closeMix, closeNode, findHere, go, NEW, openId, start } from "./card.js";
import { compose, dictate, dictation, drafts, giveBack, inform, newTuning, renderTune, say, takeWords } from "./compose.js";
import { can } from "./tab.js";

// ─── A new chat, in Max's own scope ───────────────────────────────────────
// A double click on the ground, or +, opens a small card there on a chat
// that does not exist yet: the same staging box as every chat, listening
// already, so he only has to say what it is for. Under the box, its role,
// each one tap away; nothing else is asked. A role that works in a
// directory starts in his home, `~`, on this machine: where the work is
// can follow from what he says. Sending starts it: the words are its
// mandate, what is attached reaches it with them, and the card becomes the
// chat where it is.
export function buildNew() {
  const picks = $(".picks", compose);
  if (!picks) return;
  // `chat` first: the everyday one.
  const roles = [...view.roles].sort((a, b) => (b.name === "chat") - (a.name === "chat"));
  const tabs = roles.map((r) => {
    const b = el("button", "pick role", capital(r.name)); b.type = "button"; b.dataset.role = r.name;
    b.onpointerdown = (e) => e.preventDefault();
    b.onclick = () => { drafts.set("new:role", r.name); mark(); renderTune(null); };
    return b;
  });
  const mark = () => tabs.forEach((b) => {
    const on = b.dataset.role === newRole()?.name;
    b.classList.toggle("on", on);
    b.setAttribute("aria-pressed", on);
  });
  mark();
  picks.replaceChildren(...(tabs.length > 1 ? tabs : []));
  renderTune(null);
  // Listening from the press that opened it, never from a reload onto the
  // open card or a return to it in history: no press of his opened those,
  // and without one the browser keeps the microphone's audio silent.
  if (can.dictation && !dictation && navigator.userActivation?.isActive !== false) dictate();
}
// The role a new chat starts in: the one Max last tapped, or `chat`.
export const newRole = () => roleNamed(drafts.get("new:role")) || roleNamed("chat") || view.roles[0];
const roleNamed = (name) => view.roles.find((r) => r.name === name);
// A name from a mandate: a clause of it, as plain text (no heading, quote or
// list mark, code ticks, emphasis or link target), at most six words: the
// first that names no other chat, so chats that start alike are told apart;
// or, when each does, the first and a number. A clause ends at a line's end
// or punctuation before a space, so `./run.sh` and 3.5 stay whole. The test
// tab's `name_from` (crates/brain/examples/device) is the same rule.
const plain = (line) => line
  .replace(/^\s*(#+|>|[-*+]|\d+[.)])\s+/, "")
  .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
  .replace(/`|\*\*|__/g, "")
  .replace(/(^|\s)[*_]+|[*_]+(?=\s|$)/g, "$1")
  .trim();
const nameFrom = (text) => {
  const taken = new Set(view.tasks.map((t) => t.name));
  const names = text.split("\n").map(plain).flatMap((line) => line.split(/[.,;:!?](?=\s|$)/)).map((clause) => {
    const words = clause.split(/\s+/).filter(Boolean).slice(0, 6).join(" ");
    return words.length > 40 ? `${words.slice(0, 39)}…` : words;
  }).filter(Boolean);
  const free = names.find((n) => !taken.has(n));
  if (free || !names.length) return free ?? "";
  let k = 2;
  while (taken.has(`${names[0]} ${k}`)) k++;
  return `${names[0]} ${k}`;
};
export async function startNew(text, files) {
  const role = newRole();
  if (!role) return say("This brain has no roles", true);
  if (role.workdir && !view.local) return say("This brain has no limb on its machine", true);
  if (!text.trim()) return inform("Write what it is for");
  takeWords(NEW);
  const workdir = role.workdir ? { limb: view.local, dir: "~" } : undefined;
  const fresh = { Fresh: { role: role.id, workdir } };
  const why = await start({ name: nameFrom(text), scope: "Max", origin: fresh, tuning: newTuning() }, text, files);
  if (why) { giveBack(NEW, text, files); return say(`Not started: ${why}`, true); }
}

// ─── Finding a chat ────────────────────────────────────────────────────────
// Ctrl+K, /, or the find button: the chats whose name, mandate or words match are listed
// under the box, newest first, each with what matched, and stay lit on the
// map while the rest fades. Enter or a click opens one at the match; the
// arrows choose; Esc lets it go. The words are searched by the face
// (`/find`), which holds every context; the page holds only the open one.
const findEl = $("#find"), foundEl = $("#found");
export let finding = "", found = new Set();
let hits = [], chosen = 0, asking = 0, answer = "";
export function startFind() { findEl.hidden = false; findEl.focus(); findEl.select(); }
function endFind() {
  findEl.hidden = foundEl.hidden = true; findEl.value = ""; finding = ""; found = new Set(); hits = [];
  findEl.blur(); if (view) drawMap();
}
findEl.addEventListener("input", () => {
  finding = findEl.value.trim().toLowerCase();
  const q = finding, ask = ++asking;
  // Names are in the view: they list at once; what was said, mandates
  // included, follows.
  hits = q ? [...view.tasks].filter((t) => t.name.toLowerCase().includes(q))
    .map((t) => ({ task: t.id })) : [];
  answer = "Searching what was said…";
  showFound();
  if (!q) return;
  setTimeout(() => {
    if (ask !== asking) return;
    getJson(`/find?q=${encodeURIComponent(q)}`, `finding chats that said ${JSON.stringify(q)}`, null).then((said) => {
      if (ask !== asking) return;
      const picked = hits[chosen]?.task, named = new Map(hits.map((h) => [h.task, h]));
      for (const h of said ?? []) named.set(h.task, { ...named.get(h.task), ...h });
      hits = [...named.values()];
      answer = said ? "Nothing said matches" : "The search failed: type again to retry";
      showFound(picked);
    });
  }, 150);
});
// The hits listed, `picked`'s chosen, or the first: what was said comes a
// moment after the names, and must not change what Enter opens.
function showFound(picked) {
  // A task folded away (`folded`, its fold's root) matches through its fold.
  const seq = (h) => byId[h.task]?.created.seq ?? byId[h.folded]?.created.seq ?? -1;
  hits = hits.filter((h) => byId[h.task] || byId[h.folded]).sort((a, b) => seq(b) - seq(a));
  found = new Set(hits.flatMap((h) => (h.folded ? [h.task, h.folded] : [h.task])));
  foundEl.replaceChildren(...hits.map((h, i) => {
    const row = el("button", "hit");
    row.type = "button";
    row.append(el("span", "name", byId[h.task]?.name ?? h.name));
    if (h.hits > 1) row.append(el("span", "count", `${h.hits} places`));
    if (h.snippet) {
      const words = el("span", "said", h.snippet.before);
      words.append(el("mark", "", h.snippet.match), h.snippet.after);
      row.append(words);
    }
    row.onmousedown = (e) => e.preventDefault();
    row.onclick = () => open(i);
    return row;
  }));
  foundEl.hidden = !finding;
  if (finding && !hits.length) foundEl.append(el("div", "none", answer));
  choose(Math.max(0, hits.findIndex((h) => h.task === picked)));
  drawMap();
}
function choose(i) {
  const rows = foundEl.querySelectorAll(".hit");
  if (!rows.length) return;
  chosen = (i + rows.length) % rows.length;
  rows.forEach((r, k) => r.classList.toggle("chosen", k === chosen));
  rows[chosen].scrollIntoView({ block: "nearest" });
}
function open(i) {
  const h = hits[i];
  endFind();
  if (!h) return;
  go(h.task, h.entry);
}
findEl.addEventListener("keydown", (e) => {
  if (e.key === "Enter") { e.preventDefault(); open(chosen); }
  else if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); choose(chosen + (e.key === "ArrowDown" ? 1 : -1)); }
  else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); endFind(); }
});
findEl.addEventListener("blur", () => { if (!finding) endFind(); });

addEventListener("keydown", (e) => {
  const typing = e.target.closest?.("input, textarea, select, [contenteditable]");
  if (e.key === "Escape") {
    if (!$(".viewer", panel).hidden) { $(".viewer", panel).hidden = true; return; }
    if (closeMix() || closeFind()) return;
    if (openId) closeNode();
    return;
  }
  // Once in the box, Ctrl+F is the browser's own find.
  if (e.key === "f" && (e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && !e.target.closest?.(".find") && findHere()) { e.preventDefault(); return; }
  if ((e.key === "k" && (e.ctrlKey || e.metaKey)) || (e.key === "/" && !typing)) { e.preventDefault(); startFind(); return; }
  if (!typing && (e.key === "f" || e.key === "F") && !e.ctrlKey && !e.metaKey && !openId) fit(true);
});

