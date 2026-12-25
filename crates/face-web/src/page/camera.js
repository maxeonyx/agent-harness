import { $, el, fail, lerp, nextFrame, panel, parse, phone, reduced, windowSize } from "./base.js";
import { byId, centre, closePasts, graph, laid, look, positions, shown, trailOf, view } from "./map.js";
import { blobs, chrome, chromeChanged, dot, drawEdges, drawNames, drawNodes, hitAt, openAt, placeMarks, refresh } from "./draw.js";
import { onFrame } from "./blobs.js";
import { hideTip } from "./hover.js";
import { closeNode, go, NEW, openId, saved } from "./card.js";
import { watch } from "./onscreen.js";
import { logPlace } from "./log.js";
import { sheetSeen } from "./sheet.js";

// ─── The camera ────────────────────────────────────────────────────────────
const map = $("#map"), world = $("#world"), under = $("#under"), grid = $("#grid");
export const nodesLayer = $("#nodes"), edgesLayer = $("#edges");
export let cam = { x: 0, y: 0, k: 1 };
export let framed = true;  // follows the map's growth until Max moves it himself
// The map's layers and the open card each keep a picture the browser drew (their 3D
// transform keeps them layers), so a pan only moves them. While the zoom
// changes they hold the hint `will-change: transform` (`#map.zooming`), so
// the browser scales their pictures rather than drawing them again each
// frame: soft while it moves. Zooming in, the browser draws them finer
// itself; once the zoom rests they lose the hint, so the browser draws them
// again at the zoom they show, sharp, and frees the pictures drawn for
// another. Zooming out, they lose it for a frame each time the zoom falls
// to a quarter of the one they were drawn at, since a picture with far more
// detail than it shows fills the memory. The ground's dots are scaled with
// them, and painted again at their spacing at rest and past 2x.
// What of the world is near the view: the view, ROOM px of the screen wider
// each way and ROOM px of the world (a name reaches that far from its node),
// out to whole squares, SQUARE px at its own size and twice that at each
// halving, so it is new only every so many frames of a pan or a zoom. draw.js draws only that much of the lines and names, so wherever
// the camera goes, what it comes to show is drawn before the frame that
// shows it.
const ROOM = 512, SQUARE = 512;
export let near = null;
// What of it is in view, or within EDGE px of the screen of it, as of the
// last frame drawn: enough for what is drawn again each frame.
const EDGE = 128;
export let sight = null;
// `near` for the camera as it is: whether it is new.
function nearNow() {
  const at = (x, y) => [(x - cam.x) / cam.k, (y - cam.y) / cam.k], [x0, y0] = at(-EDGE, -EDGE), [x1, y1] = at(windowSize.w + EDGE, windowSize.h + EDGE);
  sight = { x0, y0, x1, y1 };
  const room = ROOM * Math.max(1, 1 / cam.k), square = SQUARE * 2 ** Math.max(0, Math.ceil(-Math.log2(cam.k)));
  const lo = (at) => Math.floor((-at / cam.k - room) / square) * square, hi = (at, size) => Math.ceil(((size - at) / cam.k + room) / square) * square;
  const n = { x0: lo(cam.x), y0: lo(cam.y), x1: hi(cam.x, windowSize.w), y1: hi(cam.y, windowSize.h) };
  if (near !== null && n.x0 === near.x0 && n.y0 === near.y0 && n.x1 === near.x1 && n.y1 === near.y1) return false;
  near = n;
  return true;
}
// The nodes and lines where they are shown, those in `ids` having moved, and
// whatever the camera has come near.
function drawMoved(ids, going = false) {
  const come = nearNow();
  if (come) drawNames();
  if (ids) drawNodes(ids);
  if (come || ids) drawEdges(ids ?? new Set(), going);
}
let resting = 0, shownK = 1, zooming = false, drawnK = 1, gridAt = 1, camMoves = 0;
function applyCamera(cover = coverCheck) {
  drawMoved(null);
  // Whole pixels, so the open card's text stays sharp.
  const x = Math.round(cam.x), y = Math.round(cam.y);
  world.style.transform = under.style.transform = `translate3d(${x}px, ${y}px, 0) scale(${cam.k})`;
  placeCard();
  camMoves++;
  if (cam.k !== shownK) {
    if (!zooming) { zooming = true; drawnK = shownK; map.classList.add("zooming"); }
    shownK = cam.k;
    clearTimeout(resting); resting = setTimeout(rested, 150);
    if (cam.k < drawnK / 4) {
      drawnK = cam.k;
      map.classList.remove("zooming");
      requestAnimationFrame(() => requestAnimationFrame(() => { if (zooming) map.classList.add("zooming"); }));
    }
  }
  blobs?.camera(x, y, cam.k);
  // The ground is twice the screen (map.css), so it covers it scaled to half.
  if (cam.k / gridAt < .5 || cam.k / gridAt > 2) paintGrid();
  // On whole pixels too, or the browser draws it again for each fraction.
  const s = cam.k / gridAt, g = 24 * cam.k;
  grid.style.transform = `translate3d(${Math.round((x % g + g) % g - g)}px, ${Math.round((y % g + g) % g - g)}px, 0) scale(${s})`;
  placeMarks();
  cover();
  sleepCheck();
  if (!flight) watch();
}
function paintGrid() {
  gridAt = cam.k;
  grid.style.backgroundSize = `${24 * cam.k}px ${24 * cam.k}px`;
}
// Drawing costs frames, so the zoom has rested only with no finger down and
// two frames with no move, since a slow frame can hold back the gesture's
// next events past the timer.
function rested() {
  const seen = camMoves;
  requestAnimationFrame(() => requestAnimationFrame(() => {
    if (camMoves !== seen || pointers.size) { clearTimeout(resting); resting = setTimeout(rested, 150); return; }
    zooming = false;
    map.classList.remove("zooming");
    paintGrid();
    applyCamera();
  }));
}
function bounds(ids) {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const id of ids ?? positions.keys()) {
    const p = positions.get(id);
    if (!p) continue;
    x0 = Math.min(x0, p.x); y0 = Math.min(y0, p.y); x1 = Math.max(x1, p.x + p.w); y1 = Math.max(y1, p.y + p.h);
  }
  return x0 === Infinity ? null : { x0, y0, x1, y1 };
}
// The camera the map opens with: at its own size, the present row a third
// of the way up from the bottom of the screen, and the most recently active
// chat in the middle, or as near it as leaves no side empty while there is
// more on the other. While it follows the map, it keeps to that chat.
const MARGIN = 40;
let focus = null;
export function framing() {
  const big = [...graph.nodes.values()].filter((n) => n.big && positions.has(n.id));
  if (!big.some((n) => n.id === focus)) focus = latest(big);
  const p = focus && positions.get(focus);
  if (p) {
    const x = windowSize.w / 2 - centre(p).x, right = windowSize.w - MARGIN - Math.max(p.x + p.w, ...[...laid.values()].map((l) => l.x1 + l.dx));
    return { k: 1, x: MARGIN > right ? Math.min(MARGIN, Math.max(right, x)) : (MARGIN + right) / 2, y: Math.round(windowSize.h * 2 / 3) };
  }
  const b = bounds(null);
  return b && { k: 1, x: windowSize.w / 2 - (b.x0 + b.x1) / 2, y: windowSize.h / 2 - (b.y0 + b.y1) / 2 };
}
// The big node of the chat that, itself or through the agents under it, did
// something last; an agent's only when no chat is live.
function latest(big) {
  const when = new Map();
  const chat = (t) => { for (let i = 0; t.owner && byId[t.owner] && i < 50; i++) t = byId[t.owner]; return t; };
  for (const t of view.tasks) {
    const at = Math.max(t.waiting?.since || 0, ...trailOf(t.id).legs.map((l) => l.at));
    for (const k of [t.id, chat(t).id]) when.set(k, Math.max(when.get(k) ?? 0, at));
  }
  const chats = big.filter((n) => !n.t.owner);
  let best = null;
  for (const n of chats.length ? chats : big) if (!best || (when.get(n.t.id) ?? 0) > (when.get(best.t.id) ?? 0)) best = n;
  return best?.id ?? null;
}
// Where he was, kept over a reload: the page reloads itself onto each new
// build, and a phone lets go of a page in the background, and neither may
// move him. Of the map, unless it was framed, the node nearest the middle of
// the screen and how far from the middle it was, so a map that grew
// meanwhile still shows him what he was looking at; of the open card,
// where its corner was; of its log, the entry at the top (log.js); and of
// each chat's page, where he left it (sheet.js). Of what is on its way, where
// it is going.
const came = performance.getEntriesByType("navigation")[0];
export const left = came?.type === "navigate" && !document.wasDiscarded ? null : parse(sessionStorage.getItem("place"));
// The version of each chat's page this tab last landed on (sheet.js), how much
// its agent had told him by then, and where he left it: the block at the view's
// top and how far below that top it starts, or neither at its end.
/** @type {Map<string, { page: string, told: number, block?: number, off?: number }>} */
export const landed = new Map(left?.pages);
const keepPlace = () => { sheetSeen(); if (positions.size) sessionStorage.setItem("place", JSON.stringify({ map: mapPlace(), card: cardPlace(), log: logPlace(), pages: [...landed] })); };
addEventListener("pagehide", keepPlace);
document.addEventListener("visibilitychange", () => { if (document.hidden) keepPlace(); });
const fromMiddle = (c, p) => ({ k: c.k, x: c.x + p.x * c.k - windowSize.w / 2, y: c.y + p.y * c.k - windowSize.h / 2 });
const toMiddle = (at, p) => ({ k: at.k, x: windowSize.w / 2 + at.x - p.x * at.k, y: windowSize.h / 2 + at.y - p.y * at.k });
function mapPlace() {
  const c = openId ? saved?.cam : flight?.to ?? cam;
  if (!c || (openId ? saved.framed : framed)) return null;
  let best = null, far = Infinity;
  for (const [id, p] of positions) {
    const at = fromMiddle(c, centre(p)), d = Math.hypot(at.x, at.y);
    if (d < far) { far = d; best = { id, ...at }; }
  }
  return best;
}
const cardPlace = () => openId && cardShown && { id: openId, w: windowSize.w, h: windowSize.h, ...fromMiddle(flight?.to ?? cam, flight ? cardRect(seam) : cardShown) };
// The camera he had the map in; none if it was framed, or its node is gone.
export function mapAsLeft() {
  const at = left?.map, p = at && positions.get(at.id);
  return p ? toMiddle(at, centre(p)) : null;
}
// The camera he had card `id`, at `r`, in; none in a window of another size.
export function cardAsLeft(id, r) {
  const at = left?.card;
  return at?.id === id && at.w === windowSize.w && at.h === windowSize.h ? toMiddle(at, r) : null;
}
// The map from camera `c`, following nothing.
export function lookFrom(c) { framed = false; cam = c; applyCamera(); }
export function fit(fly = true, keep = false) {
  if (!keep) { focus = null; closePasts(); refresh(); }
  if (openId) { if (saved) saved.framed = true; closeNode(); return; }
  const c = framing();
  if (!c) return;
  framed = true;
  if (fly) glide(c, { T: 420 });
  else { cam = c; applyCamera(); }
}

