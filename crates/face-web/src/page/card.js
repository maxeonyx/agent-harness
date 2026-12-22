import { mount, unmount } from "svelte";
import { $, fail, leafEl, logEl, nextFrame, panel } from "./base.js";
import { act, can, digest, focusMoved } from "./tab.js";
import { byId, parentOf, view } from "./map.js";
import { cam, camFor, cardRect, cardShown, closing, coverCheck, cutFlight, depart, dotRect, fly, framed, framing, heldAt, newPoint, seam, seamFor, setCardShown, setFramed, setSeam } from "./camera.js";
import { nodeEls, render } from "./draw.js";
import { hideTip } from "./hover.js";
import { closeLog, logState, openLog, renderLog } from "./log.js";
import { dressWindow } from "./ground.js";
import { buildCompose, dictation, renderComposeState, say, stopDictation } from "./compose.js";
import { shown } from "./shown.svelte.js";
import Bar from "./Bar.svelte";
import { buildNew } from "./newchat.js";
import { clearSheet } from "./sheet.js";
import { drawing, waker } from "./clock.js";
import { staged } from "./health.js";

// ─── Opening a node ────────────────────────────────────────────────────────
// The URL names the open node, so back closes it and a middle click opens a
// node in a tab of its own. Going from one card to another replaces the
// entry, so back always goes to the map. `#TASK` opens a chat at its end;
// `#TASK@ENTRY` opens it at that entry of its log, and `#TASK@CALL` at the
// entry that made that call (`land`, log.js).
export let openId = null, saved = null, moving = Promise.resolve();
// Whether the next routed takes the open card's place (`goStaying`); where
// the last routed goes, which is the `asked`th; and the card a cut flight
// left half closed.
let stay = false, going = null, asked = 0, halfClosed = null;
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

// A task the tab doesn't hold may be folded away: a brain that folds
// (`can.folds`) sends its rows once the tab's Focus names it.
export function route() {
  const { task: id, at } = hashed();
  const known = id && (byId[id] || (id === NEW && view));
  const folded = id && can.folds === true && TASK.test(id);
  const to = known || folded || (id && !view) ? id : null;
  // Going elsewhere mid-flight turns it round where it is.
  if (to !== going) cutFlight();
  going = to;
  const n = ++asked, keep = stay;
  stay = false;
  // One he has already gone on from is passed over. One that fails is
  // reported, and the next still runs.
  moving = moving.then(() => n === asked && transition(to, at, keep)).catch((e) => fail("opening a card", e));
}
// How a task id is written: core's event id, `{replica}.{n}.{i}`.
const TASK = /^[0-9a-f]{16}\.\d+\.\d+$/;
// The task this tab shows or is waiting to show, which its Focus names.
export const wanted = () => (openId && openId !== NEW ? openId : TASK.test(pendingOpen?.id) ? pendingOpen.id : null);

