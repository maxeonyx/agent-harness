import { $, el, set, svgEl, when, windowSize } from "./base.js";
import { BIG, byId, centre, foldsAt, glyph, graph, isDone, label, laid, layout, look, positions, radius, remeasure, routes, shortName, shown, stateOf, successor, unfolded, view, waitingOn } from "./map.js";
import { cam, cardShown, drag, edgesLayer, fit, framed, glide, nodesLayer, seam, seamFor, setFramed, setSeam } from "./camera.js";
import { ICON, layer, MARK, ROLE, session, STATES } from "./blobs.js";
import { GAP, LIFE, LINE, paths } from "./layout.js";
import { fillTip, hoverable, tipFor } from "./hover.js";
import { notify, renderCorner } from "./chrome.js";
import { go, goStaying, moving, NEW, openId, renderPanel } from "./card.js";
import { renderOthers, syncCompose } from "./compose.js";
import { drawing, now, past, waker } from "./clock.js";
import { staged } from "./health.js";
import { focusMoved } from "./tab.js";
import { finding, found } from "./newchat.js";

// ─── Drawing the map ───────────────────────────────────────────────────────
// Three layers, moved by the camera together: the lines, in one SVG under
// everything (#under); the nodes, on one canvas (blobs.js: a blob for each
// big node, a mark for every other); and, over them in the world, each big
// node's and running chip's name and the place it is pressed, and the open
// card. A small dot has no element: a press on the ground finds it (`hitAt`).
export const nodeEls = new Map();
export const blobs = layer($("#map"));
// `sessions` and `handles` are exported for demos/app-perf/deltas.mjs to read.
export const sessions = new Map(), handles = new Map();
// A node's blob session: one per task, kept while it shows.
function sessionOf(n) {
  let s = sessions.get(n.t.id);
  if (!s) sessions.set(n.t.id, s = session(stateFor(n.t)));
  return dress(s, n.t);
}
// What task t's blob shows, on its map node and in its chat's dock alike:
// its state; its role's icon, or its letter for a role with none, or,
// hollow, how many it waits on while its own node is a planned join
// waiting on its work; and its compactions; or `state` in place of its own.
export function dress(s, t, jump = false, state = stateFor(t)) {
  const n = graph.nodes.get(t.id);
  s.set(state, jump);
  const hollow = n?.kind === "planned" && !n.solid;
  s.dress(hollow ? String(waitingOn(t).n) : Object.hasOwn(ROLE, t.role) ? t.role : glyph(t), hollow, n?.pips ?? 0);
  return s;
}
function stateFor(t) { return trouble(t) ? "held" : stateOf(t); }
// The colours of task t's blob, for what shows its state as a dot: its fill,
// its edge and its mark.
function colours(t) {
  const [fill, edge, ink] = STATES[stateFor(t)].col;
  return { fill: `rgb(${fill})`, edge: `rgb(${edge})`, ink: `rgb(${ink})` };
}
// An element painted in task t's blob's colours, or cleared for none.
export function paint(d, t) {
  const c = t && colours(t);
  d.style.background = c?.fill || "";
  d.style.borderColor = c?.edge || "";
  d.style.color = c?.ink || "";
  return d;
}
// A task's state as a small dot (the card's header, the card asleep): its
// blob's colours, in a shape `look`'s classes give; a chat not started yet
// is a dashed ring.
export function dot(d, t) {
  d.className = `mini ${t ? look(t).cls : "starting"}`;
  return paint(d, t);
}