// Dragging the ground, the wheel and a pinch move the map. Over the open
// card, the pointer and the wheel are the card's own: its text selects and
// its log scrolls, while its header drags the map like the ground does.
// A drag let go while moving coasts on, slowing to a stop; a press stops it
// where it is, and is only that, not a click on what it pressed. A drag by
// the card's header moves the card like a window, and stops where let go:
// on a phone the card fills the screen, and a coast would throw it off.
// Each move is added to where the camera is, so what else moves it meanwhile
// (the wheel, the map growing round the open card) adds up with the drag.
const pointers = new Map();
export let drag = null;
let caught = false;  // the press stopped a coast
const cards = (e) => e.target.closest?.("#panel") && !asleep && (!e.target.closest("#panel > .bar") || e.target.closest("button, [contenteditable]"));
map.addEventListener("pointerdown", (e) => {
  if (e.button !== 0 && e.pointerType === "mouse") return;
  caught = stop("coast");
  if (cards(e)) return;
  pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
  drag = { moved: caught, at: { x: e.clientX, y: e.clientY }, pinch: null, trail: [], card: !asleep && !!e.target.closest?.("#panel") };
});
// A touch's click can come after its drag is forgotten.
map.addEventListener("click", (e) => { if (caught) { caught = false; e.stopPropagation(); e.preventDefault(); } }, true);
map.addEventListener("pointermove", (e) => {
  if (!pointers.has(e.pointerId) || !drag) return;
  // Let go where the page could not hear it, outside the window.
  if (e.pointerType === "mouse" && !(e.buttons & 1)) return lift(e);
  const before = pointers.size === 2 && pinchOf();
  pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
  if (before) {
    if (!drag.pinch) { settle(); drag.pinch = true; }
    const p = pinchOf(), k = Math.max(.15, Math.min(3, cam.k * p.d / before.d));
    cam = { k, x: p.x - (before.x - cam.x) / cam.k * k, y: p.y - (before.y - cam.y) / cam.k * k };
    drag.moved = true;
  } else {
    const dx = e.clientX - drag.at.x, dy = e.clientY - drag.at.y;
    // Back to the last sample from 100 ms ago, for the speed it is let go at:
    // every sample the screen took, not only the one a slow frame was given.
    const samples = e.getCoalescedEvents?.() ?? [];
    for (const s of samples.length ? samples : [e]) drag.trail.push({ t: s.timeStamp, x: s.clientX, y: s.clientY });
    while (drag.trail.length > 1 && e.timeStamp - drag.trail[1].t >= 100) drag.trail.shift();
    if (!drag.panning && Math.hypot(dx, dy) < 5) return;
    if (!drag.panning) {
      // Only now is it a drag: a press that does not move stays a click on what it pressed.
      drag.moved = drag.panning = true;
      map.classList.add("grabbing");
      map.setPointerCapture?.(e.pointerId);
      settle();
      getSelection().removeAllRanges();
      hideTip();
    } else cam = { ...cam, x: cam.x + dx, y: cam.y + dy };
    drag.at = { x: e.clientX, y: e.clientY };
  }
  framed = false;
  applyCamera();
});
const lift = (e) => {
  if (!pointers.delete(e.pointerId)) return;
  if (!pointers.size) {
    map.classList.remove("grabbing");
    // A touch that dragged is not a tap, so no click comes to forget it.
    if (drag?.panning) {
      caught = false;
      // Not a drag the card took, nor a touch the browser did.
      if (!drag.card && e.type === "pointerup") coast(drag.trail, e.timeStamp);
    }
    // Once its click is heard, unless the map is grabbed again before that.
    const d = drag;
    setTimeout(() => { if (drag === d) drag = null; });
  }
  else if (drag) { drag.pinch = null; drag.trail = []; drag.at = [...pointers.values()][0]; }
};
addEventListener("pointerup", lift);
addEventListener("pointercancel", lift);
function pinchOf() { const [a, b] = [...pointers.values()]; return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, d: Math.max(10, Math.hypot(a.x - b.x, a.y - b.y)) }; }
map.addEventListener("wheel", (e) => {
  if (e.target.closest("#panel") && !e.ctrlKey && !asleep) return;
  e.preventDefault();
  stop("coast");
  settle();
  hideTip();
  const k = Math.max(.15, Math.min(3, cam.k * Math.exp(-e.deltaY * (e.deltaMode ? .05 : .0015))));
  const wx = (e.clientX - cam.x) / cam.k, wy = (e.clientY - cam.y) / cam.k;
  cam = { k, x: e.clientX - wx * k, y: e.clientY - wy * k };
  framed = false;
  applyCamera();
}, { passive: false });
// On the bare ground, a click closes the open card and a double click opens
// a new chat there. A click waits a moment to know which it is; a double tap
// on a touch screen is a double click.
export let closing = 0;
let tapped = null;
// By the path the event took, not its target: a button its own click redraws
// is no longer in the card when the click reaches the map.
const ground = (e) => !drag?.moved && !e.composedPath().some((n) => n.matches?.(".node, #panel, .offscreen"));
map.addEventListener("click", (e) => {
  if (!ground(e) || e.detail > 1) return;
  const hit = hitAt(e.clientX, e.clientY);
  if (hit) { clearTimeout(closing); openAt(hit); return; }
  if (!openId) return;
  clearTimeout(closing);
  closing = setTimeout(closeNode, 220);
});
map.addEventListener("dblclick", (e) => { if (ground(e) && !hitAt(e.clientX, e.clientY)) newHere(e.clientX, e.clientY); });
map.addEventListener("pointerup", (e) => {
  if (e.pointerType !== "touch" || !ground(e) || hitAt(e.clientX, e.clientY)) return;
  const now = performance.now();
  if (tapped && now - tapped.at < 320 && Math.hypot(e.clientX - tapped.x, e.clientY - tapped.y) < 30) { tapped = null; newHere(e.clientX, e.clientY); }
  else tapped = { at: now, x: e.clientX, y: e.clientY };
});
let lastNew = 0;
function newHere(sx, sy) {
  clearTimeout(closing);
  const now = performance.now();
  if (now - lastNew < 450) return;
  lastNew = now;
  newPoint = { x: (sx - cam.x) / cam.k, y: (sy - cam.y) / cam.k, sx, sy };
  go(NEW);
}

