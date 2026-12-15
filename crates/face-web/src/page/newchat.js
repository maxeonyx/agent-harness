import { $, el, getJson, panel } from "./base.js";
import { byId, graph, view } from "./map.js";
import { fit } from "./camera.js";
import { dot, drawMap } from "./draw.js";
import { closeNode, go, mini, NEW, openId, start, title } from "./card.js";
import { compose, dictate, dictation, drafts, giveBack, newTuning, renderTune, say, takeWords } from "./compose.js";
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
  title.textContent = "New chat";
  title.title = "";
  dot(mini, null);
  $(".ctx", panel).hidden = true;
  const picks = $(".picks", compose);
  if (!picks) return;
  // `chat` first: the everyday one.
  const roles = [...view.roles].sort((a, b) => (b.name === "chat") - (a.name === "chat"));
  const tabs = roles.map((r) => {
    const b = el("button", "pick role", r.name); b.type = "button";
    b.onpointerdown = (e) => e.preventDefault();
    b.onclick = () => { drafts.set("new:role", r.name); mark(); renderTune(null); };
    return b;
  });
  const mark = () => tabs.forEach((b) => {
    const on = b.textContent === newRole()?.name;
    b.classList.toggle("on", on);
    b.setAttribute("aria-pressed", on);
  });
  mark();
  picks.replaceChildren(...(tabs.length > 1 ? tabs : []));
  renderTune(null);
  // Listening from the press that opened it, never from a reload onto the
  // open card or a return to it in history: no press of his opened those,
  // and without one the browser keeps the microphone's audio silent.
  if (can.dictation && !dictation && navigator.userActivation?.isActive !== false) dictate(false);
}
// The role a new chat starts in: the one Max last tapped, or `chat`.
export const newRole = () => roleNamed(drafts.get("new:role")) || roleNamed("chat") || view.roles[0];
const roleNamed = (name) => view.roles.find((r) => r.name === name);
// A name from a mandate: its first line with words, as plain text (no
// heading, quote or list mark, code ticks, emphasis or link target), to its
// first clause's end, at most six words. A clause ends at punctuation
// before a space, so `./run.sh` and 3.5 stay whole. The test tab's
// `name_from` (crates/brain/examples/device) is the same rule.
const plain = (line) => line
  .replace(/^\s*(#+|>|[-*+]|\d+[.)])\s+/, "")
  .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
  .replace(/`|\*\*|__/g, "")
  .replace(/(^|\s)[*_]+|[*_]+(?=\s|$)/g, "$1")
  .trim();
const nameFrom = (text) => {
  const line = text.split("\n").map(plain).find((l) => l) ?? "";
  const words = line.split(/[.,;:!?](?=\s|$)/)[0].split(/\s+/).filter(Boolean).slice(0, 6).join(" ");
  return words.length > 40 ? `${words.slice(0, 39)}…` : words;
};
export async function startNew(text, files) {
  const role = newRole();
  if (!role) return say("This brain has no roles", true);
  if (role.workdir && !view.local) return say("This brain has no limb on its machine", true);
  if (!text.trim()) return say("Write what it is for", true);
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
let hits = [], chosen = 0, asking = 0;
export function startFind() { findEl.hidden = false; findEl.focus(); findEl.select(); }
function endFind() {
  findEl.hidden = foundEl.hidden = true; findEl.value = ""; finding = ""; found = new Set(); hits = [];
  findEl.blur(); if (view) drawMap();
}
findEl.addEventListener("input", () => {
  finding = findEl.value.trim().toLowerCase();
  const q = finding, ask = ++asking;
  // Names and mandates are in the view: they list at once, words follow.
  hits = q ? [...view.tasks].filter((t) => `${t.name}\n${t.mandate || ""}`.toLowerCase().includes(q))
    .map((t) => ({ task: t.id })) : [];
  showFound();
  if (!q) return;
  setTimeout(() => {
    if (ask !== asking) return;
    getJson(`/find?q=${encodeURIComponent(q)}`, `finding chats that said ${JSON.stringify(q)}`, []).then((said) => {
      if (ask !== asking) return;
      const named = new Map(hits.map((h) => [h.task, h]));
      for (const h of said) named.set(h.task, { ...named.get(h.task), ...h });
      hits = [...named.values()];
      showFound();
    });
  }, 150);
});
function showFound() {
  const seq = (h) => byId[h.task]?.created.seq ?? -1;
  hits = hits.filter((h) => byId[h.task]).sort((a, b) => seq(b) - seq(a));
  chosen = 0;
  found = new Set(hits.map((h) => h.task));
  // A folded project matches through what it folds.
  for (const c of graph.comps) if (c.folded && c.tasks.some((t) => found.has(t.id))) found.add(c.root.id);
  foundEl.replaceChildren(...hits.map((h, i) => {
    const row = el("button", "hit");
    row.type = "button";
    row.append(el("span", "name", byId[h.task].name));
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
  if (finding && !hits.length) foundEl.append(el("div", "none", "Nothing said matches"));
  choose(0);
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
    if (!$(".mix", panel).hidden) { $(".mix", panel).hidden = true; return; }
    if (openId) closeNode();
    return;
  }
  if ((e.key === "k" && (e.ctrlKey || e.metaKey)) || (e.key === "/" && !typing)) { e.preventDefault(); startFind(); return; }
  if (!typing && (e.key === "f" || e.key === "F") && !e.ctrlKey && !e.metaKey && !openId) fit(true);
});