// The map drawn: its elements and blobs made again where the layout moved,
// what each shows, and every node placed.
export function drawMap() {
  if (built !== positions) { build(); built = positions; }
  drawNodes();
  dressNodes();
}
// The elements and blobs for the nodes laid out, made and removed, and each
// new node shown where it grows from: a function of the layout, which holds
// every input of `elOf`, so it runs only when the layout changed.
let built = null;
const bigs = new Set();
function build() {
  for (const [id, a] of nodeEls) if (!positions.has(id) || !elOf(id)) { a.remove(); nodeEls.delete(id); }
  for (const [id, h] of handles) if (!positions.has(id) || !graph.nodes.get(id)?.big || positions.get(id).card) { h.remove(); handles.delete(id); }
  for (const id of shown.keys()) if (!positions.has(id)) shown.delete(id);
  bigs.clear();
  for (const [id, p] of positions) {
    const n = graph.nodes.get(id);
    // A new node grows out of what it hangs from.
    if (!shown.has(id)) {
      const from = n?.deps.map((d) => shown.get(d)).find(Boolean);
      shown.set(id, from && !p.card ? { ...p, x: from.x + from.w / 2 - p.w / 2, y: from.y + from.top - p.top } : { ...p });
    }
    if (n?.big && !p.card) {
      bigs.add(id);
      if (!handles.has(id) && blobs) handles.set(id, blobs.put(BIG, sessionOf(n)));
    }
    const kind = elOf(id);
    if (!kind || nodeEls.has(id)) continue;
    const a = el(kind === "work" ? "div" : "a", "node");
    if (kind === "card") a.append(el("span", "name"));
    else a.append(el("span", "hit"), el("span", "name"));
    if (kind === "work") {
      const g = el("span", "g");
      g.innerHTML = `<svg viewBox="0 0 24 24"><path d="${ICON.tools.path}"/></svg>`;
      a.append(g);
      a.addEventListener("click", () => { if (!drag?.moved) openAt(graph.nodes.get(id)); });
    } else {
      a.href = `#${id}`;
      a.addEventListener("click", (e) => { if (e.button || e.ctrlKey || e.metaKey || e.shiftKey) return; e.preventDefault(); if (!drag?.moved) go(id); });
    }
    hoverable(a, id);
    nodesLayer.append(a);
    nodeEls.set(id, a);
  }
  const showing = new Set([...bigs].map((id) => graph.nodes.get(id).t.id));
  for (const t of sessions.keys()) if (!showing.has(t)) sessions.delete(t);
}
// What each element and blob shows, read from the rows as they are now: a
// task's state, and what one task's row shows on another's node (a
// parent's count of what it waits on, a pause from above, the queue's
// numbers). Over only the nodes that have an element or a blob, so every
// pass, whatever changed.
function dressNodes() {
  // The graph is ahead of the layout while a card flies (`refresh`): a
  // node gone from it keeps its element until then, as it was.
  for (const id of bigs) { const n = graph.nodes.get(id); if (n) sessionOf(n); }
  const folded = new Map(graph.comps.filter((c) => c.folded).map((c) => [c.root.id, c]));
  for (const [id, a] of nodeEls) {
    const n = graph.nodes.get(id), kind = elOf(id);
    if (!kind) continue;
    const faded = finding && !found.has(n?.t.id ?? id) ? " unmatched" : "";
    if (kind === "card") {
      const fc = folded.get(id), t = byId[id];
      if (!fc || !t) continue;
      set(a, "className", `node archived${faded}`);
      if (a.style.getPropertyValue("--st") !== colours(t).fill) a.style.setProperty("--st", colours(t).fill);
      set(a.style, "width", `${positions.get(id).w}px`);
      set($(".name", a), "textContent", shortName(t));
      let more = $(".more", a);
      if (fc.tasks.length > 1) {
        if (!more) { a.append(more = el("button", "more", "⌄")); more.title = "Unfold the project"; more.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); unfolded.add(id); focusMoved(); refresh(); }); }
      } else more?.remove();
    } else {
      set(a, "className", `node ${kind}${n.yours ? " yours" : ""}${id === openId ? " selected" : ""}${faded}`);
      set($(".name", a), "textContent", label(n));
    }
  }
  if (dressMarks()) blobs?.marks(marks, nmarks);
  if (tipFor) fillTip();
}
// Which element a node has: a card, a big node's, a running chip's (`work`:
// card.css styles `.chip`), or none.
function elOf(id) {
  const p = positions.get(id), n = graph.nodes.get(id);
  return p?.card ? "card" : n?.big ? "big" : n?.kind === "chip" && n.running ? "work" : null;
}

