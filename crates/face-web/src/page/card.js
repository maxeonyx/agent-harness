import { mount, unmount } from "svelte";
import { $, el, fail, leafEl, logEl, nextFrame, panel, touch } from "./base.js";
import { act, can, digest, focusMoved, tab } from "./tab.js";
import { byId, parentOf, positions, view } from "./map.js";
import { cam, camFor, cardAsLeft, cardRect, cardShown, closing, coverCheck, cutFlight, depart, dotRect, fly, framed, framing, heldAt, heldFrom, newPoint, seam, seamFor, setCardShown, setFramed, setSeam } from "./camera.js";
import { nodeEls, render } from "./draw.js";
import { hideTip } from "./hover.js";
import { closeLog, logState, openLog, renderLog } from "./log.js";
import { dressWindow } from "./ground.js";
import { buildCompose, closeMenu, dictation, inform, put, renderComposeState, say, stopDictation } from "./compose.js";
import { shown } from "./shown.svelte.js";
import Bar from "./Bar.svelte";
import { buildNew } from "./newchat.js";
import { clearSheet } from "./sheet.js";
import { closeCloseup, shutCloseup, stepped } from "./closeup.js";
import { drawing, waker } from "./clock.js";
import { staged } from "./health.js";

// ─── Opening a node ────────────────────────────────────────────────────────
// The URL names the open node, so back closes it and a middle click opens a
// node in a tab of its own. Going from one card to another replaces the
// entry, so back always goes to the map. `#TASK` opens a chat at its end;
// `#TASK@ENTRY` opens it at that entry of its log, and `#TASK@CALL` at the
// entry that made that call (`land`, log.js).
export let openId = null, saved = null, moving = Promise.resolve();
// The card on screen, none while the panel is hidden: whose it is; what of it
// is still to build (`todo`), what lets its log be drawn (`release`), and the
// camera it opens to (`to`); and whether it is `there`, whole and in its
// place; and whether it opens `atOnce`. It is open while `openId` names it, and else closing. A flight that
// is cut leaves it part-way, and whatever was asked for instead moves it on
// or lets it finish (`finish`): so what shows ends as one whole card, or none.
/** @typedef {[string, () => void, (() => void)?]} Piece What it is, what draws it, and what does if that throws. */
/** @type {{ id: string, todo: Piece[], release: () => void, to: any, there: boolean, atOnce: boolean } | null} */
let card = null;
// Whether the next routed takes the open card's place (`goStaying`); where
// the last routed that could be shown goes; and how many were routed.
let stay = false, going = null, asked = 0;
// The card's id for a chat not started yet.
export const NEW = "new";

