import { $, el, set, svgEl, windowSize } from "./base.js";
import { BIG, byId, centre, glyph, graph, isDone, laid, layout, look, positions, radius, remeasure, routes, shortName, shown, stateOf, successor, view, waitingOn, whenRelaid } from "./map.js";
import { cam, cardShown, drag, edgesLayer, fit, framed, glide, lookFrom, mapAsLeft, near, nodesLayer, seam, seamFor, setFramed, setSeam, sight } from "./camera.js";
import { layer, MARK, session, STATES } from "./blobs.js";
import { ICON, ROLE } from "./icons.js";
import { DASH, DASH_GAP, filled, lengths, LIFE, LINE, path } from "./layout.js";
import { fillTip, hoverable, tipFor } from "./hover.js";
import { notify, renderCorner } from "./chrome.js";
import { go, goesBackTo, goStaying, moving, NEW, openId, renderPanel } from "./card.js";
import { renderOthers, syncCompose } from "./compose.js";
import { drawing, past, waker } from "./clock.js";
import { staged } from "./health.js";
import { finding, found } from "./newchat.js";
import { watch } from "./onscreen.js";

// ─── Drawing the map ───────────────────────────────────────────────────────
// Three layers, moved by the camera together: the lines, in one SVG under
// everything (#under); the nodes, on one canvas (blobs.js: a blob for each
// big node, a mark for every other); and, over them in the world, each big
// node's and running chip's name and the place it is pressed, and the open
// card. A small dot has no element: a press on the ground finds it (`hitAt`),
// as it does a fold when the press misses the fold's own.
// Lines and elements are in the document only `near` the view (camera.js), so
// what they cost goes by what Max is looking at, not by how much his agents
// have ever done.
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
  s.dress(hollow ? String(waitingOn(t).n) : hasIcon(t) ? t.role : glyph(t), hollow, n?.pips ?? 0);
  return s;
}
const hasIcon = (t) => Object.hasOwn(ROLE, t.role);
// Task t on a pill: its blob's colours and centre, small.
export function chipDot(t) {
  const d = paint(el("span", "d", hasIcon(t) ? null : glyph(t)), t);
  if (hasIcon(t)) d.innerHTML = `<svg viewBox="0 0 24 24"><path d="${ROLE[t.role].path}"/></svg>`;
  return d;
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
// The blobs for the nodes laid out, made and removed, the elements of those
// gone removed, and each new node shown where it grows from: a function of
// the layout, which holds every input of `elOf`, so it runs only when the
// layout changed.
let built = null;
const bigs = new Set();
function build() {
  for (const [id, a] of nodeEls) if (!positions.has(id) || !elOf(id)) { a.remove(); nodeEls.delete(id); }
  for (const [id, h] of handles) if (!positions.has(id) || !graph.nodes.get(id)?.big || positions.get(id).card) { h.remove(); handles.delete(id); }
  for (const id of shown.keys()) if (!positions.has(id)) shown.delete(id);
  bigs.clear();
  const grows = shown.size > 0;
  for (const [id, p] of positions) {
    const n = graph.nodes.get(id);
    // A new node grows out of what it hangs from.
    if (!shown.has(id)) {
      const from = grows && n?.deps.map((d) => shown.get(d)).find(Boolean);
      shown.set(id, from && !p.card ? { ...p, x: from.x + from.w / 2 - p.w / 2, y: from.y + from.top - p.top } : { ...p });
    }
    if (n?.big && !p.card) {
      bigs.add(id);
      if (!handles.has(id) && blobs) handles.set(id, blobs.put(BIG, sessionOf(n)));
    }
  }
  const showing = new Set([...bigs].map((id) => graph.nodes.get(id).t.id));
  for (const t of sessions.keys()) if (!showing.has(t)) sessions.delete(t);
}
// Node `id`'s element, of `kind`, dressed.
function newNode(id, kind) {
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
  dressEl(id, a);
  nodesLayer.append(a);
  nodeEls.set(id, a);
  return a;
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
  for (const [id, a] of nodeEls) dressEl(id, a);
  if (dressMarks()) blobs?.marks(marks, nmarks);
  if (tipFor) fillTip();
}
function dressEl(id, a) {
  const n = graph.nodes.get(id), kind = elOf(id);
  if (!kind) return;
  const faded = finding && !found.has(n?.t.id ?? id) ? " unmatched" : "";
  if (kind === "card") {
    const t = byId[id];
    if (!t) return;
    set(a, "className", `node archived${n?.fold?.new ? " new" : ""}${faded}`);
    if (a.style.getPropertyValue("--st") !== colours(t).fill) a.style.setProperty("--st", colours(t).fill);
    set(a.style, "width", `${positions.get(id).w}px`);
    set($(".name", a), "textContent", shortName(t));
  } else {
    set(a, "className", `node ${kind}${n.yours ? " yours" : ""}${n.fold?.new ? " new" : ""}${n.fold ? SIDE[positions.get(id).name] : ""}${id === openId ? " selected" : ""}${faded}`);
    set($(".name", a), "textContent", n.label);
  }
  if (n?.fold) set(a, "ariaLabel", foldName(n));
}
// A fold's class by where the layout put its name: left of it, right, or
// nowhere, and then it shows while the fold is hovered or focused.
const SIDE = { [-1]: " left", 0: " unnamed", 1: "" };
// What a fold says to a screen reader: what it holds, and whether Max has
// seen it.
const foldName = (n) => `${shortName(n.t)}: ${n.fold.tasks} finished ${n.fold.tasks === 1 ? "task" : "tasks"}, folded${n.fold.new ? ", not yet seen" : ""}`;
// Which element a node has: a card, a big node's, a fold's (`finished`: its
// name; card.css styles `.fold`), a running chip's (`work`: and `.chip`), or
// none.
function elOf(id) {
  const p = positions.get(id), n = graph.nodes.get(id);
  return p?.card ? "card" : n?.big ? "big" : n?.fold ? "finished" : n?.kind === "chip" && n.running ? "work" : null;
}

// Every node where it is shown now, or only those in `ids`, which moved: the
// elements near the view moved, made or let go, the blobs placed, and the
// marks written for the canvas.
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
  const c = centre(s);
  let a = nodeEls.get(id);
  if (!isNear(s.x, s.y, s.x + s.w, s.y + s.h)) { if (a) { a.remove(); nodeEls.delete(id); a = null; } }
  else if (!a) { const kind = elOf(id); if (kind) a = newNode(id, kind); }
  if (a) a.style.transform = s.card ? `translate(${s.x}px, ${s.y}px)` : `translate(${c.x}px, ${c.y}px)`;
  handles.get(id)?.at(c.x, c.y);
  return c;
}
// Whether a box of the world touches rect `q` of it: what is near the view, unless given.
const isNear = (x0, y0, x1, y1, q = near) => q !== null && x1 >= q.x0 && x0 <= q.x1 && y1 >= q.y0 && y0 <= q.y1;
// The elements near the view, once what is near has changed.
export function drawNames() { for (const [id, s] of shown) if (nodeEls.has(id) || elOf(id)) place(id, s); }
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
      // A fold Max hasn't seen: edged in ink, as its name is.
      if (n.fold?.new) { look1[3] = 1.5; look1.set(INK, 8); look1[11] = dim; }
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
    if (!n || n.big || s.card || (elOf(id) && !n.fold)) continue;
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
// Lines of one colour and kind are one path: the filled ones (tapers, and
// what a line over them leaves of the ones under it; each wound the same
// way, so where they overlap they fill as one), the ones that pass under
// others first, and the strokes. Then each finished call's gear.
// Nothing is masked: a mask is a picture of its own for each tile of the
// screen, and made the lines fifteen times what they cost to draw.
//
// The map moves in pieces: as a card opens, each project, or each quarter
// of the open node's, moves by one displacement, and a piece is all the
// nodes shown at one displacement. Each piece is a layer, which moves. A
// project's lines and gears are shared out by the pieces its nodes are in,
// again only when that changes: a line whose ends and whose crossings all
// move with one piece keeps its shape, so it is drawn as laid out, in that
// piece's layer; any other line a move bends, so it is drawn anew each
// frame, where it is shown, in the project's bent share, in a layer of its
// own that stays. A piece's share of a project is cut into runs by where its
// lines and gears are, each drawn in its own paths, and a run that holds
// what it held is not drawn again, whatever layer it moves to; one that is
// not near the view is in none, and is drawn once it comes near. So an open or
// a new agent draws again only the runs it cuts through, not its whole
// project, and a frame of the fly only the lines it bends. At rest
// everything is one piece, so the map is one layer.
//
// What follows from a line alone is worked out once, when first asked for:
// its two ends, by its key; its path as laid out; the box that is in.
const once = (of) => { const got = new WeakMap(); return (r, key) => got.get(r) ?? got.set(r, of(r, key)).get(r); };
const ends = once((_, key) => key.split(">"));
const asLaid = once((r) => path(r));
const boxOf = once(({ P }) => {
  const b = [...NOWHERE];
  for (let i = 0; i < P.length; i++) { const k = i & 1; if (P[i] < b[k]) b[k] = P[i]; if (P[i] > b[k + 2]) b[k + 2] = P[i]; }
  return b;
});
// How far a line's two ends are shown from where they are laid out.
const move = (id) => { const p = positions.get(id), s = shown.get(id); return s && p ? [s.x - p.x, s.y - p.y] : [0, 0]; };
const moves = (key, r) => ends(r, key).map(move);
function bend(key) {
  const r = routes.get(key);
  if (!r) return null;
  const [m0, m1] = moves(key, r);
  if (!m0[0] && !m0[1] && !m1[0] && !m1[1]) return null;
  const y0 = r.P[1], y1 = r.P[r.P.length - 1];
  return ([x, y]) => {
    const u = y1 === y0 ? 0 : Math.max(0, Math.min(1, (y - y0) / (y1 - y0)));
    return [x + m0[0] + (m1[0] - m0[0]) * u, y + m0[1] + (m1[1] - m0[1]) * u];
  };
}
// A line where it is shown, or as laid out (`bent` false): its path.
function line(key, r, bent) {
  const at = bent && bend(key), ats = r.gaps.map((g) => bent && bend(g.over));
  return !at && ats.every((a) => !a) ? asLaid(r) : path(r, at, ats);
}
const ink = (r) => (filled(r) ? { fill: r.colour } : { fill: "none", stroke: r.colour, "stroke-width": r.width ?? LIFE, "stroke-linejoin": "round", ...(r.dashed && { "stroke-dasharray": `${DASH} ${DASH_GAP}` }) });
// A layer of lines: its group, moved by `at`, holding one for each project
// in it, moved to where the project sits (a path moved alone costs a frame
// more), which holds a group for each kind and colour of path, in their order.
function newLayer(under) {
  const L = { g: svgEl("g"), at: ZERO, projects: new Map() };
  if (under) edgesLayer.prepend(L.g); else edgesLayer.append(L.g);
  return L;
}
const dropLayer = (L) => L.g.remove();
// Moves group `o.g` to `at`.
function moveTo(o, at) {
  if (o.at !== at) o.g.setAttribute("transform", o.at = at);
}
// Where a layer's paths of project `P` and rank `rank` go.
function groupOf(L, P, rank) {
  let o = L.projects.get(P);
  if (!o) { L.projects.set(P, o = { g: svgEl("g"), at: null, ranks: new Map() }); L.g.append(o.g); }
  moveTo(o, P.at);
  let g = o.ranks.get(rank);
  if (g) return g;
  const over = [...o.ranks.keys()].filter((r) => r > rank);
  o.ranks.set(rank, g = svgEl("g"));
  o.g.insertBefore(g, over.length ? o.ranks.get(Math.min(...over)) : null);
  return g;
}
// A finished call's gear: green done, red failed, grey stopped.
const GEAR = { green: "#4f8a55", red: "#b3352c", faint: "#a19f96" };
// Stacked in this order: the lines under others, dashes, fills, strokes, gears,
// each kind in the order of its colours.
const COLOURS = [...Object.values(LINE), ...Object.values(GEAR)];
const rankOf = (kind, colour) => "udfsg".indexOf(kind) * COLOURS.length + COLOURS.indexOf(colour);
// A share: lines (their `keys` and `routes`) or gears (each one's colour,
// centre and radius) that move with one piece, or all of a project's `bent`
// lines; the `box` they are in; the `paths` it is drawn in, by their keys,
// in the `layer` they are in; and whether they show what it holds (`drawn`).
// Its lines and gears are in its project's own frame.
const share = (bent = false) => ({ bent, box: null, keys: [], routes: [], gears: [], paths: new Map(), layer: null, drawn: false });
const sameList = (a, b) => a.length === b.length && a.every((v, j) => v === b[j]);
const sameGear = (a, b) => a === b || !!a && !!b && a.colour === b.colour && a.x === b.x && a.y === b.y && a.radius === b.radius;
const sameGears = (a, b) => a.length === b.length && a.every((v, j) => sameGear(v, b[j]));
// Boxes, as [x0, y0, x1, y1]; and the box share `S` is in, all of what it holds.
const NOWHERE = [Infinity, Infinity, -Infinity, -Infinity];
const around = (a, b) => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[2], b[2]), Math.max(a[3], b[3])];
const shareBox = (S) => S.box ??= S.gears.reduce((b, g) => around(b, [g.x - g.radius, g.y - g.radius, g.x + g.radius, g.y + g.radius]), S.routes.reduce((b, r) => around(b, boxOf(r)), NOWHERE));
// Whether box `b` of project `P`, moved by x and y, is near the view (`isNear`).
const boxNear = (b, P, x, y, q = near) => isNear(b[0] + P.dx + x, b[1] + P.dy + y, b[2] + P.dx + x, b[3] + P.dy + y, q);
const undraw = (S) => { for (const p of S.paths.values()) p.remove(); S.layer = null; };
// Share `S` of project `P` in layer `L`, drawn if it isn't: its lines where
// they are shown if it is bent, else as laid out. Its lines of one kind and
// colour are one path, as are its gears of one colour.
function putShare(L, P, S) {
  if (!S.drawn) drawShare(S, P);
  for (const p of S.paths.values()) {
    const g = groupOf(L, P, p.rank);
    if (p.parentNode !== g) g.append(p);
  }
  S.layer = L;
}
// Whether line `r` of project `P`, bent, may be in sight: it lies within the
// boxes it would be in had all of it moved with either end. It is drawn
// again each frame, so only where it shows.
function bentInSight(key, r, P) {
  const at = ([x, y], [x0, y0, x1, y1]) => [x0 + x, y0 + y, x1 + x, y1 + y];
  const [a, b] = moves(key, r).map((m) => at(m, boxOf(r)));
  return boxNear(around(a, b), P, 0, 0, sight);
}
function drawShare(S, P) {
  const W = new Map(), add = (kind, colour, d, attrs) => {
    const k = `${kind}${colour}${attrs["stroke-width"] ?? ""}`;
    let w = W.get(k);
    if (!w) W.set(k, w = { parts: [], attrs, rank: rankOf(kind, colour) });
    w.parts.push(d);
  };
  for (let j = 0; j < S.keys.length; j++) {
    const r = S.routes[j];
    if (S.bent && !bentInSight(S.keys[j], r, P)) continue;
    const d = line(S.keys[j], r, S.bent);
    if (d) add(r.gaps.length || (r.dashed && r.W) ? "u" : r.dashed ? "d" : r.W ? "f" : "s", r.colour, d, ink(r));
  }
  for (const { colour, x, y, radius } of S.gears) add("g", colour, gear(x, y, radius), { fill: colour, "fill-rule": "evenodd" });
  for (const [k, w] of W) {
    let p = S.paths.get(k);
    if (!p) {
      p = svgEl("path");
      for (const [a, v] of Object.entries(w.attrs)) p.setAttribute(a, v);
      Object.assign(p, { rank: w.rank, parts: [] });
      S.paths.set(k, p);
    }
    if (!sameList(p.parts, w.parts)) { p.parts = w.parts; p.setAttribute("d", w.parts.join("")); }
  }
  for (const [k, p] of S.paths) if (!W.has(k)) { p.remove(); S.paths.delete(k); }
  S.drawn = true;
}
// A project's lines and gears in runs: `rows`, each line's
// key and route, its ends by their boxes, and the lines over it by their
// rows; `gears`, by its boxes (null for a node with none); and `runs`, each
// some rows or some gears, and the share that holds all of it. A run is what
// starts in one band of the project's own frame, BAND px deep or, for the
// lines longer than that, four times or sixteen or as many as it takes: so it
// is about as long as what it holds, and a line or a gear more or less
// changes the run it is in and no other. The runs the project had before
// (`was`) are the same runs by their names, drawn again only for what
// changed, and it is the same `project` (where it sits its `at`, and `dx`
// and `dy`). Shorter runs are drawn again less, but every path costs each
// frame that draws anything: with 600 paths, 10 ms to sort them into layers;
// with 200, 2. A dashed line is cut into lengths that each fit a band, each
// a row of its own: a gap or a taper in it, where each dash is a shape of a
// hundred letters, then costs only the length it is in, not every dash of a
// line that can run down a whole project, beside hundreds more.
const BAND = 1024;
const partsOf = once((r) => (r.dashed ? lengths(r, .75 * BAND) : [r]));
// Which band: a number of its own for each place and depth.
function bandOf(y0, y1) {
  let deep = BAND;
  while (y1 - y0 > deep) deep *= 4;
  return Math.max(0, Math.floor(y0 / deep)) * 64 + Math.log2(deep);
}
function runsOf(l, was) {
  const box = new Map(l.boxes.map(([id], k) => [id, k])), drawn = l.lines.flatMap(([key, r]) => partsOf(r).map((part) => [key, part])), row = new Map(drawn.map(([key], i) => [key, i]));
  const rows = drawn.map(([key, r]) => { const [a, b] = ends(r, key); return { key, r, a: box.get(a) ?? -1, b: box.get(b) ?? -1, over: r.gaps.map((g) => row.get(g.over) ?? -1) }; });
  const runs = new Map();
  const put = (kind, name, i) => {
    let run = runs.get(name);
    if (!run) runs.set(name, run = { kind, of: [], whole: null });
    run.of.push(i);
  };
  // Named by their bands, the gears' below none and the lines' from none up.
  rows.forEach(({ r }, i) => { const [, y0, , y1] = boxOf(r); put("lines", bandOf(y0, y1), i); });
  l.boxes.forEach(([, p], i) => { const y = p.y + l.y0; put("gears", -1 - bandOf(y, y), i); });
  for (const [name, run] of runs) {
    const before = was?.runs.get(name)?.whole;
    run.whole = before ?? share();
    if (run.kind === "gears") continue;
    const keys = run.of.map((i) => rows[i].key), routes = run.of.map((i) => rows[i].r);
    if (before && sameList(before.keys, keys) && sameList(before.routes, routes)) continue;
    Object.assign(run.whole, { keys, routes, box: null, drawn: false });
  }
  return { rows, runs, gears: [], project: was?.project ?? { at: null, dx: 0, dy: 0 } };
}
// Its gears read again from the graph.
function readGears(l, w) {
  w.gears = l.boxes.map(([id, p]) => {
    const n = graph.nodes.get(id);
    if (n?.kind !== "chip" || n.running || p.card) return null;
    const c = centre({ ...p, x: p.x - l.dx, y: p.y + l.y0 });
    return { colour: GEAR[n.end], x: c.x, y: c.y, radius: radius(n) };
  });
  let fresh = false;
  for (const { kind, of, whole } of w.runs.values()) if (kind === "gears") {
    const gears = of.map((k) => w.gears[k]).filter(Boolean);
    if (!sameGears(whole.gears, gears)) { Object.assign(whole, { gears, box: null, drawn: false }); fresh = true; }
  }
  return fresh;
}
// Its shares by the pieces its nodes are in, `part`, by their index in the
// project (-1 for none), each with its piece: a run in one piece as it is,
// and one the pieces cut through in a share for each, its bent lines apart.
function shareOut(w, part) {
  const bent = share(true), shares = [];
  const pieces = w.rows.map(({ a, b }) => (a >= 0 && part[a] === part[b] ? part[a] : -1));
  const lineIn = (i) => (w.rows[i].over.every((o) => pieces[o] === pieces[i]) ? pieces[i] : -1);
  for (const { kind, of, whole } of w.runs.values()) {
    const lines = kind === "lines", held = lines ? of : of.filter((k) => w.gears[k]);
    if (!held.length) continue;
    const at = held.map((i) => (lines ? lineIn(i) : part[i]));
    if (at[0] >= 0 && at.every((j) => j === at[0])) { shares.push([whole, at[0]]); continue; }
    const cut = new Map();
    held.forEach((i, k) => {
      const j = at[k], S = j < 0 ? lines && bent : cut.get(j) ?? cut.set(j, share()).get(j);
      if (S && lines) { S.keys.push(w.rows[i].key); S.routes.push(w.rows[i].r); } else if (S) S.gears.push(w.gears[i]);
    });
    for (const [j, S] of cut) shares.push([S, j]);
  }
  Object.assign(w, { part, bent, shares });
}
// Each project as last drawn, by its layout; the layer of the piece that
// has not moved, those of the pieces that have, and the bent lines' layer
// while there are any; the shares drawn.
const ZERO = "translate(0 0)";
let split = new Map();
let rest = null, moved = [], bentLayer = null, live = new Set();
// Which project's layout each node is in, for the layout it is of.
let projectOf = new Map(), indexed = null;
// The lines near the view where the nodes are shown, or where they are after
// the nodes in `ids` moved: only a project one of them is in is shared out
// again. While they are `going` on, pieces that come to move as one stay
// two: at the end of a glide they meet a few at a time, and each time would
// share it out.
export function drawEdges(ids, going = false) {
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
  const pieces = [{ x: 0, y: 0, shares: [] }], bent = [], was = split;
  const pieceAt = ({ x, y }) => {
    let q = pieces.find((q) => Math.abs(q.x - x) < .01 && Math.abs(q.y - y) < .01);
    if (!q) pieces.push(q = { x, y, shares: [] });
    return q;
  };
  // The projects as they were, by their first nodes: how one laid again finds
  // what it was.
  let firsts = null;
  const wasOf = (l) => (firsts ??= new Map([...was.values()].map((w) => [w.boxes[0]?.[0], w]))).get(l.boxes[0]?.[0]);
  split = new Map();
  for (const l of laid.values()) {
    let w = was.get(l);
    if (w?.boxes !== l.boxes || w.lines !== l.lines || !touched || touched.has(l)) {
      // Its pieces' displacements (`at`), and each node's piece.
      let part = [], at = [];
      for (const [id, p] of l.boxes) {
        const s = shown.get(id);
        if (!s) { part.push(-1); continue; }
        const x = s.x - p.x, y = s.y - p.y;
        let j = at.findIndex((d) => Math.abs(d.x - x) < .01 && Math.abs(d.y - y) < .01);
        if (j < 0) j = at.push({ x, y }) - 1;
        part.push(j);
      }
      const anew = w?.lines !== l.lines;
      if (anew) w = runsOf(l, wasOf(l));
      const gears = (anew || !touched || w.graph !== graph) && readGears(l, w);
      if (going && !anew && !gears) {
        const now = [];
        if (w.part.every((j, k) => (j < 0 ? part[k] < 0 : part[k] >= 0 && (now[j] ??= part[k]) === part[k]))) { part = w.part; at = now.map((j) => at[j]); }
      }
      if (anew || gears || !sameList(w.part, part)) shareOut(w, part);
      Object.assign(w, { boxes: l.boxes, lines: l.lines, graph, at });
      Object.assign(w.project, { at: `translate(${l.dx} ${-l.y0})`, dx: l.dx, dy: -l.y0 });
    }
    split.set(l, w);
    w.bent.drawn = false;
    for (const [S, j] of w.shares) if (boxNear(shareBox(S), w.project, w.at[j].x, w.at[j].y)) pieceAt(w.at[j]).shares.push([S, w.project]);
    if (w.bent.keys.length) bent.push([w.bent, w.project]);
  }
  // Each piece to a layer: the one that has not moved to the one at rest;
  // any other to the one its shares are in, unless another took it first.
  const free = new Set(moved), next = new Set();
  moved = [];
  const put = (L, shares) => { for (const [S, P] of shares) { next.add(S); putShare(L, P, S); } };
  for (const [j, q] of pieces.entries()) {
    if (j && !q.shares.length) continue;
    let L = rest ??= newLayer(false);
    if (j) {
      L = q.shares.map(([S]) => S.layer).find((M) => free.has(M)) ?? free.values().next().value ?? newLayer(false);
      free.delete(L);
      moved.push(L);
    }
    moveTo(L, `translate(${q.x} ${q.y})`);
    put(L, q.shares);
  }
  if (bent.length) put(bentLayer ??= newLayer(true), bent);
  for (const S of live) if (!next.has(S)) undraw(S);
  live = next;
  for (const L of free) dropLayer(L);
  // A project that has gone leaves no group behind.
  const here = new Set([...split.values()].map((w) => w.project));
  for (const L of [rest, ...moved, bentLayer]) for (const [P, o] of L?.projects ?? []) if (!here.has(P)) { o.g.remove(); L.projects.delete(P); }
  if (!bent.length && bentLayer) { dropLayer(bentLayer); bentLayer = null; }
}
// A gear is drawn from its middle, so those of one radius are one shape: a
// project has a gear for each call its agents have finished.
const f2 = (v) => Math.round(v * 100) / 100;
const gearShapes = new Map();
const gear = (x, y, radius) => { const R = f2(radius); return `M${f2(x)},${f2(y)}${gearShapes.get(R) ?? gearShapes.set(R, gearOf(R)).get(R)}`; };
function gearOf(R) {
  const n = 8, step = (2 * Math.PI) / n;
  let d = "", at = [0, 0];
  const to = (kind, x, y) => { const p = [f2(x), f2(y)]; d += `${kind}${f2(p[0] - at[0])},${f2(p[1] - at[1])}`; at = p; };
  for (let k = 0; k < n; k++) {
    const a = k * step - Math.PI / 2;
    for (const [rad, da] of [[R * .71, -.34], [R, -.2], [R, .2], [R * .71, .34]]) to(d ? "l" : "m", rad * Math.cos(a + da * step), rad * Math.sin(a + da * step));
  }
  // Closing goes back to where the teeth began, which the hole starts from.
  at = [f2(R * .71 * Math.cos(-.34 * step - Math.PI / 2)), f2(R * .71 * Math.sin(-.34 * step - Math.PI / 2))];
  d += "z";
  const h = f2(R * .32);
  to("m", h, 0);
  return `${d}a${h},${h} 0 1 0 ${f2(-2 * h)},0a${h},${h} 0 1 0 ${f2(2 * h)},0z`;
}