// Every node where it is shown now, or only those in `ids`, which moved: the
// elements moved, the blobs placed, and the marks written for the canvas.
// Which nodes have a mark is decided in a pass over every node, which keeps
// where each node's mark is (`slots`), so a pass over the moved nodes writes
// only where theirs are, and `dressMarks` only what theirs show. The open
// node's blob hides.
let marks = new Float32Array(0), nmarks = 0, hidden = null;
const look1 = new Float32Array(MARK);
const slots = new Map();
const rgb = (r, g, b) => [r / 255, g / 255, b / 255];
const INK = rgb(20, 20, 19), PAPER = rgb(250, 249, 245), STRETCH = rgb(131, 129, 123), OLD = rgb(196, 194, 186), RUNNING = rgb(58, 109, 176);
// A ring is in the colour of the life it is on, one step darker.
const RING = { ink: rgb(143, 141, 134), tool: rgb(111, 138, 161), max: rgb(201, 124, 66) };
function place(id, s) {
  const c = centre(s), a = nodeEls.get(id);
  if (a) a.style.transform = s.card ? `translate(${s.x}px, ${s.y}px)` : `translate(${c.x}px, ${c.y}px)`;
  handles.get(id)?.at(c.x, c.y);
  return c;
}
// A node shown as `s` with a mark: a finished call is a gear (drawEdges),
// and Max's running one a card.
const marked = (n, s) => n && !n.big && !s.card && !(n.kind === "chip" && (!n.running || n.yours));
export function drawNodes(ids) {
  if (ids) {
    for (const id of ids) {
      const s = shown.get(id), m = slots.get(id);
      if (!s) continue;
      // A node turning into a card, or back, takes or gives up its mark.
      if (!marked(graph.nodes.get(id), s) !== (m === undefined)) return drawNodes();
      const c = place(id, s);
      if (m !== undefined) { marks[m] = c.x; marks[m + 1] = c.y; }
    }
    if (hidden !== openId) { handles.get(hidden)?.hide(false); handles.get(openId)?.hide(true); hidden = openId; }
    blobs?.marks(marks, nmarks);
    return;
  }
  if (marks.length < MARK * shown.size) marks = new Float32Array(MARK * shown.size * 2);
  let k = 0;
  slots.clear();
  for (const [id, s] of shown) {
    const n = graph.nodes.get(id), c = place(id, s);
    handles.get(id)?.hide(id === openId);
    if (!marked(n, s)) continue;
    const m = k++ * MARK;
    slots.set(id, m);
    marks[m] = c.x; marks[m + 1] = c.y;
  }
  hidden = openId;
  nmarks = k;
  dressMarks();
  blobs?.marks(marks, k);
}
// What each mark shows, read from the rows as they are now, written only
// where it changed: whether any did.
function dressMarks() {
  let changed = false;
  for (const [id, m] of slots) {
    const n = graph.nodes.get(id);
    if (!n) continue;
    look1.fill(0);
    const dim = finding && !found.has(n.t.id) ? .12 : 1;
    look1[2] = radius(n);
    if (n.kind === "leg") {
      // A finished task's own node in its blob's colour, as its chat's dock
      // shows it; an old version's pale; any other the stretch's grey.
      const st = id === n.t.id && isDone(n.t) ? STATES[stateFor(n.t)].col[0] : null;
      look1.set(st ? rgb(...st) : n.old ? OLD : STRETCH, 4); look1[7] = dim;
    } else if (n.kind === "planned") {
      // A planned join: paper, with a dotted ring.
      look1[3] = 1.3;
      look1.set(PAPER, 4); look1[7] = dim;
      look1.set(INK, 8); look1[11] = .5 * dim;
      look1[12] = Math.round((2 * Math.PI * radius(n)) / 3.2);
    } else {
      // Where work was passed on: a ring in its life's colour. Running work:
      // paper, ringed blue, under its gear.
      look1[3] = 1.4;
      look1.set(PAPER, 4); look1[7] = dim;
      look1.set(n.kind === "ring" ? RING[n.line] : RUNNING, 8); look1[11] = dim;
    }
    for (let i = 2; i < MARK; i++) {
      if (marks[m + i] === look1[i]) continue;
      marks.set(look1.subarray(2), m + 2);
      changed = true;
      break;
    }
  }
  return changed;
}

// The small node at a point on the screen, if any: within 12 px of it.
export function hitAt(sx, sy) {
  const x = (sx - cam.x) / cam.k, y = (sy - cam.y) / cam.k, r = 12 / cam.k;
  let best = null, bd = r;
  for (const [id, s] of shown) {
    const n = graph.nodes.get(id);
    if (!n || n.big || s.card || nodeEls.has(id)) continue;
    const c = centre(s), d = Math.hypot(c.x - x, c.y - y);
    if (d < bd) { bd = d; best = n; }
  }
  return best;
}
// A node opens its task's chat: its own node at the end, any other where
// its stretch begins: a leg at its first entry, a chip at the call that
// started its work, an ask's chip on the page at its question.
export function openAt(n) {
  if (!n) return;
  go(n.t.id, n.id === n.t.id ? null : n.open || null);
}

