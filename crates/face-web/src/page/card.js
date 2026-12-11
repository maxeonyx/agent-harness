import { $, el, kTokens, logEl, panel } from "./base.js";
import { act, digest } from "./tab.js";
import { byId, graph, parentOf, unfolded, view } from "./map.js";
import { cam, camFor, cardRect, cardShown, closing, coverCheck, dotRect, fly, framed, framing, heldAt, newPoint, refocus, seam, seamFor, setCardShown, setFramed, setSeam } from "./camera.js";
import { dot, nodeEls, rebuild, render } from "./draw.js";
import { hideTip, hoverable } from "./hover.js";
import { actionButton, actionsKey, actionsOf } from "./actions.js";
import { blocksOf, contextOf, renderLog, scrollTo, stopFollowing } from "./log.js";
import { dressWindow } from "./ground.js";
import { buildCompose, dictation, renderComposeState, say, stopDictation } from "./compose.js";
import { buildNew } from "./newchat.js";

// ─── Opening a node ────────────────────────────────────────────────────────
// The URL names the open node, so back closes it and a middle click opens a
// node in a tab of its own. Going from one card to another replaces the
// entry, so back always goes to the map. `#TASK` opens a chat at its end;
// `#TASK@ENTRY` opens it at that entry of its log, and `#TASK@CALL` at the
// entry that made that call (`land`, log.js).
export let openId = null, saved = null, moving = Promise.resolve();
let stay = false;
// The card's id for a chat not started yet.
export const NEW = "new";

// Each entry this document pushes is marked as its own: back from it stays
// in this page. Back from one it did not push (the page reloaded on a card)
// would leave it, so closing that card replaces the entry instead.
const DOC = Math.random().toString(36).slice(2);
function show(id, at) {
  const hash = at ? `#${id}@${at}` : `#${id}`;
  if (location.hash === hash) return route();
  if (history.state?.node) history.replaceState({ node: id, doc: history.state.doc }, "", hash);
  else history.pushState({ node: id, doc: DOC }, "", hash);
  route();
}
export function go(id, at) {
  clearTimeout(closing);
  show(id, at);
}
// The task and the entry a hash names.
export function hashed() {
  const [task, at] = location.hash.slice(1).split("@");
  return { task: task || null, at: at || null };
}
export function closeNode() {
  if (!openId) return;
  if (history.state?.node && history.state.doc === DOC) history.back();
  else { history.replaceState(null, "", location.pathname); route(); }
}
// A new hash fires popstate, then hashchange: routing on both opened it twice.
addEventListener("popstate", route);

export function route() {
  const { task: id, at } = hashed();
  const known = id && (byId[id] || (id === NEW && view));
  moving = moving.then(() => transition(known ? id : id && !view ? id : null, at));
}