// ─── The open card, in the map ─────────────────────────────────────────────
// An open node is a card in the world, where the node is: its top at the
// node's top, centred on it. The map makes room for it without being laid
// out again. Lines from the node's four corners out to the same corners of
// infinity cut the map into four: what is above stays, what is left moves
// left, what is right moves right, and what is below moves down, each by
// as much as the card needs. The lines bend round every project but the
// one the node is in: another project goes whole, the way most of it lies,
// so it keeps its shape.
const SEAM = 28;
export let seam = null;       // the open card's place: {id, o, W, H, sx, sy}
export let cardShown = null;  // the card's visible rect in the world, now
export let newPoint = null;   // where a new chat's card opens, in the world
// Another area moves the camera's state through these: an import is read-only.
export const setFramed = (f) => { framed = f; }, setSeam = (s) => { seam = s; };
export const setCardShown = (r) => { cardShown = r; }, setNewPoint = (p) => { newPoint = p; };
const centrePoint = () => ({ x: (windowSize.w / 2 - cam.x) / cam.k, y: (windowSize.h * .3 - cam.y) / cam.k, sx: windowSize.w / 2, sy: windowSize.h * .3 });

// Room kept right of the card for the task's controls, which float there
// (on a phone they float inside it).
const controlsRoom = () => phone() ? 0 : 48;
// Between a card and the window's edges.
const margin = () => phone() ? 6 : 16;
// A chat's card is as tall as the window; a new chat's, as what it holds at
// its width, so its fields can wrap and its words grow without spilling.
function cardSize(id) {
  const m = margin();
  const W = Math.min(id === NEW ? 640 : 880, windowSize.w - 2 * m - controlsRoom());
  const H = id === NEW ? contentHeight(W) : windowSize.h - 2 * m;
  return { W, H };
}
function contentHeight(W) {
  panel.style.width = `${W}px`;
  return [...panel.children].reduce((h, c) => h + c.offsetHeight, panel.offsetHeight - panel.clientHeight);
}
// The place of card `id`; null for a node not on the map. With no map yet, a
// place of its own, until the map comes in round it.
export function seamFor(id) {
  let o;
  if (id === NEW) { const p = newPoint || (newPoint = centrePoint()); o = { x: p.x - 1, y: p.y - 14, w: 2, h: 2 }; }
  else { const p = positions.get(id); if (!p && positions.size) return null; o = p ? { x: p.x, y: p.y, w: p.w, h: p.h } : { x: 0, y: 0, w: 2, h: 2 }; }
  const { W, H } = cardSize(id);
  return { id, o, W, H, sx: Math.max(0, (W - o.w) / 2) + SEAM, sy: Math.max(0, H - o.h) + SEAM };
}
// On whole pixels, so its text is sharp where it rests.
export const cardRect = (s) => ({ x: Math.round(s.o.x + s.o.w / 2 - s.W / 2), y: Math.round(s.o.y), w: s.W, h: s.H });
// Where a node goes with the card open.
export function target(id) {
  const p = positions.get(id);
  if (!seam || !p || id === seam.id) return p;
  const d = moves().get(id);
  return d ? { ...p, x: p.x + d.x, y: p.y + d.y } : p;
}
// How far each node moves for the open card: by the quarter its box lies
// in, or its whole project's if the project is clear of the node: the one
// it is farthest into past the node's edges.
let moved = { seam: null, positions: null, by: new Map() };
function moves() {
  if (moved.seam === seam && moved.positions === positions) return moved.by;
  const { o, sx, sy } = seam;
  const away = (b) => {
    const left = o.x - b.x1, right = b.x0 - (o.x + o.w), up = o.y - b.y1, down = b.y0 - (o.y + o.h);
    const most = Math.max(left, right, up, down);
    return most === up ? null : most === down ? { x: 0, y: sy } : { x: most === left ? -sx : sx, y: 0 };
  };
  const by = new Map();
  for (const c of graph.comps) {
    const ids = c.nodes.map((n) => n.id).filter((id) => positions.has(id));
    if (!ids.length) continue;
    const b = bounds(ids);
    const cut = c.nodes.some((n) => n.id === seam.id);
    for (const id of ids) {
      const p = positions.get(id);
      const d = id !== seam.id && away(cut ? { x0: p.x, y0: p.y, x1: p.x + p.w, y1: p.y + p.h } : b);
      if (d) by.set(id, d);
    }
  }
  moved = { seam, positions, by };
  return by;
}
// A node's dot, or a new chat's point: what a card opens from and closes to.
// `p` is where the node is: where it is shown, if not given.
export function dotRect(id, p = shown.get(id) || positions.get(id)) {
  if (id === NEW) { const p = newPoint || centrePoint(); return { x: p.x - 10, y: p.y - 14, w: 20, h: 20 }; }
  if (!p) return null;
  if (p.card) return { x: p.x, y: p.y, w: p.w, h: p.h };
  const c = centre(p);
  return { x: c.x - 10, y: c.y - 10, w: 20, h: 20 };
}
// The camera that shows a card at its own size, moved as little as it takes
// for all of it to show; `at` is a point of the world held where it is on
// screen, so the card opens where Max was looking. Its controls show too.
export function camFor(card, at) {
  const m = margin();
  const p = at || { x: card.x + card.w / 2, y: card.y, sx: windowSize.w / 2, sy: m };
  const c = { k: 1, x: p.sx - p.x, y: p.sy - p.y };
  const r = { ...card, w: card.w + controlsRoom() };
  const left = c.x + r.x, top = c.y + r.y;
  if (r.w > windowSize.w - 2 * m) c.x = (windowSize.w - r.w) / 2 - r.x;
  else if (left < m) c.x += m - left;
  else if (left + r.w > windowSize.w - m) c.x -= left + r.w - (windowSize.w - m);
  if (top < m) c.y += m - top;
  else if (top + r.h > windowSize.h - m) c.y -= top + r.h - (windowSize.h - m);
  return c;
}
// The middle of `r`'s top, held where `was`'s is on screen: `camFor`'s `at`.
export const heldFrom = (r, was) => ({ x: r.x + r.w / 2, y: r.y, sx: cam.x + (was.x + was.w / 2) * cam.k, sy: cam.y + was.y * cam.k });
// A node's place as the card will have it, held where the node is on screen.
export function heldAt(id) {
  const p = positions.get(id);
  return p ? heldFrom(p, shown.get(id) || p) : null;
}
// The card's own size, which only what it holds or the window changes: at
// any other it is scaled, as a picture of itself.
let sized = { W: 0, H: 0 };
function sizeCard({ W, H }) {
  sized = { W, H };
  panel.style.width = `${W}px`; panel.style.height = `${H}px`;
}
// The transform that shows a card `W` wide at `r` on the screen.
const cardAt = (r, W = sized.W) => `translate3d(${r.x}px, ${r.y}px, 0) scale(${r.w / W})`;
const onScreen = (r, c) => ({ x: Math.round(c.x) + r.x * c.k, y: Math.round(c.y) + r.y * c.k, w: r.w * c.k, h: r.h * c.k });
const inWorld = (s, c) => ({ x: (s.x - Math.round(c.x)) / c.k, y: (s.y - Math.round(c.y)) / c.k, w: s.w / c.k, h: s.h / c.k });
// The card where it is, unless the browser is moving it (`carry`).
let carried = null, cardPlaced = "";
function placeCard() {
  if (!cardShown || carried) return;
  const at = cardAt(onScreen(cardShown, cam));
  if (at !== cardPlaced) panel.style.transform = cardPlaced = at;
}
// The card from `s0` to `s1` on the screen, moved by the browser itself
// from a picture of it, so nothing the page is busy with holds it up: it
// grows out of a dot and shrinks into one, faint while it is as small.
// Returns what ends it.
const DOT = 40;  // px
function motion(s0, s1, W = sized.W) {
  const small = (r) => r.w <= DOT;
  /** @type {Keyframe[]} */
  const frames = [{ transform: cardAt(s0, W) }, { transform: cardAt(s1, W) }];
  if (small(s0)) frames.splice(0, 1, { transform: cardAt(s0, W), opacity: 0 }, { opacity: 1, offset: .2 });
  if (small(s1)) frames.splice(-1, 1, { opacity: 1, offset: .8 }, { transform: cardAt(s1, W), opacity: 0 });
  return frames;
}
function carry(s0, s1, T, t0) {
  const a = carried = panel.animate(motion(s0, s1), { duration: T, easing: EASE_OUT, fill: "both" });
  a.startTime = t0;
  return () => { a.cancel(); if (carried === a) carried = null; };
}
// The open card, task `id`'s, lets go as `open` opens the next in its place:
// as that one grows out of its node, this one shrinks into its own, where
// the flight takes it, in the time a close takes. There is one card, so what
// shrinks is a picture of it the browser takes as it leaves (a view
// transition), over everything, that nothing touches; another taken ends
// it. One as good as in its node just goes. A browser that takes no picture,
// whatever its reason (the page hidden, the window resized), or can't in
// LATE, opens the next all the same.
export async function depart(id, open) {
  if (!document.startViewTransition || reduced() || document.hidden) return open();
  const s0 = onScreen(cardShown, cam), { W } = sized;
  if (s0.w <= 2 * DOT) return open();
  panel.style.viewTransitionName = "leaving";
  const taken = document.startViewTransition(() => {
    clearTimeout(late);
    panel.style.viewTransitionName = "";
    open();
  });
  const late = setTimeout(() => taken.skipTransition(), LATE);
  taken.ready.then(() => {
    const p = dotRect(id, target(id)), s1 = p ? onScreen(p, flight?.to ?? cam) : { x: s0.x + s0.w / 2 - 10, y: s0.y, w: 20, h: 20 };
    const a = document.documentElement.animate(motion(s0, atEdge(s1), W), { duration: 200, easing: EASE_OUT, fill: "both", pseudoElement: "::view-transition-group(leaving)" });
    taken.finished.then(() => a.cancel());
  }, () => {}).catch((e) => fail("closing a card as another opens", e));
  await taken.updateCallbackDone;
}
// A dot off the screen, just past its edge the same way: a card comes from
// there and goes there, however far off its node is.
const atEdge = (r) => r.w > DOT ? r : { ...r, x: Math.max(-DOT, Math.min(windowSize.w, r.x)), y: Math.max(-DOT, Math.min(windowSize.h, r.y)) };
const lerpRect = (a, b, e) => ({ x: lerp(a.x, b.x, e), y: lerp(a.y, b.y, e), w: lerp(a.w, b.w, e), h: lerp(a.h, b.h, e) });
// When the card would sit under the floating controls, those at the right
// hide, and the usage and the build at the left join the card's bottom bar.
const bottom = $("#bottom"), corner = $("#corner");
// Where the corner ends in the bottom bar, kept while it is in the card's dock.
let cornerRight = 0;
// The card hides the map's blobs under it, all but its rounded corners.
const CORNER = 18;
export function coverCheck() {
  let covered = false, under = null;
  if (openId && cardShown) {
    if (corner.parentElement === bottom) cornerRight = chrome().find((b) => b.el === corner)?.right ?? 0;
    const l = cam.x + cardShown.x * cam.k, r = l + cardShown.w * cam.k;
    const t = cam.y + cardShown.y * cam.k, b = t + cardShown.h * cam.k;
    covered = b > windowSize.h - 60 && t < windowSize.h && (l < cornerRight + 24 || r > windowSize.w - 120);
    under = { l: l + CORNER, t: t + CORNER, r: r - CORNER, b: b - CORNER };
  }
  blobs?.cover(under);
  // What hides the bottom bar or moves the corner out of it changes what
  // the marks keep clear of (`chrome`).
  if (document.body.classList.contains("covered") !== covered) { document.body.classList.toggle("covered", covered); chromeChanged(); }
  const dock = covered ? $(".compose .dock", panel) : null;
  if (dock && corner.parentElement !== dock) { dock.append(corner); chromeChanged(); }
  if (!dock && corner.parentElement !== bottom) { bottom.prepend(corner); chromeChanged(); }
}