// The lines: an edge's line as laid out, bent to follow its two ends
// wherever they are shown, each point moving as the end nearer it does.
// Lines of one colour and kind are one path: the tapers filled (each wound
// the same way, so where they overlap they fill as one), the lines of one
// width stroked, and the dashed ones each under one mask of dashes. The
// lines that pass under others are drawn first, by their sheet (layout.js),
// each sheet through one mask that erases from it a band GAP wider each
// side than each line over one of them, near where they cross. Then each
// finished call's gear.
//
// The map moves in pieces: as a card opens, each project, or each quarter
// of the open node's, moves by one displacement, and a piece is all the
// nodes shown at one displacement. Each piece is a layer, which moves. A
// project's lines are shared out by the pieces its nodes are in, again only
// when that changes: a line whose ends and whose crossings all move with
// one piece keeps its shape, so it is drawn as laid out, in that piece's
// share of the project; any other line a move bends, so it is drawn anew
// each frame, where it is shown, in the project's bent share, in a layer of
// its own that stays. A share is drawn in its own paths, again only when
// its gears change, and moves between layers as it is. So an open draws
// again only the open node's project, and a frame of the fly only the
// lines it bends. At rest everything is one piece, so the map is one layer.
const endsOf = new WeakMap();
const ends = (key, r) => endsOf.get(r) ?? endsOf.set(r, key.split(">")).get(r);
function bend(key) {
  const r = routes.get(key);
  if (!r) return null;
  const [from, to] = ends(key, r);
  const move = (id) => { const p = positions.get(id), s = shown.get(id); return s && p ? [s.x - p.x, s.y - p.y] : [0, 0]; };
  const m0 = move(from), m1 = move(to);
  if (!m0[0] && !m0[1] && !m1[0] && !m1[1]) return null;
  const y0 = r.P[0][1], y1 = r.P.at(-1)[1];
  return ([x, y]) => {
    const u = y1 === y0 ? 0 : Math.max(0, Math.min(1, (y - y0) / (y1 - y0)));
    return [x + m0[0] + (m1[0] - m0[0]) * u, y + m0[1] + (m1[1] - m0[1]) * u];
  };
}
// A line where it is shown, or as laid out (`bent` false): its paths.
function line(key, r, bent) {
  const at = bent && bend(key), ats = r.gaps.map((g) => bent && bend(g.over));
  return !at && ats.every((a) => !a) ? r : paths(r, at, ats);
}
const ink = (r) => (r.W ? { fill: r.colour } : { fill: "none", stroke: r.colour, "stroke-width": LIFE, "stroke-linejoin": "round" });
const everywhere = { x: -1e5, y: -1e5, width: 2e5, height: 2e5 };
// A layer of lines: its group, moved by `at`, holding its shares'.
let made = 0;
function newLayer(under) {
  const L = { g: svgEl("g"), at: ZERO };
  if (under) edgesLayer.prepend(L.g); else edgesLayer.append(L.g);
  return L;
}
const dropLayer = (L) => L.g.remove();
// A finished call's gear: green done, red failed, grey stopped.
const GEAR = { green: "#4f8a55", red: "#b3352c", faint: "#a19f96" };
// Stacked in this order: the sheets, fills, strokes, gears, each kind in
// the order of its colours.
const COLOURS = [...Object.values(LINE), ...Object.values(GEAR)];
const rankOf = (kind, colour) => "fsg".indexOf(kind) * COLOURS.length + COLOURS.indexOf(colour);
const DASHES = { fill: "none", stroke: "#fff", "stroke-width": 8, "stroke-dasharray": "3.5 3" };
const BANDS = { s: { fill: "none", stroke: "#000", "stroke-width": LIFE + 2 * GAP }, f: { fill: "#000" } };
function mask(id) {
  const m = svgEl("mask");
  for (const [a, v] of Object.entries({ id, maskUnits: "userSpaceOnUse", ...everywhere })) m.setAttribute(a, v);
  return m;
}
// A share: some of a project's lines (their `keys` and `routes`), and the
// gears of its nodes in that piece, each one's colour, centre and radius;
// the `paths` it is drawn in, by their keys, in the `layer` they are in,
// with the gears they show (`drawn`). Its paths stack in their own order,
// apart from other shares': no two projects overlap.
// Its lines and gears are in its project's own frame. Its paths are in its
// group `g`, moved `dx` from that frame, where the project sits, and its
// masks too: the mask of dashes, over its dashed lines, and each sheet's.
// Its masks are its own, in its group, so nothing is moved inside a mask:
// Chromium holds five times the tiles for a mask over moved paths.
const share = (bent) => ({ i: made++, keys: [], routes: [], gears: [], bent, paths: new Map(), g: null, dashes: null, sheets: [], layer: null, drawn: null, dx: 0 });
function frame(S) {
  if (!S.g) { S.g = svgEl("g"); S.g.setAttribute("transform", `translate(${S.dx} 0)`); }
  return S.g;
}
function dashesOf(S) {
  if (!S.dashes) {
    S.dashes = { mask: mask(`dashes${S.i}`), g: svgEl("g") };
    S.dashes.g.setAttribute("mask", `url(#dashes${S.i})`);
  }
  return S.dashes;
}
// A sheet: its mask, white but for its bands, and its two groups through
// it, the dashed one inside the mask of dashes.
function sheet(S, n) {
  if (!S.sheets[n]) {
    const id = `sheet${S.i}-${n}`, m = mask(id), rect = svgEl("rect"), g = svgEl("g"), dg = svgEl("g");
    for (const [a, v] of Object.entries({ fill: "#fff", ...everywhere })) rect.setAttribute(a, v);
    m.append(rect);
    for (const e of [g, dg]) e.setAttribute("mask", `url(#${id})`);
    dashesOf(S);
    S.sheets[n] = { g, dg, mask: m };
  }
  return S.sheets[n];
}
// Where in a share a path goes: its group (`g`), its dashed lines (`d`),
// its mask of dashes (`m`), or a sheet's lines, dashed lines or mask.
function parentOf(S, [slot, n]) {
  if (slot === "g") return frame(S);
  if (slot === "d") return dashesOf(S).g;
  if (slot === "m") return dashesOf(S).mask;
  return sheet(S, n)[{ sg: "g", sdg: "dg", sm: "mask" }[slot]];
}
const sameList = (a, b) => a.length === b.length && a.every((v, j) => v === b[j]);
const sameGear = (a, b) => a.colour === b.colour && a.x === b.x && a.y === b.y && a.radius === b.radius;
const sameGears = (a, b) => a.length === b.length && a.every((v, j) => sameGear(v, b[j]));
// A share in layer L: its masks, then its dashed lines, the sheets from the
// top one down, through them, then its paths in their order.
function stack(L, S) {
  const ps = [...S.paths.values()].sort((a, b) => a.rank - b.rank).map((p) => [p, parentOf(S, p.at)]);
  const g = frame(S), sheets = S.sheets.filter(Boolean).reverse();
  if (S.dashes) {
    g.append(S.dashes.mask, ...sheets.map((s) => s.mask), S.dashes.g, ...sheets.map((s) => s.g));
    S.dashes.g.prepend(...sheets.map((s) => s.dg));
  }
  for (const [p, at] of ps) at.append(p);
  L.g.append(g);
  S.layer = L;
}
// A share drawn in layer L: its lines where they are shown if it is bent,
// else as laid out. Its lines of one kind and colour are one path, as are
// its gears of one colour, its dashes, and its bands in each sheet. Whether
// its paths need stacking.
function drawShare(L, S) {
  const W = new Map(), add = (k, d, attrs, at, rank = -1) => {
    if (!d) return;
    let w = W.get(k);
    if (!w) W.set(k, w = { parts: [], attrs, at, rank });
    w.parts.push(d);
  };
  for (let j = 0; j < S.keys.length; j++) {
    const r = S.routes[j], { d, mid, s, f } = line(S.keys[j], r, S.bent), n = r.sheet, kind = r.W ? "f" : "s";
    // A dashed line: whole under the mask, its centre in the mask's dashes.
    if (r.dashed) add("m", mid, DASHES, ["m"]);
    const at = n === undefined ? [r.dashed ? "d" : "g"] : [r.dashed ? "sdg" : "sg", n];
    add(`${n ?? ""}${r.dashed ? "d" : ""}${kind}${r.colour}`, d, r, at, rankOf(kind, r.colour));
    if (n !== undefined) for (const [b, d] of [["s", s], ["f", f]]) add(`${n}${b}`, d, BANDS[b], ["sm", n]);
  }
  for (const { colour, x, y, radius } of S.gears) add(`g${colour}`, gear(x, y, radius), { fill: colour, "fill-rule": "evenodd" }, ["g"], rankOf("g", colour));
  let fresh = S.layer !== L;
  for (const [k, w] of W) {
    let p = S.paths.get(k);
    if (!p) {
      p = svgEl("path");
      for (const [a, v] of Object.entries(w.attrs.P ? ink(w.attrs) : w.attrs)) p.setAttribute(a, v);
      Object.assign(p, { at: w.at, rank: w.rank, parts: [] });
      S.paths.set(k, p);
      fresh = true;
    }
    if (!sameList(p.parts, w.parts)) { p.parts = w.parts; p.setAttribute("d", w.parts.join("")); }
  }
  for (const [k, p] of S.paths) if (!W.has(k)) { p.remove(); S.paths.delete(k); }
  S.drawn = S.gears;
  return fresh;
}
function undraw(S) {
  S.g?.remove();
  Object.assign(S, { paths: new Map(), g: null, dashes: null, sheets: [], layer: null, drawn: null });
}
// A project's lines shared out by the pieces its nodes are in, `part`, by
// their index in the project: -1 for none.
function shareOut(l, part, pieces) {
  const of = new Map(l.boxes.map(([id], k) => [id, part[k]]));
  const shares = Array.from({ length: pieces }, () => share(false)), bent = share(true);
  const pieceOf = (key) => {
    const r = routes.get(key);
    if (!r) return -1;
    const [a, b] = ends(key, r), j = of.get(a) ?? -1;
    return of.get(b) === j ? j : -1;
  };
  for (const [key, r] of l.lines) {
    const j = pieceOf(key), S = j >= 0 && r.gaps.every((g) => pieceOf(g.over) === j) ? shares[j] : bent;
    S.keys.push(key); S.routes.push(r);
  }
  return { lines: l.lines, part, shares, bent };
}
// Each project's lines as last shared out, by its layout; the layer of the
// piece that has not moved, those of the pieces that have, and the bent
// lines' layer while there are any; the shares drawn.
const ZERO = "translate(0 0)";
const split = new WeakMap();
let rest = null, moved = [], bentLayer = null, live = new Set();
// Which project's layout each node is in, for the layout it is of.
let projectOf = new Map(), indexed = null;
// The lines where the nodes are shown, or where they are after the nodes in
// `ids` moved: only a project one of them is in is shared out again.
export function drawEdges(ids) {
  if (indexed !== positions) {
    projectOf = new Map();
    for (const l of laid.values()) for (const [id] of l.boxes) projectOf.set(id, l);
    indexed = positions;
  }
  const touched = ids && new Set();
  if (ids) for (const id of ids) { const l = projectOf.get(id); if (l) touched.add(l); }
  // The pieces: the nodes shown at one displacement from where they are
  // laid out, to a hundredth of a pixel, as two nodes' tweens round apart.
  // The one that has not moved first.
  const pieces = [{ x: 0, y: 0, shares: [] }], bent = [], bends = new Set();
  const pieceAt = ({ x, y }) => {
    let q = pieces.find((q) => Math.abs(q.x - x) < .01 && Math.abs(q.y - y) < .01);
    if (!q) pieces.push(q = { x, y, shares: [] });
    return q;
  };
  for (const l of laid.values()) {
    let w = split.get(l);
    if (!w || w.boxes !== l.boxes || w.lines !== l.lines || !touched || touched.has(l)) {
      // Its pieces' displacements (`at`), each node's piece, and its gears.
      const part = [], at = [], gears = [];
      for (const [id, p] of l.boxes) {
        const s = shown.get(id);
        if (!s) { part.push(-1); continue; }
        const x = s.x - p.x, y = s.y - p.y;
        let j = at.findIndex((d) => Math.abs(d.x - x) < .01 && Math.abs(d.y - y) < .01);
        if (j < 0) j = at.push({ x, y }) - 1;
        part.push(j);
        // A gear in its piece, where it is laid out.
        const n = graph.nodes.get(id);
        if (n?.kind === "chip" && !n.running && !s.card) gears.push([j, centre({ ...p, x: p.x - l.dx }), n]);
      }
      if (!w || w.lines !== l.lines || !sameList(w.part, part)) w = shareOut(l, part, at.length);
      w.boxes = l.boxes;
      w.at = at;
      split.set(l, w);
      for (const S of [...w.shares, w.bent]) {
        if (S.dx === l.dx) continue;
        S.dx = l.dx;
        S.g?.setAttribute("transform", `translate(${S.dx} 0)`);
      }
      const was = w.shares.map((S) => S.gears);
      for (const S of w.shares) S.gears = [];
      for (const [j, c, n] of gears) w.shares[j].gears.push({ colour: GEAR[n.end], x: c.x, y: c.y, radius: radius(n) });
      // Gears as they were are the same gears, so a share whose gears are
      // unchanged is not compared again each frame.
      w.shares.forEach((S, j) => { if (sameGears(was[j], S.gears)) S.gears = was[j]; });
      bends.add(w.bent);
    }
    w.shares.forEach((S, j) => { if (S.keys.length || S.gears.length) pieceAt(w.at[j]).shares.push(S); });
    if (w.bent.keys.length) bent.push(w.bent);
  }
  // Each piece to a layer: the one that has not moved to the one at rest;
  // any other to the one its shares are in, unless another took it first.
  const free = new Set(moved), placed = [];
  moved = [];
  for (const [j, q] of pieces.entries()) {
    if (j && !q.shares.length) continue;
    let L = rest ??= newLayer(false);
    if (j) {
      L = q.shares.map((S) => S.layer).find((M) => free.has(M)) ?? free.values().next().value ?? newLayer(false);
      free.delete(L);
      moved.push(L);
    }
    const at = `translate(${q.x} ${q.y})`;
    if (L.at !== at) { L.at = at; L.g.setAttribute("transform", at); }
    placed.push([L, q.shares]);
  }
  if (bent.length) placed.push([bentLayer ??= newLayer(true), bent]);
  // Each share drawn where it is new, bent or its gears changed. A layer
  // with a share new to it is stacked again, its shares in their order, so
  // the page stacks what it shows as it would drawn afresh.
  const next = new Set();
  for (const [L, shares] of placed) {
    let restack = false;
    for (const S of shares) {
      next.add(S);
      if (S.bent ? bends.has(S) : S.drawn !== S.gears && (!S.drawn || !sameGears(S.drawn, S.gears))) restack = drawShare(L, S) || restack;
      restack ||= S.layer !== L;
    }
    if (restack) for (const S of shares) stack(L, S);
  }
  for (const S of live) if (!next.has(S)) undraw(S);
  live = next;
  for (const L of free) dropLayer(L);
  if (!bent.length && bentLayer) { dropLayer(bentLayer); bentLayer = null; }
}
const f2 = (v) => (Math.round(v * 100) / 100).toString();
function gear(cx, cy, R) {
  const r = R * .71, n = 8, step = (2 * Math.PI) / n, pts = [];
  for (let k = 0; k < n; k++) {
    const a = k * step - Math.PI / 2;
    for (const [rad, da] of [[r, -.34], [R, -.2], [R, .2], [r, .34]]) pts.push(`${f2(cx + rad * Math.cos(a + da * step))},${f2(cy + rad * Math.sin(a + da * step))}`);
  }
  const h = R * .32;
  return `M${pts.join("L")}ZM${f2(cx + h)},${f2(cy)}A${h},${h} 0 1 0 ${f2(cx - h)},${f2(cy)}A${h},${h} 0 1 0 ${f2(cx + h)},${f2(cy)}Z`;
}