async function transition(to, entry) {
  // Already open: to that entry, or to its end.
  if (to === openId) { if (to && logState) { if (entry) logState.at = entry; else logState.follow = true; renderPanel(); } return; }
  if (to && (!view || (!byId[to] && to !== NEW))) { pendingOpen = { id: to, at: entry }; return; }
  const from = openId;
  if (from) leave();
  hideTip();
  if (!to) {
    // Back to the map as it was: framing all of it, or where Max left it.
    // The bottom bar comes back first: framing fits the map to the room it leaves.
    const card = cardShown, dot = dotRect(from);
    openId = null; setSeam(null);
    coverCheck();
    const back = saved?.framed ? framing() : saved?.cam;
    setFramed(!!saved?.framed);
    saved = null;
    await fly(back || null, { T: 200, cardFrom: card, cardTo: card && dot, box: card });
    if (!openId) { panel.hidden = true; panel.style.clipPath = ""; panel.style.transform = ""; setCardShown(null); coverCheck(); }
    nodeEls.get(from)?.classList.remove("selected");
    render();
    return;
  }
  // Unfold a finished project to reach a node in it.
  const comp = graph.comps.find((c) => c.tasks.some((t) => t.id === to));
  if (comp?.folded && comp.root.id !== to) { unfolded.add(comp.root.id); await rebuild(); }
  if (!saved) saved = { cam: { ...cam }, framed };
  const was = cardShown, keep = stay && was;
  stay = false;
  openId = to;
  // Built before it is sized: a new chat's card is as tall as what it holds.
  panel.hidden = false;
  buildPanel(to, entry);
  setSeam(seamFor(to));
  if (!seam) { openId = null; panel.hidden = true; return; }
  const r = cardRect(seam);
  // Opened from the map, the card holds the node where it was on screen; a
  // task made from the open card (a new chat started, a chat continued, an
  // aside) takes the card's place as it is.
  const at = keep ? { x: r.x + r.w / 2, y: r.y, sx: cam.x + (was.x + was.w / 2) * cam.k, sy: cam.y + was.y * cam.k }
    : to === NEW ? { x: newPoint.x, y: newPoint.y - 14, sx: newPoint.sx, sy: newPoint.sy - 14 } : heldAt(to);
  setFramed(false);
  $("#empty").hidden = true;
  if (from) nodeEls.get(from)?.classList.remove("selected");
  nodeEls.get(to)?.classList.add("selected");
  await fly(camFor(r, at), { T: 260, cardFrom: from && was ? { ...was } : dotRect(to), cardTo: r, box: r });
  if (openId === to) { panel.style.clipPath = ""; panel.style.transform = ""; }
  if (!matchMedia("(pointer: coarse)").matches) $(".compose textarea", panel)?.focus({ preventScroll: true });
}
let pendingOpen = null;
// Open the node a route asked for before the view knew it, once it does.
export function openPending() {
  if (!pendingOpen || !byId[pendingOpen.id]) return false;
  const { id, at } = pendingOpen;
  pendingOpen = null;
  show(id, at);
  return true;
}
// Go to a task made from the open card, the card keeping its place.
export function goStaying(id) { stay = true; go(id); }
// What an open card holds that closing it lets go.
function leave() {
  stopFollowing();
  if (dictation) stopDictation();
  logState = null;
  if (title.isContentEditable) endRename(false);
}

// ─── The card: who, how full, what it says, what Max writes ───────────────
export let logState = null;
export const title = $(".title", panel), mini = $(".mini", panel);
// The task it belongs to, one click away.
const up = el("button", "up");
up.type = "button";
title.after(up);
up.onclick = () => { const p = parentOf(byId[openId] || {}); if (p) go(p); };
function buildPanel(id, at) {
  logState = { id, at, head: undefined, rendered: [], rows: new Map(), group: null, exact: false, follow: true };
  // The page goes with the rest; renderLog's `placeSheet` puts it back.
  logEl.replaceChildren();
  logEl.classList.remove("exact");
  $(".viewer", panel).hidden = true;
  $(".mix", panel).hidden = true;
  scrollTo(0);
  panel.classList.toggle("fresh", id === NEW);
  up.hidden = true;
  buildCompose(id);
  coverCheck();
  if (id === NEW) buildNew();
  else renderPanel();
}
// Closed when a touch that is a tap lifts, not at its click: a tap that
// stops the log's fling gets no click. A touch that moved is no tap. A
// mouse or a key closes it with its click.
const x = $(".x", panel);
let down = null, lifted = -Infinity;
x.addEventListener("pointerdown", (e) => { down = { x: e.clientX, y: e.clientY }; });
x.addEventListener("pointermove", (e) => { if (down && Math.hypot(e.clientX - down.x, e.clientY - down.y) > 10) down = null; });
x.addEventListener("pointerup", (e) => {
  if (e.pointerType === "mouse" || !down) return;
  lifted = e.timeStamp;
  closeNode();
});
x.onclick = (e) => { if (e.timeStamp - lifted > 1000) closeNode(); };
hoverable(mini, () => openId);
mini.onclick = refocus;

