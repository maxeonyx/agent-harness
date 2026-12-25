import { $, bare, capital, dated, el, getJson, panel } from "./base.js";
import { ancestry, byId, successor, view } from "./map.js";
import { fit } from "./camera.js";
import { drawMap } from "./draw.js";
import { closeFind, closeMix, closeNode, findHere, go, NEW, openId, start } from "./card.js";
import { compose, dictate, dictation, drafts, giveBack, inform, newTuning, renderTune, say, takeWords } from "./compose.js";
import { can } from "./tab.js";
import { closeCloseup } from "./closeup.js";
import { saidIn } from "./looking.js";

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
  const roles = view.roles.filter((r) => r.startable).sort((a, b) => (b.name === "chat") - (a.name === "chat"));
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
export const newRole = () => roleNamed(drafts.get("new:role")) || roleNamed("chat") || view.roles.find((r) => r.startable);
const roleNamed = (name) => view.roles.find((r) => r.name === name && r.startable);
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

// A fork of his chat `t`: a new chat that begins knowing what `t` knows now,
// for what he wrote, in the role, directory and tuning `t` has. `t` goes on.
export const startFork = (t, text, files, after) => start({ name: nameFrom(saidIn(text)), scope: "Max", origin: { Fork: { from: t.id } } }, text, files, after);

// ─── Finding a chat ────────────────────────────────────────────────────────
// Ctrl+K, /, or the find button: the chats he may mean are listed under the
// box, each with whose it is, when, and what matched, and stay lit on the map
// while the rest fades. Those named so are listed at once; a search of all
// that was said takes seconds, and what it finds is listed beneath them, a
// chat's match in its words a row of its own, so that no row he has seen
// moves or changes what it opens. In each part his own chats come before the
// agents', then the latest first. Enter or a click opens one, at the
// match, and an Enter before there is one opens the first to come; the arrows
// choose; Esc lets it go. The words are searched by the face
// (`/find`), which holds every context; the page holds only the open one.
// With nothing typed, it lists what waits for him, then his latest other
// chats, as they were when it opened, so none moves under his finger. The
// latest to wait is first: he goes on with what has just come back to him.
const findEl = $("#find"), foundEl = $("#found"), noteEl = el("div", "none");
export let finding = "", found = new Set();
const OTHERS = 10;
let hits = [], chosen = 0, asking = 0, entered = false;
export function startFind() {
  if (findEl.hidden) { findEl.hidden = false; seek(); }
  findEl.focus(); findEl.select();
}
function endFind() {
  findEl.hidden = foundEl.hidden = true; findEl.value = ""; finding = ""; found = new Set(); hits = []; asking++;
  findEl.blur(); if (view) drawMap();
}
findEl.addEventListener("input", seek);
function seek() {
  const dimmed = finding !== "", ask = ++asking, q = finding = bare(findEl.value.trim());
  hits = []; found = new Set(); entered = false;
  foundEl.replaceChildren(noteEl);
  const latest = (tasks) => tasks.map((t) => ({ task: t.id, at: t.waiting?.since ?? t.created.at, his: !t.owner }))
    .sort((a, b) => Number(b.his) - Number(a.his) || b.at - a.at);
  noteEl.hidden = !q;
  if (!q) {
    const queue = view?.queue ?? [], waits = new Set(queue.map((w) => w.task));
    addFound(queue.filter((w) => w.task !== openId).map((w) => ({ task: w.task, at: w.since })).sort((a, b) => b.at - a.at), "Your turn");
    addFound(latest((view?.tasks ?? []).filter((t) => !t.owner && !waits.has(t.id) && t.id !== openId && successor(t.id) === t.id)).slice(0, OTHERS), "Your other chats");
    foundEl.hidden = !hits.length;
    choose(0);
    if (dimmed) drawMap();
    return;
  }
  foundEl.hidden = false;
  addFound(latest(view.tasks.filter((t) => bare(t.name).includes(q))));
  choose(0);
  drawMap();
  noteEl.textContent = "Searching what was said…";
  setTimeout(() => {
    if (ask !== asking) return;
    getJson(`/find?q=${encodeURIComponent(q)}`, `finding chats that said ${JSON.stringify(q)}`, null).then((said) => {
      if (ask !== asking) return;
      const first = hits.length === 0;
      addFound(said ?? []);
      if (entered && hits.length) return open(0);
      if (first) choose(0);
      drawMap();
      noteEl.textContent = said ? "Nothing said matches" : "The search failed: type again to retry";
      noteEl.hidden = !!said && hits.length > 0;
    });
  }, 150);
}
// `more` listed under what is, beneath `heading` if it has one.
function addFound(more, heading = "") {
  // A task folded away (`folded`, its fold's root) is found through its fold.
  more = more.filter((h) => byId[h.task] || byId[h.folded]);
  const from = hits.length;
  if (heading && more.length) noteEl.before(el("div", "heading", heading));
  hits.push(...more);
  for (const h of more) { found.add(h.task); if (h.folded) found.add(h.folded); }
  noteEl.before(...more.map((h, i) => {
    const row = el("button", "hit");
    row.type = "button";
    const of = byId[h.task] ? ancestry(byId[h.task])[0] : ancestry(byId[h.folded])[0] ?? byId[h.folded];
    const line = el("div", "line");
    line.append(el("span", "name", byId[h.task]?.name ?? h.name), el("span", "of", of && `↑ ${of.name}`));
    if (h.hits > 1) line.append(el("span", "count", `${h.hits} places`));
    if (h.at != null) line.append(el("span", "at", dated(h.at)));
    row.append(line);
    if (h.snippet) {
      const words = el("span", "said", h.snippet.before);
      words.append(el("mark", "", h.snippet.match), h.snippet.after);
      row.append(words);
    }
    row.onmousedown = (e) => e.preventDefault();
    row.onclick = () => open(from + i);
    return row;
  }));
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
  if (!h) { entered = true; return; }
  endFind();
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
    if (closeCloseup()) return;
    if (!$(".viewer", panel).hidden) { $(".viewer", panel).hidden = true; return; }
    if (closeMix() || closeFind()) return;
    if (openId) closeNode();
    return;
  }
  // Once in the box, Ctrl+F is the browser's own find.
  if (e.key === "f" && (e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && !e.target.closest?.(".find") && (closeCloseup(), findHere())) { e.preventDefault(); return; }
  if ((e.key === "k" && (e.ctrlKey || e.metaKey)) || (e.key === "/" && !typing)) { e.preventDefault(); startFind(); return; }
  if (!typing && (e.key === "f" || e.key === "F") && !e.ctrlKey && !e.metaKey && !openId) fit(true);
});