// Why a task is stuck, while it matters: a place it starts in that could
// not be made, or its last turn not responding.
export function trouble(t) {
  const failed = t.waiting?.kind === "starting" ? t.waiting.failed || [] : [];
  if (failed.length) return `${failed.map((f) => `Couldn't make ${f.limb}: ${f.why}.`).join(" ")} The harness keeps trying: abandon it, or start again elsewhere.`;
  const x = t.trouble;
  if (!x || isDone(t)) return null;
  if (x.until != null) return past(x.until) ? null : `Limited until ${when(x.until)}`;
  if (!t.failures) return null;
  const times = t.failures === 1 ? "once" : `${t.failures} times in a row`;
  const next = x.retry == null ? "" : ` Trying again at ${new Date(x.retry).toLocaleTimeString([], { hour12: false })}.`;
  return `Waiting on the provider: it failed ${times}, last with ${x.text}.${next}`;
}

// ─── The whole page, from the view ─────────────────────────────────────────
let shownBefore = false;
// The view folded into the map: what it is, where everything goes, drawn
// again where that moved once its layouts have landed. Whether it moved.
export async function rebuild() {
  const plan = layout(openId, now());
  foldWhenDue.set(foldsAt);
  if (plan === null) return false;
  await plan.ready;
  return placed(plan);
}
function placed(plan) {
  if (!plan.place()) return false;
  if (openId) setSeam(seamFor(openId) || seam);
  drawMap();
  return true;
}
// The page again when the account's hold lifts: the gauges, and each held
// task's node.
const holdLifts = waker(() => refresh());
// The map again when the next finished project's fold falls due.
const foldWhenDue = waker(() => refresh());
// The map redrawn from the view. It resolves once a layout that began after
// the call has landed, so a caller can rely on what this view put there:
// a call while one runs waits for the one after it, which all such calls share.
// Each pass costs what changed: the layout is the same objects while its
// input is, so the map is drawn again, and glides to where it now goes,
// only when the layout or the open card's place (`seam`, which `target`
// reads) is new; what the nodes show is read again every pass. While new
// layouts are laid, the map shows what it showed, as it is now.
let running = null, queued = null, glided = { positions: null, seam: null };
export function refresh() {
  if (!view) return Promise.resolve();
  if (running) return queued ??= running.catch(() => {}).then(() => { queued = null; return refresh(); });
  running = (async () => {
    try {
      await landed();
      const plan = staged("laying out the map", () => layout(openId, now()));
      foldWhenDue.set(foldsAt);
      if (plan?.waits) { staged("dressing the map", dressNodes); staged("drawing the page", render); }
      if (plan !== null) await plan.ready;
      await landed();
      const changed = plan !== null && staged("placing the map", () => placed(plan));
      if (!changed) staged("dressing the map", dressNodes);
      if (glided.positions !== positions || glided.seam !== seam) {
        glided = { positions, seam };
        glide(null, { T: shownBefore ? 420 : 0 });
      }
      if (changed && framed && !openId) fit(shownBefore, true);
      shownBefore = true;
      staged("drawing the page", render);
    } finally {
      running = null;
    }
  })();
  return running;
}
// A card opening, closing or moving lands before the map moves under it.
async function landed() {
  for (let m; m !== moving;) await (m = moving);
}
// A face that arrives after the labels were measured changes their widths;
// a face only the card uses changes nothing on the map.
document.fonts.addEventListener("loadingdone", (e) => { if (remeasure(e.fontfaces)) refresh(); });