// Each entry this document pushes is marked as its own: back from it stays
// in this page. Back from one it did not push (the page reloaded on a card)
// would leave it, so closing that card replaces the entry instead.
export const DOC = Math.random().toString(36).slice(2);
function show(id, at) {
  closeCloseup();
  if (backing) { afterBack = [id, at]; return; }
  const hash = at ? `#${id}@${at}` : `#${id}`;
  if (location.hash === hash) return route();
  // Whoever put the card's hash there: a link followed in it leaves no state.
  if (location.hash) history.replaceState({ node: id, doc: history.state?.doc }, "", hash);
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
// The browser goes back in its own time: a chat asked for before it has is
// shown after, or going back would close it.
let backing = false, afterBack = null;
// The page's own entry before this one, whatever a page he had open in a frame
// added since.
export function goBack() {
  backing = true;
  if (!window.navigation) return history.back();
  // Cut short by another move, it has nothing more to do.
  Promise.allSettled(Object.values(navigation.back()));
}
export function closeNode() {
  if (backing) { afterBack = null; return; }
  if (!openId) return;
  if (history.state?.node && history.state.doc === DOC) goBack();
  else { history.replaceState(null, "", location.pathname); route(); }
}
// A new hash fires popstate, then hashchange: routing on both opened it twice.
addEventListener("popstate", () => {
  const next = afterBack;
  backing = false; afterBack = null;
  if (next) show(...next); else if (!stepped()) route();
});

// A task the tab doesn't hold may be folded away: a brain that folds
// (`can.folds`) sends its rows once the tab's Focus names it.
export function route() {
  const { task: id, at } = hashed();
  const known = id && (byId[id] || (id === NEW && view));
  const folded = id && can.folds === true && TASK.test(id);
  const to = known || folded || (id && !tab?.answered) ? id : null;
  if (id && !to) missing();
  // Going elsewhere mid-flight turns the card round where it is; one that
  // can't be shown yet moves nothing.
  if (!to || showable(to)) { if (to !== going) cutFlight(); going = to; }
  const n = ++asked, keep = stay;
  stay = false;
  early = ""; coming = !!to;
  // One he has already gone on from is passed over. One that fails is
  // reported, a card it left part-way goes, and the next still runs.
  moving = moving.then(() => n === asked && transition(to, at, keep)).catch((e) => { fail("opening a card", e); if (card && !card.there) drop(); })
    .finally(() => { if (n === asked) coming = false; });
}
// Whether a card has somewhere to open: its task is known, and on the map if
// there is one yet.
export const showable = (id) => !!view && (id === NEW || !!byId[id] && (positions.has(id) || !positions.size));
// How a task id is written: core's event id, `{replica}.{n}.{i}`.
const TASK = /^[0-9a-f]{16}\.\d+\.\d+$/;
// The task this tab waits to show or shows, which its Focus names: a folded
// one's rows come only once it is named.
export const wanted = () => (TASK.test(pendingOpen?.id) ? pendingOpen.id : openId && openId !== NEW ? openId : null);

async function transition(to, entry, stays) {
  if (pendingOpen && pendingOpen.id !== to) { pendingOpen = null; focusMoved(); }
  if (to && !showable(to)) { expect(to, entry, stays); return finish(); }
  // Already open: to that entry, or to its end.
  if (to === openId) {
    if (to && logState) { if (entry) logState.at = entry; else logState.follow = true; renderPanel(); }
    return finish();
  }
  hideTip();
  if (!to) return shrink();
  let flown = /** @type {Promise<boolean> | null} */ (null);
  const open = () => { flown = takeOff(to, entry, stays); };
  // Another card closes into its node as this one opens out of its own,
  // unless this one takes its place.
  if (card && card.id !== to && !stays) await depart(card.id, open);
  else open();
  if (!flown) return finish();
  // He went on from here before it left.
  if (going !== to) cutFlight();
  await arrive(flown);
}
// The card on its way to open: a piece of it built in each frame, then its
// log drawn, while the browser moves it; all of it at once in one that takes
// no time. Cut, it stops where it is.
async function arrive(flown) {
  const c = card;
  let up = true;
  flown.then((landed) => { up = landed; });
  while (c.todo.length) {
    if (!c.atOnce) await nextFrame();
    if (!up) return;
    build(c);
  }
  c.release();
  if (!await flown) return;
  c.there = true;
  takeKeys();
}
// The keys to the reply box, unless he types somewhere else by now: as soon
// as there is one, with what he typed on his way to it (`early`).
function takeKeys() {
  if (touch() || document.activeElement?.matches("input, textarea, [contenteditable]")) return;
  $(".compose textarea", panel)?.focus({ preventScroll: true });
  if (early && $(".compose textarea", panel)) put(early);
  early = "";
}
let early = "", coming = false; // whether the card asked for last is on its way
addEventListener("keydown", (e) => {
  if (!coming || (openId === going && !panel.classList.contains("building"))) return;
  if (e.key.length !== 1 || e.ctrlKey || e.metaKey || e.altKey || e.target.closest?.("input, textarea, [contenteditable]")) return;
  early += e.key;
  e.preventDefault(); e.stopPropagation();
}, true);
// The next piece of card `c`. One that throws costs only itself.
function build(c) {
  const [what, draw, failed] = c.todo.shift();
  try { staged("building the card", draw); } catch (e) { fail(`building a card's ${what}`, e); failed?.(); }
}
// The card, if a cut flight left it part-way, on to where it was going.
async function finish() {
  if (!card || card.there) return;
  if (openId) await arrive(fly(card.to, { T: OPENS, cardFrom: cardShown, cardTo: cardRect(seam) }));
  else await shrink();
}
// The card into its node, and the map back as it was: framing all of it, or
// where Max left it.
async function shrink() {
  if (!card) return;
  const { id } = card, at = cardShown;
  if (openId) { leave(); openId = null; card.there = false; setSeam(null); focusMoved(); }
  const back = saved?.framed ? framing() : saved?.cam;
  setFramed(!!saved?.framed);
  // A node no longer on the map leaves the card to shrink where it is.
  const dot = dotRect(id) ?? { x: at.x + at.w / 2 - 10, y: at.y, w: 20, h: 20 };
  const landed = await fly(back || null, { T: 200, cardFrom: at, cardTo: dot });
  nodeEls.get(id)?.classList.remove("selected");
  if (landed) { saved = null; shut(); }
  render();
}
const OPENS = 260;  // ms
// The URL names a chat the brain does not have: said, and the URL put back
// to what is open.
function missing() {
  history.replaceState(history.state, "", openId ? `#${openId}` : location.pathname);
  inform("There is no chat at that link");
}
// A chat asked for before there is anything to show of it: given up if it
// doesn't come within 5 s of the brain's answer.
let pendingOpen = null;
function expect(id, at, stays) {
  const p = pendingOpen = { id, at, stays };
  focusMoved();
  let answered = 0;
  const giveUp = () => {
    if (pendingOpen !== p) return;
    answered = tab?.answered ? answered + 1 : 0;
    if (answered < 5) { setTimeout(giveUp, 1000); return; }
    pendingOpen = null;
    focusMoved();
    missing();
  };
  setTimeout(giveUp, 1000);
}
// The open card's flight, for task `to`, begun: from its node, or from where
// the card is, if it `stays` or was turned back to. Null if it has no place.
function takeOff(to, entry, stays) {
  if (!showable(to)) { expect(to, entry, stays); return null; }
  const from = card?.id, was = from === to || stays ? cardShown : null;
  if (openId) leave();
  if (!saved) saved = { cam: { ...cam }, framed };
  openId = to;
  focusMoved();
  // The click's own task only starts the flight, with the card's paper, and
  // asks for its log: what it holds is built a piece a frame as it flies. A
  // new chat's is built first: it is as tall as what it holds.
  panel.hidden = false;
  const todo = clearPanel(to, entry, from === to && to !== NEW);
  // A page opened on a chat's link shows it at once: there is no map yet for
  // it to grow out of.
  const atOnce = !positions.size;
  card = { id: to, todo, release: () => {}, to: null, there: false, atOnce };
  if (to === NEW) while (todo.length) build(card);
  setSeam(seamFor(to));
  const r = cardRect(seam);
  // Opened from the map, the card holds the node where it was on screen; a
  // task made from the open card (a new chat started, a chat continued, an
  // aside) takes the card's place as it is.
  const at = stays && was ? heldFrom(r, was)
    : to === NEW ? { x: newPoint.x, y: newPoint.y - 14, sx: newPoint.sx, sy: newPoint.sy - 14 } : heldAt(to);
  setFramed(false);
  $("#empty").hidden = true;
  nodeEls.get(from)?.classList.remove("selected");
  nodeEls.get(to)?.classList.add("selected");
  const log = logState;
  log.held = new Promise((r) => { card.release = () => { log.held = null; r(); }; });
  if (byId[to]) renderLog(byId[to]);
  card.to = (atOnce && cardAsLeft(to, r)) || camFor(r, at);
  return fly(card.to, { T: atOnce ? 0 : OPENS, cardFrom: was ?? dotRect(to) ?? r, cardTo: r });
}
// Closing the open card goes back to the map in camera `cam`.
export function goesBackTo(cam) { saved = { cam, framed: false }; }
// Open the node a route asked for before the view knew it, once it does.
export function openPending() {
  if (!pendingOpen || !showable(pendingOpen.id)) return false;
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
  card = null;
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
// A card that can't be finished, gone at once.
function drop() {
  if (openId) { leave(); openId = null; setSeam(null); focusMoved(); }
  shut();
}
// What an open card holds that closing it lets go. A name he was giving it is
// kept, as when he clicks elsewhere (`Bar.svelte`).
function leave() {
  $(".title[contenteditable]", panel)?.blur();
  closeMenu?.();
  shutCloseup();
  closeLog();
  if (dictation) stopDictation();
}

// ─── The card: who, how full, what it says, what Max writes ───────────────
// Its head (`Bar.svelte`), mounted for each card it opens.
let bar = null;
// Closes the open card's mix; false if it was not open.
export const closeMix = () => !!bar?.closeMix();
// The open chat's find box, opened; false with no chat open. And closed;
// false if it was not open.
export const findHere = () => !!bar && !!openId && openId !== NEW && (bar.find(), true);
export const closeFind = () => !!bar?.closeFind();
// The panel emptied for task `id`'s card, opened at entry `at`: what is left
// to build of it. One turned back to (`again`) keeps what it had.
/** @returns {Piece[]} */
function clearPanel(id, at, again) {
  const todo = again ? card.todo : null;
  openLog(id, at);
  leafEl.hidden = true;
  $(".viewer", panel).hidden = true;
  panel.classList.toggle("fresh", id === NEW);
  shown.open = byId[id] ?? null;
  shown.openParent = byId[parentOf(byId[id] || {})] ?? null;
  dressWindow(byId[id] ?? { id, look: null });
  if (todo) return todo.length ? todo : [["log", renderPanel]];
  if (bar) { unmount(bar); bar = null; }
  // The last card's reply box is not this one's.
  panel.classList.add("building");
  return [
    ["head", () => { bar = mount(Bar, { target: panel, anchor: $(".body", panel), props: { id, onExact: (on) => { openLog(id, null, on); renderPanel(); } } }); }],
    ["reply box", () => { buildCompose(id); placeCompose(); takeKeys(); }, () => { $(".compose", panel).replaceChildren(el("div", "finished", "The reply box could not be drawn; the page reported it to the brain's log.")); placeCompose(); }],
    id === NEW ? ["fields", buildNew] : ["log", renderPanel],
  ];
}
function placeCompose() { panel.classList.remove("building"); coverCheck(); }
// Renames task `t`, once the brain has taken it.
export async function rename(t, name) {
  const why = await act({ Task: [t.id, { Renamed: name }] });
  if (why) say(`Not renamed: ${why}`, true);
}

// Drawn again as what it shows changes, and as the time it says moves on.
const panelAgain = waker(renderPanel);
export function renderPanel() { staged("drawing the card", () => drawing(panelAgain, drawPanel)); }
function drawPanel() {
  const t = byId[openId];
  if (!t || card?.todo.length) return;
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
  const from = asked, whence = (h.origin.Fork ?? h.origin.Resume)?.from ?? NEW, mandate = digest(text), words = files.length ? JSON.stringify(files.map((a) => a.block)) : null;
  let id;
  // His words have left the box, and no chat shows them until the brain has
  // them: with no connection, say they are kept.
  const late = setTimeout(() => say(`“${h.name}” is kept, and starts once the harness is reached again`, true, true), 2000);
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
  clearTimeout(late);
  if (!why) say("");
  // Shown where he sent it from, unless he has gone on from there meanwhile.
  if (!why && openId === whence && asked === from && !backing) pendingOpen = { id, stays: true };
  return why;
}
export const resume = (t, text, files, after) => start({ name: t.name, scope: "Max", origin: { Resume: { from: t.id } } }, text, files, after);