// Why a task is stuck, while it matters: a place it starts in that could
// not be made, the account held, or its last turn not responding.
export function trouble(t) {
  const failed = t.waiting?.kind === "starting" ? t.waiting.failed || [] : [];
  if (failed.length) return `${failed.map((f) => `Couldn't make ${f.limb}: ${f.why}.`).join(" ")} The harness keeps trying: abandon it, or start again elsewhere.`;
  const { cls, text } = look(t), x = t.trouble;
  if (cls === "stuck") return text;
  if (!x || !t.failures || isDone(t)) return null;
  const times = t.failures === 1 ? "once" : `${t.failures} times in a row`;
  const next = x.retry == null || past(x.retry) ? "" : ` Trying again at ${new Date(x.retry).toLocaleTimeString([], { hour12: false })}.`;
  return `Waiting on the provider: it failed ${times}, last with ${x.text}.${next}`;
}

// ─── The whole page, from the view ─────────────────────────────────────────
let shownBefore = false;
function placed(plan) {
  if (!plan.place()) return false;
  if (openId) setSeam(seamFor(openId) || seam);
  drawMap();
  return true;
}
// The page again when the account's hold lifts: the gauges, and each held
// task's node.
const holdLifts = waker(() => refresh());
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
      const plan = staged("laying out the map", layout);
      if (plan?.waits) { staged("dressing the map", dressNodes); staged("drawing the page", render); }
      if (plan !== null) await plan.ready;
      await landed();
      const changed = plan !== null && staged("placing the map", () => placed(plan));
      if (!changed) staged("dressing the map", dressNodes);
      if (glided.positions !== positions || glided.seam !== seam) {
        glided = { positions, seam };
        // The first map is where he left it, or framed; under a chat already
        // open, it comes in round the card, and that is where closing goes.
        const left = shownBefore ? null : mapAsLeft();
        if (left && openId) goesBackTo(left);
        else if (left) lookFrom(left);
        else if (!shownBefore && framed && !openId) fit(false, true);
        glide(null, { T: shownBefore ? 420 : 0 });
      }
      if (changed && shownBefore && framed && !openId) fit(true, true);
      shownBefore = true;
      staged("drawing the page", render);
      watch();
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
whenRelaid(refresh);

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
    a.title = a.ariaLabel = byId[id]?.name ?? "";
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
// One the keyboard goes to is brought into view if it is out of it.
$("#nodes").addEventListener("focusin", (e) => {
  const a = e.target.closest(".node"), id = a?.hash.slice(1), r = a?.getBoundingClientRect();
  if (openId || !positions.has(id) || !a.matches(":focus-visible")) return;
  if (r.left < 0 || r.top < 0 || r.right > windowSize.w || r.bottom > windowSize.h) centreOn(id);
});