// The card fits the window it is in, a phone's keyboard opening shrinks it,
// and a new chat's card grows and shrinks with what it holds. What it then
// covers follows a frame later: hiding the bottom bar and docking the corner
// change sizes the page observes, the reply box's own among them, and changed
// in the observer they come too late for its frame, which the browser reports
// as an error.
addEventListener("resize", () => { if (framed && !openId && near !== null) fit(false, true); else if (near !== null) applyCamera(); reseat(); refresh(); });
new ResizeObserver(() => reseat(() => requestAnimationFrame(coverCheck))).observe($(".compose", panel));
function reseat(cover = coverCheck) {
  if (flight) { flight.landed.then(() => reseat()); return; }
  const next = openId && seam && seamFor(openId);
  if (!next || (next.W === seam.W && next.H === seam.H)) return;
  const was = cardShown;
  seam = next;
  const r = cardRect(seam);
  sizeCard(seam);
  cardShown = r;
  const at = was && heldFrom(r, was);
  // Asleep, it is the map he is looking at, which stays as it is.
  cam = asleep && at ? { k: cam.k, x: at.sx - at.x * cam.k, y: at.sy - at.y * cam.k } : camFor(r, at);
  applyCamera(cover);
  refresh();
}

// ─── The card asleep ───────────────────────────────────────────────────────
// Zoomed out too far to read, or moved mostly off screen, the open card is
// one button where it is: its name, marked as the open one. A click fits the
// camera to it again; zooming or moving back wakes it on its own.
const wake = el("button", "wake"), wakeLabel = el("span");
wake.type = "button";
wake.title = "Back to it";
wake.append(wakeLabel);
$("#panel").append(wake);
let asleep = false;
wake.addEventListener("click", () => { if (!drag?.moved) refocus(); });
export function refocus() {
  if (!openId || !seam) return;
  framed = false;
  fly(camFor(cardRect(seam)), { T: 320 });
}
function sleepCheck() {
  let sleep = false;
  if (openId && cardShown && !flight) {
    const r = cardShown, k = cam.k;
    const l = cam.x + r.x * k, t = cam.y + r.y * k, w = r.w * k, h = r.h * k;
    const vl = Math.max(0, l), vt = Math.max(0, t), vr = Math.min(windowSize.w, l + w), vb = Math.min(windowSize.h, t + h);
    const seen = Math.max(0, vr - vl) * Math.max(0, vb - vt) / (w * h);
    // A little apart, so it does not flicker at the edge.
    sleep = asleep ? k < .75 || seen < .6 : k < .7 || seen < .5;
    // Its name in the middle of what shows of it, at a size that reads.
    if (sleep && seen > 0) {
      wakeLabel.style.left = `${((vl + vr) / 2 - l) / k}px`;
      wakeLabel.style.top = `${((vt + vb) / 2 - t) / k}px`;
      wakeLabel.style.fontSize = `${16 / k}px`;
    }
  }
  if (sleep) {
    const t = byId[openId], key = t ? `${look(t).cls}\n${t.name}` : "";
    if (wakeLabel.dataset.key !== key) {
      wakeLabel.dataset.key = key;
      wakeLabel.replaceChildren(dot(el("i"), t), t ? t.name : "New chat");
    }
  }
  if (sleep === asleep) return;
  asleep = sleep;
  panel.classList.toggle("asleep", sleep);
}