export function render() {
  if (!view) return;
  set($("#empty"), "hidden", view.tasks.length > 0 || !!openId);
  drawing(holdLifts, renderCorner);
  const q = view.queue || [];
  document.title = q.length ? `(${q.length}) Harness` : "Harness";
  notify(q);
  // The card moves to the task its own goes on as once that has a place: a
  // task the layout being laid will place stays where it is until then.
  const next = openId && openId !== NEW ? successor(openId) : openId;
  if (next !== openId && positions.has(next)) goStaying(next);
  else if (openId) renderPanel();
  syncCompose();
  renderOthers();
  placeMarks();
}

// ─── What needs Max, off screen ────────────────────────────────────────────
// What waits on Max where the camera does not show it is a mark at the
// screen's edge, a pin whose point is toward it; a click brings it to the
// middle of the screen, where a click on it opens it.
const marksEl = $("#marks"), markEls = new Map();
// The boxes of the chrome over the map, each with its element: the bottom
// bar's buttons and corner. Read once each time one changes, never as the
// camera moves, and only where the page is already laid out: in the
// observer below, which runs after a frame's layout, so reading them never
// lays out the map, as a read while its nodes are new would. A size change
// reaches the observer by itself (the bar hidden is its size gone); what
// moves one, or hides one in the bar, is said by its writer (`coverCheck`)
// calling `chromeChanged`, and read after the next layout. Until then the
// marks keep clear of where the chrome was.
let boxes = [];
const resized = new ResizeObserver(() => {
  boxes = [...document.querySelectorAll("#bottom > :not(.spacer)")]
    .map((el) => Object.assign(el.getBoundingClientRect().toJSON(), { el })).filter((r) => r.width > 0);
  placeMarks();
});
for (const e of [$("#bottom"), $("#corner")]) resized.observe(e);
// Observing an element again reports its size after the next layout, if it
// has one: the body always does.
export function chromeChanged() { resized.unobserve(document.body); resized.observe(document.body); }
export const chrome = () => boxes;
addEventListener("resize", chromeChanged);
export function placeMarks() {
  if (!view) return;
  // The marks run round a rectangle inset from the screen, clear of the
  // bottom bar; each sits where the line from the middle to its node crosses
  // it, so it slides as the camera moves, round corners too.
  const m = 20, l = m, t = m, r = windowSize.w - m, b = windowSize.h - m - 40;
  const w = r - l, h = b - t, P = 2 * (w + h), ox = windowSize.w / 2, oy = (t + b) / 2;
  const marks = [];
  for (const q of view.queue || []) {
    const id = q.task, p = shown.get(id);
    if (!p || id === openId) continue;
    const c = centre(p), x = cam.x + c.x * cam.k, y = cam.y + c.y * cam.k;
    if (x >= 0 && x <= windowSize.w && y >= 0 && y <= windowSize.h) continue;
    const dx = x - ox, dy = y - oy, f = Math.min(Math.abs(w / 2 / dx), Math.abs(h / 2 / dy));
    const ex = ox + dx * f, ey = oy + dy * f;
    // Distance along the perimeter, clockwise from the top left corner.
    const s = Math.abs(ey - t) < 0.5 ? ex - l : Math.abs(ex - r) < 0.5 ? w + ey - t : Math.abs(ey - b) < 0.5 ? w + h + r - ex : 2 * w + h + b - ey;
    marks.push({ id, x, y, s, d: Math.hypot(dx, dy) });
  }
  // Neighbours closer than a mark's width push each other apart evenly, so a
  // group spreads and moves as one. Nodes in line with the middle, as a
  // column is when one of it is centred, go in order of distance.
  marks.sort((u, v) => (Math.abs(u.s - v.s) < 0.5 ? u.d - v.d : u.s - v.s));
  const n = marks.length, gap = Math.min(30, P / Math.max(n, 1));
  const apart = (i) => marks[(i + 1) % n].s - marks[i].s + (i === n - 1 ? P : 0);
  for (let k = 0; n > 1 && k < 16 * n; k++) {
    let moved = false;
    for (let i = 0; i < n; i++) {
      const u = marks[i], v = marks[(i + 1) % n], d = apart(i);
      if (d < gap - 0.01) { const e = (gap - d) / 2; u.s -= e; v.s += e; moved = true; }
    }
    if (!moved) break;
  }
  const at = (s) => {
    s = ((s % P) + P) % P;
    return s < w ? [l + s, t] : s < w + h ? [r, t + s - w] : s < 2 * w + h ? [r - (s - w - h), b] : [l, b - (s - 2 * w - h)];
  };
  // A mark never covers what Max presses: one under the open card or the
  // bottom bar's buttons or an archive card fades out.
  // What is in the world is where the camera puts it; what is on the
  // screen is read once each time it changes, never as the camera moves.
  const ui = [...chrome()];
  const onScreen = (s) => { const left = cam.x + s.x * cam.k, top = cam.y + s.y * cam.k; return { left, top, right: left + s.w * cam.k, bottom: top + s.h * cam.k }; };
  if (openId && cardShown) ui.push(onScreen(cardShown));
  for (const s of shown.values()) if (s.card) ui.push(onScreen(s));
  const seen = new Set();
  for (const { id, x, y, s } of marks) {
    seen.add(id);
    let a = markEls.get(id);
    if (!a) {
      a = el("button", "offscreen");
      a.type = "button";
      // The button's circle, r 12, and a point 6 beyond it on the right,
      // meeting the circle where a line from the point touches it.
      a.innerHTML = '<svg viewBox="-18 -18 36 36"><path d="M18 0 8-8.944A12 12 0 1 0 8 8.944z"/><circle r="3.5"/></svg>';
      a.onclick = () => centreOn(id);
      marksEl.append(a);
      markEls.set(id, a);
    }
    a.title = byId[id]?.name || "";
    const [cx, cy] = at(s);
    a.classList.toggle("under", ui.some((u) => cx > u.left - 12 && cx < u.right + 12 && cy > u.top - 12 && cy < u.bottom + 12));
    a.style.transform = `translate(${cx}px, ${cy}px)`;
    $("svg", a).style.transform = `rotate(${Math.atan2(y - cy, x - cx)}rad)`;
  }
  for (const [id, a] of markEls) if (!seen.has(id)) { a.remove(); markEls.delete(id); }
}
// The camera, at the zoom it has, moved to put a node in the middle.
function centreOn(id) {
  const p = shown.get(id);
  if (!p) return;
  setFramed(false);
  const c = centre(p);
  glide({ k: cam.k, x: windowSize.w / 2 - c.x * cam.k, y: windowSize.h / 2 - c.y * cam.k }, { T: 420 });
}