export function renderPanel() {
  const t = byId[openId];
  if (!t) return;
  dot(mini, t);
  if (!title.isContentEditable && title.textContent !== t.name) title.textContent = t.name;
  title.title = "Double-click to rename";
  const parent = byId[parentOf(t)];
  up.hidden = !parent;
  if (parent && up.textContent !== `↑ ${parent.name}`) { up.textContent = `↑ ${parent.name}`; up.title = `Open ${parent.name}`; }
  const ctx = $(".ctx", panel);
  ctx.hidden = !t.tokens;
  if (t.tokens) {
    const f = fullness(t);
    ctx.className = `ctx${f > .8 ? " high" : ""}`;
    ctx.title = `${kTokens(t.tokens.context)} of ${kTokens(t.window)} context: what it holds`;
    if (!ctx.firstChild) { const i = el("i"); i.append(el("b")); ctx.append(i); }
    $("b", ctx).style.width = `${Math.max(2, Math.round(f * 100))}%`;
  }
  const mix = $(".mix", panel);
  if (!t.tokens) mix.hidden = true;
  else if (!mix.hidden) renderMix(t);
  renderControls(t);
  dressWindow(t);
  renderLog(t);
  renderComposeState(t);
}

// The name is renamed where it is: a double click, then Enter.
title.addEventListener("dblclick", () => {
  if (!byId[openId]) return;
  title.contentEditable = "plaintext-only";
  title.focus();
  getSelection().selectAllChildren(title);
});
title.addEventListener("keydown", (e) => {
  if (e.key === "Enter") { e.preventDefault(); endRename(true); }
  if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); endRename(false); }
});
title.addEventListener("blur", () => { if (title.isContentEditable) endRename(true); });
async function endRename(keep) {
  const t = byId[openId], name = title.textContent.trim();
  title.removeAttribute("contenteditable");
  if (!t || !keep || !name || name === t.name) { title.textContent = t?.name || ""; return; }
  const why = await act({ Task: [t.id, { Renamed: name }] });
  if (why) { title.textContent = t.name; say(`Not renamed: ${why}`, true); }
}

// How full a task's context is after its last response, of its model's window.
const fullness = (t) => t.tokens && t.window ? Math.min(1, t.tokens.context / t.window) : 0;