// ─── Motion ────────────────────────────────────────────────────────────────
// One frame loop moves all that moves: the nodes, the card, the camera; the
// marks at the screen's edges follow each frame, and the nodes a motion
// moves (`ids`) are drawn again where they are, with their projects' lines.
// It runs at the start of the canvas's frame (blobs.js), so the canvas draws
// the camera the layers have. A motion that takes no time, or that no one
// sees, is done at once, in the task that asked for it: the frame after
// it has only its own work. A motion ends at its time even if no frame
// comes: a page the browser stopped drawing can still say it is shown (a
// window hidden where the browser can't tell, a page frozen and resumed),
// and what waits on a motion, a card closing among it, must not wait for
// good. Its timer comes LATE after its end, so a frame ends it first
// whenever frames come.
const anims = new Map();
const LATE = 100;  // ms
// The same curve for the page's own frames and for the browser's.
const easeOut = (u) => 1 - Math.pow(1 - u, 3), EASE_OUT = "cubic-bezier(.3333, 1, .6667, 1)";
// `ended` runs as it ends, however it does, before what waits on it.
function animate(name, T, step, ids = null, ease = easeOut, ended = () => {}) {
  anims.get(name)?.done();
  if (document.hidden || T === 0) { anims.delete(name); step(1); ended(); drawMoved(ids); applyCamera(); return Promise.resolve(); }
  return new Promise((done) => {
    const a = { t0: performance.now(), T, step, ids, ease, done: () => { clearTimeout(late); ended(); done(); } };
    const late = setTimeout(() => {
      if (anims.get(name) !== a) return;
      anims.delete(name);
      a.done();
      a.step(1);
      drawMoved(ids);
      applyCamera();
    }, T + LATE);
    anims.set(name, a);
    onFrame(frame);
  });
}
function frame(now) {
  let ids = null, going = false;
  for (const [name, a] of anims) {
    const u = a.T ? Math.max(0, Math.min(1, (now - a.t0) / a.T)) : 1;
    a.step(a.ease(u));
    if (a.ids) { ids = ids ? new Set([...ids, ...a.ids]) : a.ids; going ||= u < 1; }
    if (u >= 1) { anims.delete(name); a.done(); }
  }
  drawMoved(ids, going);
  applyCamera();
  return anims.size > 0;
}
// Stops a motion where it is; whether it was moving.
function stop(name) {
  const a = anims.get(name);
  if (!a) return false;
  anims.delete(name);
  a.done();
  return true;
}
// A drag let go goes on at the speed it had over its last 100 ms, unless it
// held still for the 80 ms before its lift (the rules Chromium's own fling
// goes by: a touch screen can be that slow to tell of a lift), slowed by
// drag (the speed decays by e every TAU) and by friction (a steady FRICTION
// off it), until it stops. It carries on the drag Max made, as the phone's
// own scrolling does, so it coasts with reduced motion too. Drag
// carries a fast flick far and friction stops a slow one soon, as a phone's
// own scrolling does, going a little less far:
// a flick at 1, 3 and 6 px/ms goes about 170, 1200 and 3600 px, in 0.35,
// 0.9 and 1.4 s, where Chromium on Android goes 190, 1300 and 4400.
const TAU = 1500, FRICTION = .0025;  // ms, px/ms²
function coast(trail, t) {
  const a = trail[0], b = trail.at(-1);
  if (a === undefined || a === b || t - b.t > 80) return;
  const dt = Math.max(16, b.t - a.t), vx = (b.x - a.x) / dt, vy = (b.y - a.y) / dt;
  const v = Math.hypot(vx, vy);
  if (v < .1) return;
  // The speed is (v + f) e^(-t/TAU) - f, with f = FRICTION TAU: none at T.
  const f = FRICTION * TAU, T = TAU * Math.log(1 + v / f);
  const along = (t) => TAU * (v + f) * (1 - Math.exp(-t / TAU)) - f * t;
  const D = along(T), c0 = { ...cam };
  animate("coast", T, (e) => { cam = { ...cam, x: c0.x + vx / v * D * e, y: c0.y + vy / v * D * e }; }, null, (u) => along(u * T) / D);
}
// Everything that is moving, where it is going, now.
document.addEventListener("visibilitychange", () => { if (document.hidden) settle(); });
function settle() {
  if (!anims.size) return;
  for (const a of anims.values()) { a.step(1); a.done(); }
  anims.clear();
  nearNow();
  drawNodes();
  drawEdges();
  applyCamera();
}
// Everything to where it belongs: the nodes to their places around the open
// card's seams, the card from `cardFrom` to `cardTo`, the camera to `to`.
// With no `to` and the card open, the camera keeps the card where it is on
// screen, and the map moves around it: it goes `along` with the card, wherever
// a drag takes both meanwhile.
// A card opening, closing or moving is a flight: what else would move
// waits for it to land rather than cutting it short, but for another card
// opened or this one closed, which ends it where it is, the card where the
// browser had it (`cutFlight`).
// It resolves to whether it landed.
export let flight = null;
export async function fly(to, opts) {
  const f = { cut: false, to };
  flight = f;
  f.landed = glide(to, { ...opts, strong: true });
  await f.landed;
  if (flight === f) { flight = null; nextFrame().then(() => { if (!flight) watch(); }); }
  return !f.cut;
}
export function cutFlight() {
  if (!flight) return;
  flight.cut = true;
  const a = anims.get("glide");
  if (!a) return;
  a.step(a.ease(Math.min(1, (performance.now() - a.t0) / a.T)));
  stop("glide");
  drawMoved(a.ids, true);
  applyCamera();
}
export function glide(to = null, { T = 240, cardFrom, cardTo, strong = false } = {}) {
  if (flight && !strong) return flight.landed.then(() => glide(to, { T, cardFrom, cardTo }));
  if (to) stop("coast");
  const r1 = cardTo !== undefined ? cardTo : seam ? cardRect(seam) : null;
  const r0 = cardFrom !== undefined ? cardFrom : cardShown || r1;
  const from = new Map([...shown].map(([id, p]) => [id, { ...p }]));
  const goal = new Map([...positions.keys()].map((id) => [id, target(id)]));
  const c0 = { ...cam };
  const along = !to && !!seam && !!r0 && !!r1 && (r0.x !== r1.x || r0.y !== r1.y);
  const still = !to && !along && [...goal].every(([id, p]) => { const f = from.get(id); return f && Math.abs(f.x - p.x) < .5 && Math.abs(f.y - p.y) < .5; })
    && (!r0 && !r1 || r0 && r1 && Math.abs(r0.w - r1.w) < .5 && Math.abs(r0.h - r1.h) < .5 && Math.abs(r0.x - r1.x) < .5 && Math.abs(r0.y - r1.y) < .5);
  if (still) return Promise.resolve();
  if (seam) sizeCard(seam);
  // Only the nodes shown anywhere but where they go move, and are drawn.
  const moving = new Map();
  for (const [id, p] of goal) {
    const f = from.get(id);
    if (!f || f.x !== p.x || f.y !== p.y || f.w !== p.w || f.h !== p.h || f.top !== p.top || f.card !== p.card) moving.set(id, [f ?? p, p]);
  }
  const s0 = !along && r0 && r1 && atEdge(onScreen(r0, c0)), s1 = s0 && atEdge(onScreen(r1, to ?? c0)), t0 = performance.now();
  T = reduced() || document.hidden ? 0 : T;
  const land = T && s0 && (Math.abs(s0.x - s1.x) > .5 || Math.abs(s0.y - s1.y) > .5 || Math.abs(s0.w - s1.w) > .5) ? carry(s0, s1, T, t0) : undefined;
  let went = 0;  // how far `along`
  return animate("glide", T, (e) => {
    for (const [id, [f, p]] of moving) shown.set(id, { ...p, x: lerp(f.x, p.x, e), y: lerp(f.y, p.y, e) });
    if (to) cam = { k: lerp(c0.k, to.k, e), x: lerp(c0.x, to.x, e), y: lerp(c0.y, to.y, e) };
    if (s0) cardShown = e === 1 ? r1 : inWorld(lerpRect(s0, s1, e), cam);
    if (along) {
      cam = { ...cam, x: cam.x - (r1.x - r0.x) * cam.k * (e - went), y: cam.y - (r1.y - r0.y) * cam.k * (e - went) };
      cardShown = lerpRect(r0, r1, e);
      went = e;
    }
  }, new Set(moving.keys()), easeOut, land);
}