async function transition(to, entry, stays) {
  // One he turned back to opens again from where it got to.
  if (halfClosed && halfClosed !== to) { shut(); halfClosed = null; }
  if (pendingOpen && pendingOpen.id !== to) { pendingOpen = null; focusMoved(); }
  // Already open: to that entry, or to its end.
  if (to === openId) { if (to && logState) { if (entry) logState.at = entry; else logState.follow = true; renderPanel(); } return; }
  if (to && (!view || (!byId[to] && to !== NEW))) { pendingOpen = { id: to, at: entry, stays }; if (!openId) saved = null; focusMoved(); return; }
  const from = openId;
  hideTip();
  if (!to) {
    leave();
    // Back to the map as it was: framing all of it, or where Max left it.
    const back = saved?.framed ? framing() : saved?.cam;
    setFramed(!!saved?.framed);
    // A node no longer on the map leaves the card to shrink where it is.
    const card = cardShown, dot = dotRect(from) ?? { x: card.x + card.w / 2 - 10, y: card.y, w: 20, h: 20 };
    openId = null; setSeam(null);
    focusMoved();
    const landed = await fly(back || null, { T: 200, cardFrom: card, cardTo: dot });
    nodeEls.get(from)?.classList.remove("selected");
    if (landed) { saved = null; shut(); } else halfClosed = from;
    render();
    return;
  }
  let flown = /** @type {Promise<boolean> | null} */ (null);
  const open = () => { flown = takeOff(to, entry, stays); };
  // Another card closes into its node as this one opens out of its own,
  // unless this one takes its place.
  if (from && cardShown && !stays) await depart(from, open);
  else open();
  if (!flown) return;
  // He went on from here before it left.
  if (going !== to) cutFlight();
  if (to !== NEW) {
    let up = true;
    flown.then((landed) => { up = landed; });
    // A card turned round stops being built.
    for (const step of [() => mountBar(to), () => { buildCompose(to); panel.classList.remove("building"); coverCheck(); }, () => { built = true; renderPanel(); }]) {
      await nextFrame();
      if (!up) return;
      staged("building the card", step);
    }
  }
  if (!await flown) return;
  if (!matchMedia("(pointer: coarse)").matches) $(".compose textarea", panel)?.focus({ preventScroll: true });
}
let pendingOpen = null;
// The open card's flight, for task `to`, begun: from its node, or from where
// the card is, if it `stays` or was turned back to. Null if it has no place.
function takeOff(to, entry, stays) {
  const from = openId;
  if (from) leave();
  if (!saved) saved = { cam: { ...cam }, framed };
  const was = halfClosed === to || stays ? cardShown : null;
  halfClosed = null;
  openId = to;
  focusMoved();
  // The click's own task only starts the flight, with the card's paper: what
  // it holds is built a piece a frame as it flies, and its log drawn once it
  // has landed. A new chat's is built first: it is as tall as what it holds.
  panel.hidden = false;
  clearPanel(to, entry);
  if (to === NEW) fillPanel(to);
  setSeam(seamFor(to));
  if (!seam) { openId = null; focusMoved(); panel.hidden = true; return null; }
  const r = cardRect(seam);
  // Opened from the map, the card holds the node where it was on screen; a
  // task made from the open card (a new chat started, a chat continued, an
  // aside) takes the card's place as it is.
  const at = stays && was ? { x: r.x + r.w / 2, y: r.y, sx: cam.x + (was.x + was.w / 2) * cam.k, sy: cam.y + was.y * cam.k }
    : to === NEW ? { x: newPoint.x, y: newPoint.y - 14, sx: newPoint.sx, sy: newPoint.sy - 14 } : heldAt(to);
  setFramed(false);
  $("#empty").hidden = true;
  if (from) nodeEls.get(from)?.classList.remove("selected");
  nodeEls.get(to)?.classList.add("selected");
  const flown = fly(camFor(r, at), { T: 260, cardFrom: was ?? dotRect(to), cardTo: r });
  const log = logState;
  log.landing = flown.then(nextFrame).then(() => { log.landing = null; });
  return flown;
}
// Open the node a route asked for before the view knew it, once it does.
export function openPending() {
  if (!pendingOpen || !byId[pendingOpen.id]) return false;
  const { id, at, stays } = pendingOpen;
  pendingOpen = null;
  stay = !!stays;
  show(id, at);
  return true;
}
// Go to a task made from the open card, the card keeping its place.
export function goStaying(id) { stay = true; go(id); }
// The card hidden, and what it still shows gone, once it is back in its node.
function shut() {
  panel.hidden = true;
  setCardShown(null);
  coverCheck();
  logEl.replaceChildren();
  clearSheet();
  const v = $(".viewer", panel);
  v.hidden = true;
  v.replaceChildren();
  if (bar) { unmount(bar); bar = null; }
  shown.open = shown.openParent = null;
}
// What an open card holds that closing it lets go.
function leave() {
  closeLog();
  if (dictation) stopDictation();
}

// ─── The card: who, how full, what it says, what Max writes ───────────────
// Its head (`Bar.svelte`), mounted for each card it opens.
let bar = null;
// Whether the open card holds its own bar and reply box yet.
let built = false;
// Closes the open card's mix; false if it was not open.
export const closeMix = () => !!bar?.closeMix();
function clearPanel(id, at) {
  built = false;
  openLog(id, at);
  leafEl.hidden = true;
  $(".viewer", panel).hidden = true;
  panel.classList.toggle("fresh", id === NEW);
  shown.open = byId[id] ?? null;
  shown.openParent = byId[parentOf(byId[id] || {})] ?? null;
  if (bar) { unmount(bar); bar = null; }
  panel.classList.add("building");
}
function mountBar(id) {
  bar = mount(Bar, { target: panel, anchor: $(".body", panel), props: { id, onExact: (on) => { openLog(id, null, on); renderPanel(); } } });
}
function fillPanel(id) {
  mountBar(id);
  buildCompose(id);
  panel.classList.remove("building");
  coverCheck();
  buildNew();
  built = true;
}
// Renames task `t`; `undo` puts its name back if the brain refuses.
export async function rename(t, name, undo) {
  const why = await act({ Task: [t.id, { Renamed: name }] });
  if (why) { undo(); say(`Not renamed: ${why}`, true); }
}

// Drawn again as what it shows changes, and as the time it says moves on.
const panelAgain = waker(renderPanel);
export function renderPanel() { staged("drawing the card", () => drawing(panelAgain, drawPanel)); }
function drawPanel() {
  const t = byId[openId];
  if (!t || !built) return;
  shown.open = t;
  shown.openParent = byId[parentOf(t)] ?? null;
  dressWindow(t);
  renderLog(t);
  renderComposeState(t);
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
  if (!why) pendingOpen = { id, stays: true };
  return why;
}
export const resume = (t, text, files, after) => start({ name: t.name, scope: "Max", origin: { Resume: { from: t.id } } }, text, files, after);