// What a context holds: its token count after its last response, split by
// what each part of the context is, in proportion to its size (an estimate:
// the provider counts only the whole). A thinking block's size includes its
// signature, which grows with the whole thinking, not just the summary shown.
const MIX = [
  ["system", "System prompt", "#141413"], ["tools", "Tool definitions", "#6b6a64"],
  ["mandate", "Mandate and brief", "#a19f96"], ["max", "Your words", "#7a1f22"],
  ["notes", "Harness notes", "#c9c4b4"], ["said", "Its words", "#4f6d8a"],
  ["thinking", "Its thinking", "#b8a1c9"], ["calls", "Its tool calls", "#8aa1b8"],
  ["results", "Tool results", "#6c8f5e"],
];
function mixOf(chain) {
  const m = Object.fromEntries(MIX.map(([k]) => [k, 0]));
  // A thinking block runs about 5 characters a token, signature included;
  // the rest of a context about 2.7 (measured on the work brain, Dec 2026).
  const size = (b) => b.type === "image" ? 6000
    : b.type === "thinking" || b.type === "redacted_thinking" ? JSON.stringify(b).length * 2.7 / 5
    : JSON.stringify(b).length;
  for (const e of chain) {
    if (e.role === "root") { m.system += (e.system || "").length; m.tools += (e.tools || "").length; continue; }
    blocksOf(e).forEach((b, k) => {
      const who = e.role === "user" ? (e.by || [])[k]?.by || "harness" : null;
      const into = b.type === "tool_result" ? "results" : b.type === "tool_use" ? "calls"
        : b.type === "thinking" || b.type === "redacted_thinking" ? "thinking"
        : e.role === "assistant" ? "said" : who === "max" || who === "prompt" ? "max"
        : who === "mandate" || who === "brief" ? "mandate" : "notes";
      m[into] += size(b);
    });
  }
  return m;
}
async function renderMix(t) {
  const box = $(".mix", panel);
  const key = `${t.id}:${t.head}:${t.tokens?.context}:${logState?.exact}`;
  if (box.dataset.key === key) return;
  box.dataset.key = key;
  const chain = t.head ? await contextOf(t.head) : null;
  if (!chain || box.dataset.key !== key) return;
  const m = mixOf(chain), total = Object.values(m).reduce((a, b) => a + b, 0) || 1, tokens = t.tokens?.context || 0;
  const stack = el("div", "stack"), table = el("table");
  for (const [k, label, colour] of MIX) {
    if (!m[k]) continue;
    const b = el("b"); b.style.width = `${(m[k] / total) * 100}%`; b.style.background = colour; b.title = label; stack.append(b);
    const sw = el("i"); sw.style.background = colour;
    const tr = el("tr"), name = el("td"); name.append(sw, label);
    tr.append(name, el("td", "n", `≈${kTokens(Math.round(tokens * m[k] / total))}`), el("td", "n", `${Math.round(m[k] / total * 100)}%`));
    table.append(tr);
  }
  const head = el("div", "sum");
  head.title = "After its last response";
  const fact = (label, value, rest) => { const s = el("span", null, `${label} `); s.append(el("b", null, value), rest); return s; };
  head.append(fact("Context", kTokens(tokens), ` of ${kTokens(t.window)}, ${Math.round(fullness(t) * 100)}%`), fact("Output", kTokens(t.tokens?.output), ""));
  const exact = el("button", `btn${logState?.exact ? " armed" : ""}`, "As sent");
  exact.type = "button";
  exact.title = "The log as the exact context the model was sent";
  exact.onclick = () => {
    const id = logState.id, on = !logState.exact;
    logState = { id, head: undefined, rendered: [], rows: new Map(), group: null, exact: on, follow: true };
    logEl.classList.toggle("exact", on);
    logEl.replaceChildren();
    renderPanel();
  };
  box.replaceChildren(head, stack, table, exact);
}
$(".ctx", panel).onclick = () => { const m = $(".mix", panel); m.hidden = !m.hidden; m.dataset.key = ""; if (!m.hidden && byId[openId]) renderMix(byId[openId]); };

// What Max can do to the task itself, as icons beside the log's blob.
function renderControls(t) {
  const row = $(".pane > .acts", panel);
  const list = actionsOf(t), key = `${t.id}:${actionsKey(list)}`;
  if (row.dataset.key === key) return;
  row.dataset.key = key;
  row.replaceChildren(...list.map((a) => actionButton(a, false, (why) => say(why, true))));
}

// A task Max starts from what he wrote: its mandate his words, what he
// attached delivered with them: a new chat, or a finished chat continued.
// What the record creates is named
// by its time and the fact that creates it; `after` rides along.
export async function start(h, text, files, after = []) {
  const mandate = digest(text), words = files.length ? JSON.stringify(files.map((a) => a.block)) : null;
  let id;
  const why = await act((at) => {
    const out = [], next = () => `${at}.${out.length}`;
    id = next();
    out.push({ Task: [id, { Created: {
      name: h.name, by: null, scope: h.scope, origin: h.origin,
      mode: "UserFacing", mandate: { text: mandate, brief: null, quotes: [] }, tuning: h.tuning || {},
    } }] });
    if (words) out.push({ Delivery: { id: next(), to: id, content: { Words: digest(words) } } });
    return [...out, ...after];
  }, words ? [text, words] : [text]);
  if (!why) { pendingOpen = { id }; stay = true; }
  return why;
}
export const resume = (t, text, files, after) => start({ name: t.name, scope: "Max", origin: { Resume: { from: t.id } } }, text, files, after);

