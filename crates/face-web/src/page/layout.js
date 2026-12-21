// ─── The map's layout: composed, and its lines ─────────────────────────────
// Across, each life is a block: its dots on one upright line, and the
// blocks of the lives that grow from its dots beside that line, packed
// against what is already there by per-row contours (Reingold-Tilford over
// rows). The newest child goes innermost, so an older one still running
// passes outside it and their starts don't cross, and each takes the side
// where it sits nearer the line, or, when neither is, the side its life's
// bag deals it (`bag`). A child's line runs up to the row below the dot it
// grew from; a result read by the life it grew from is kept clear down to
// the row that reads it.
//
// A block's arrangement is a function of its own dots' rows (relative to
// its top in the past, to the band's top in the band), their widths, the
// rows its line spans, and its children's contours and rows. A `Composer`
// keeps it (`memo`) until one of those changes, so an apply recomposes the
// blocks whose key changed and those above them whose contour changed, and
// every other block keeps its shape and at most slides with its parent. The
// band's place is one number outside every key: a contour's line still open
// to the present is a run to the end of the past (its tail), not to a row
// number.
//
// Down, the past is a layered graph's rows: one below the lowest
// dependency, then by time within its slack (`byTime`). The present is a
// band one below the deepest row the past reaches: every live node on the
// band's row (or just above a live node that depends on it), what waits
// below what it waits on, and anything that depends on a live node in the
// band too. Rows are as tall as their nodes, and apart enough that no line
// between two rows runs flatter than FLAT. Nothing here asks the browser
// for geometry: sizes come in with the nodes, and lines are points.
//
// A node: { id, deps, life, light, old, big, r, lo, hi, along, top, foot,
// now, planned, fork }. `life` names its life, `light` a tool's, `old` an
// old version's, `fork` a fork's (a copy of its maker's context); `r` is a
// dot's radius, and a big node reaches `top` above its centre and `foot`
// below. `lo` and `hi` are how far it reaches left and right of its centre
// (its label is to the right), `along` how tall it is. `now` is a live
// node, `planned` one that waits on what it depends on. `time`, if known,
// is [when it began, when it ended], in ms, the end null while it goes on.
// Nodes come after everything they depend on.

// An agent's line is LIFE wide, a tool's (`light`) TOOL. A line of a dot's
// own life runs TUCK under its edge. A taper runs from TIP up to its line's
// width over at most TAPER, then keeps it; it narrows to a point over its
// last POINT, which stops NGAP short of the dot it starts from or rejoins.
// A crossing's gap is GAP each side of the line over it, and only where the
// lines cross at STEEP or more: at a shallower angle they run along each
// other, and a gap would cut the line under into islands, so the line over
// simply covers it.
export const LIFE = 2.2;
const TOOL = 1.2;
export const GAP = 1.5;
const TIP = .5, POINT = 4, NGAP = 1.5, TUCK = -.6, TAPER = 48;
const STEEP = Math.PI / 6;
// Ports, pizza-wise: a dot's left and right slices are kept clear, and the
// lines out of its bottom, and into its top, leave or arrive within WIDE of
// upright. Its own life's lines stand upright in the middle; the others
// spread either side, in the order they run to, at most STEP apart, closer
// when more must fit. At its port a line points LEAN of the way from
// upright to straight out from the middle.
const WIDE = Math.PI / 3, STEP = Math.PI / 9, LEAN = .5;
// A big node's half width, for where lines meet it.
const BIG_HALF = 13;
// A life's children of one dot take sides dealt in turn from a bag of BAG,
// half each side, shuffled, when neither side sits nearer.
const BAG = 4;
// The flattest a line between two rows runs on average, from upright.
const FLAT = Math.PI / 3;

// One project laid out: each node's centre, y = 0 on the present row, and
// each edge's line. With the project's Composer from its last layout, only
// what changed since is recomposed; the picture is the same either way.
export function layOut(nodes, composer = new Composer()) {
  return composer.apply(nodes).laid();
}

// The composition kept between applies, so an apply costs what changed.
// `stats` says what the last apply cost: ms in each stage, and the blocks
// (and their nodes) recomposed.
export class Composer {
  constructor() {
    this.V = new Map();       // id -> vertex
    this.blocks = new Map();  // life -> block
    this.serial = 0;
  }

  apply(nodes) {
    const t0 = performance.now();
    this.misplaced = [];
    this.structure(nodes);
    const t1 = performance.now();
    this.rank();
    const t2 = performance.now();
    const n = this.compose();
    const t3 = performance.now();
    this.place();
    const t4 = performance.now();
    this.stats = { structure: t1 - t0, rank: t2 - t1, compose: t3 - t2, place: t4 - t3, ...n };
    return this;
  }

  // The vertices, their deps and kids, and the lives as blocks, each with
  // the dot it grew from (`from`, its first dot's first dependency, which
  // is its `grow` line's) and its children in the order they appeared.
  structure(nodes) {
    const V = this.V, order = [], seen = new Set();
    for (const [i, n] of nodes.entries()) {
      let v = V.get(n.id);
      if (!v) V.set(n.id, (v = { id: n.id, x: 0, y: 0 }));
      v.n = n; v.i = i;
      seen.add(n.id);
      order.push(v);
    }
    for (const id of [...V.keys()]) if (!seen.has(id)) V.delete(id);
    for (const v of order) { v.deps = []; v.kids = []; }
    for (const v of order) for (const d of v.n.deps) { const u = V.get(d); if (u) { v.deps.push(u); u.kids.push(v); } }
    const was = this.blocks, blocks = new Map();
    for (const v of order) {
      let k = blocks.get(v.n.life);
      if (!k) {
        k = was.get(v.n.life) ?? { id: v.n.life, serial: this.serial++, memo: null, ver: 0 };
        k.own = []; k.kids = []; k.light = v.n.light;
        blocks.set(v.n.life, k);
      }
      k.own.push(v);
      v.life = k;
    }
    this.blocks = blocks;
    this.order = order;
    this.list = [...blocks.values()];
    for (const k of this.list) {
      k.first = k.own[0]; k.last = k.own.at(-1);
      k.from = k.first.deps[0] ?? null;
      k.parent = k.from?.life ?? null;
      if (k.parent) k.parent.kids.push(k);
    }
    this.roots = this.list.filter((k) => !k.parent);
  }

  // Rows. The past: one below the lowest dependency, then by time within
  // its slack (today's `byTime`). The band: live and planned nodes and what
  // depends on them, ranked from the band's top; every live node on one row
  // (`L`), but one a live node depends on, which sits just above it. Sets
  // each vertex's `band`, `rank` (the past's) or `b` (the band's), and
  // `row`, its row in the whole: the band starts at `Pp + 1`.
  rank() {
    const O = this.order;
    let Pp = -1;
    for (const v of O) {
      v.band = !!(v.n.now || v.n.planned) || v.deps.some((d) => d.band);
      if (v.band) continue;
      let r = 0;
      for (const d of v.deps) r = Math.max(r, d.rank + 1);
      v.rank = r;
      Pp = Math.max(Pp, r);
    }
    byTime(O, Pp);
    const below = (v) => { let b = 0; for (const d of v.deps) if (d.band) b = Math.max(b, d.b + 1); return b; };
    const behind = (v) => v.n.now && v.kids.some((k) => k.n.now);
    let L = 0;
    for (const v of O) if (v.band) v.b = below(v);
    for (const v of O) if (v.band && v.n.now && !behind(v)) L = Math.max(L, v.b);
    for (const v of O) if (v.band && v.n.now && !behind(v)) v.b = L;
    for (let i = O.length - 1; i >= 0; i--) {
      const v = O[i];
      if (!v.band || !behind(v)) continue;
      let m = Infinity;
      for (const k of v.kids) if (k.n.now) m = Math.min(m, k.b);
      v.b = Math.max(v.b, m - 1);
    }
    for (const v of O) if (v.band && !v.n.now) v.b = below(v);
    let live = false;
    for (const v of O) { v.row = v.band ? Pp + 1 + v.b : v.rank; live ||= v.band; }
    this.Pp = Pp;
    // The present row, y = 0: the live row, or the deepest row of a
    // project with nothing live.
    this.present = live ? Pp + 1 + L : Pp;
  }

  // Every block whose key changed recomposed, children first (a child
  // appears after its parent). Returns how many blocks, and their nodes.
  compose() {
    let blocks = 0, nodes = 0;
    for (const k of this.list) k.top = !k.parent ? (k.first.band ? BAND : k.first.rank) : k.from.band ? BAND : k.from.rank + 1;
    for (let i = this.list.length - 1; i >= 0; i--) {
      const k = this.list[i], key = this.keyOf(k);
      if (k.memo && same(k.memo.key, key)) continue;
      blocks++; nodes += k.own.length;
      const { contour, dx } = this.arrange(k);
      if (!k.memo || !sameContour(k.memo.contour, contour)) k.ver++;
      k.memo = { key, contour, dx };
    }
    return { blocks, nodes };
  }

  // A row's code in a key: past rows from the block's top, band rows past
  // a million.
  code(k, v) { return v.band ? 1e6 + v.b : v.rank - k.top; }

  // Where a block's line ends: its last dot, or the row above the dot of
  // its parent's life that reads its result, whichever is lower.
  end(k) {
    let end = { band: k.last.band, r: k.last.band ? k.last.b : k.last.rank - k.top };
    for (const v of k.last.kids) {
      if (v.life !== k.parent) continue;
      const e = v.band ? { band: true, r: v.b - 1 } : { band: false, r: v.rank - k.top - 1 };
      if (e.band && e.r < 0) { e.band = false; e.r = Infinity; }
      if (later(e, end)) end = e;
    }
    return end;
  }

  keyOf(k) {
    const key = [k.top === BAND ? 1 : 0, k.own.length];
    for (const v of k.own) key.push(this.code(k, v), v.n.lo, v.n.hi);
    const e = this.end(k);
    key.push(e.band ? 1e6 + e.r : e.r);
    const at = new Map(k.own.map((v, i) => [v, i]));
    for (const c of k.kids) key.push(c.serial, c.ver, c.top === BAND ? -1 : c.top - k.top, at.get(c.from));
    return key;
  }

  // A block's own dots and line, then its children packed either side,
  // newest first, so the newest sits innermost and an older one still
  // running passes outside it. Each takes the side where it sits nearer
  // the line by more than MIN_DX, or else the side its dot's bag deals it
  // (a dot's children in turn). Its contour, and each child's offset
  // across.
  // Where a vertex sits in a block whose top is `top`: past rows from the
  // top, band rows from the band's. A dot of the past above its block's top
  // can't be, since a dot sits below what it depends on and a block's dots
  // follow the dot it grew from; if one is, it is drawn on the top row and
  // named in `misplaced`, so the map still draws and the page says so.
  slot(v, top) {
    if (v.band) return { band: true, r: v.b };
    if (top === BAND || v.rank < top) {
      this.misplaced.push(`${v.id} on past row ${v.rank}, above its block's top (${top === BAND ? "the band" : top})`);
      return top === BAND ? { band: true, r: 0 } : { band: false, r: 0 };
    }
    return { band: false, r: v.rank - top };
  }

  arrange(k) {
    const A = new Contour();
    for (const v of k.own) {
      const s = this.slot(v, k.top);
      A.put(s, -(v.n.lo + PAD), v.n.hi + PAD);
    }
    const start = k.parent ? (k.top === BAND ? { band: true, r: 0 } : { band: false, r: 0 }) : this.slot(k.first, k.top);
    A.span(start, this.end(k), -LINE_HALF, LINE_HALF);
    const pos = new Map(k.own.map((v, i) => [v, i])), turn = new Map(), deal = new Map();
    for (const c of k.kids) {
      const p = pos.get(c.from), j = turn.get(c.from) ?? 0, s0 = bag(k.id, Math.floor(p / BAG))[p % BAG];
      turn.set(c.from, j + 1);
      deal.set(c, j % 2 ? -s0 : s0);
    }
    const dx = new Map();
    for (let i = k.kids.length - 1; i >= 0; i--) {
      const c = k.kids[i], C = c.memo.contour, s = c.top === BAND ? 0 : c.top - k.top;
      const r = A.clear(C, s, 1), l = A.clear(C, s, -1);
      const d = r < -l - MIN_DX ? r : -l < r - MIN_DX ? l : deal.get(c) > 0 ? r : l;
      A.merge(C, s, d);
      dx.set(c, d);
    }
    return { contour: A, dx };
  }

  // Each node's x: its block's, which is its parent's plus its offset;
  // roots side by side, packed.
  place() {
    const F = new Contour(), at = new Map();
    let top = Infinity;
    for (const k of this.roots) if (k.top !== BAND) top = Math.min(top, k.top);
    for (const [i, k] of this.roots.entries()) {
      const C = k.memo.contour, s = k.top === BAND ? 0 : k.top - top;
      const d = i === 0 ? 0 : F.clear(C, s, 1);
      F.merge(C, s, d);
      at.set(k, d);
    }
    const walk = (k, x) => {
      k.x = x;
      for (const v of k.own) v.x = x;
      for (const c of k.kids) walk(c, x + k.memo.dx.get(c));
    };
    for (const k of this.roots) walk(k, at.get(k));
  }

  // The layout as layout.js gives it: each node's centre, y = 0 on the
  // present row, and each edge's line. A line runs through a point on each
  // row it crosses: a life's own line straight down, any other line
  // straight from end to end, so a change of column is spread over every
  // gap the line crosses. Rows are today's heights: each as tall as its
  // tallest node plus 17, and apart enough that no line between two rows
  // runs flatter than FLAT.
  laid() {
    const edges = this.ruler();
    ports(edges);
    for (const e of edges) route(e);
    const cuts = crossings(edges);
    const key = (e) => `${e.v.id}>${e.d.id}`;
    const gaps = edges.map(() => []);
    for (const c of cuts) if (c.angle >= STEEP) gaps[c.under].push({ over: key(edges[c.over]), ...near(edges[c.over], c) });
    const sheet = sheets(edges, gaps);
    return { misplaced: this.misplaced, at: new Map(this.order.map((v) => [v.id, { x: v.x, y: v.y }])), edges: edges.map((e, i) => ({ from: e.v.id, to: e.d.id, kind: e.kind, P: e.P, W: e.W, sheet: sheet[i], gaps: gaps[i] })) };
  }

  // Each edge with its kind and its points on the rows it crosses, and
  // every node's and point's y, from the rows' heights.
  ruler() {
    /** @type {any[]} */
    const edges = [];
    for (const v of this.order) for (const d of v.deps) edges.push({ v, d });
    kinds(edges);
    const tall = [], wide = [];
    for (const v of this.order) tall[v.row] = Math.max(tall[v.row] ?? 0, v.n.along);
    for (const e of edges) {
      const { v, d } = e, n = v.row - d.row;
      const x = e.kind === "life" ? () => v.x : (r) => d.x + ((v.x - d.x) * (r - d.row)) / n;
      e.mid = [];
      for (let r = d.row + 1; r < v.row; r++) e.mid.push({ x: x(r), row: r });
      let px = d.x;
      for (const [r, X] of [...e.mid.map((m) => [m.row, m.x]), [v.row, v.x]]) { wide[r - 1] = Math.max(wide[r - 1] ?? 0, Math.abs(X - px)); px = X; }
    }
    const rows = Math.max(0, ...this.order.map((v) => v.row)) + 1, ys = [0];
    for (let r = 1; r < rows; r++) ys[r] = ys[r - 1] + Math.max((tall[r - 1] ?? 0) / 2 + (tall[r] ?? 0) / 2 + 17, (wide[r - 1] ?? 0) / Math.tan(FLAT));
    const y0 = ys[Math.max(0, this.present)] ?? 0;
    for (const v of this.order) v.y = ys[v.row] - y0;
    // A line out of its own life's runs straight: each gap it crosses
    // takes its share of the change of column by its height. Each was
    // made tall enough for an equal share, so no share runs flatter.
    for (const e of edges) {
      const { v, d } = e, h = ys[v.row] - ys[d.row];
      for (const m of e.mid) {
        m.y = ys[m.row] - y0;
        if (e.kind !== "life") m.x = d.x + ((v.x - d.x) * (ys[m.row] - ys[d.row])) / h;
      }
    }
    return edges;
  }
}

// A block in the band from its top.
const BAND = -1;
// A dot reaches PAD past its own reach (`lo` and `hi`, which already keep 3
// px), a line LINE_HALF either side of its middle: a dot and a line keep 5
// px apart, two dots 6, two lines 4. A child's line stands at least MIN_DX
// from its parent's. Blocks are rigid, so every pixel here is paid on every
// row a block shares with its neighbours: on Max's biggest project, dots 8
// px apart and lines 6 made it 1.35× wider and 1.14× taller than this.
const PAD = 3, LINE_HALF = 2, MIN_DX = 8;

const later = (a, b) => (a.band !== b.band ? a.band : a.r > b.r);
function same(a, b) {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
  return true;
}
function sameContour(a, b) {
  return same(a.L, b.L) && same(a.R, b.R) && same(a.bL, b.bL) && same(a.bR, b.bR) && a.tL === b.tL && a.tR === b.tR;
}

// A block's reach either side of its line, row by row: in the past (`L`,
// `R`, rows from the block's top), past them to the end of the past (the
// tail, `tL`, `tR`: lines still open to the present), and in the band
// (`bL`, `bR`, rows from the band's top). An empty row reaches +∞ left and
// -∞ right, so it clears everything.
class Contour {
  constructor() { this.L = []; this.R = []; this.tL = Infinity; this.tR = -Infinity; this.bL = []; this.bR = []; }
  get K() { return this.L.length; }
  grow(K) { while (this.L.length < K) { this.L.push(this.tL); this.R.push(this.tR); } }
  past(r, lo, hi) { this.grow(r + 1); if (lo < this.L[r]) this.L[r] = lo; if (hi > this.R[r]) this.R[r] = hi; }
  band(b, lo, hi) {
    while (this.bL.length <= b) { this.bL.push(Infinity); this.bR.push(-Infinity); }
    if (lo < this.bL[b]) this.bL[b] = lo;
    if (hi > this.bR[b]) this.bR[b] = hi;
  }
  // Every past row from f on, to the end of the past.
  tail(f, lo, hi) {
    this.grow(f);
    for (let r = f; r < this.K; r++) { if (lo < this.L[r]) this.L[r] = lo; if (hi > this.R[r]) this.R[r] = hi; }
    this.tL = Math.min(this.tL, lo); this.tR = Math.max(this.tR, hi);
  }
  put(s, lo, hi) { if (s.band) this.band(s.r, lo, hi); else this.past(s.r, lo, hi); }
  // A line from slot a down to slot b; a past slot at row ∞ is the end of
  // the past.
  span(a, b, lo, hi) {
    if (a.band) { for (let r = a.r; r <= b.r; r++) this.band(r, lo, hi); return; }
    if (!b.band && b.r !== Infinity) { for (let r = a.r; r <= b.r; r++) this.past(r, lo, hi); return; }
    this.tail(a.r, lo, hi);
    if (b.band) for (let r = 0; r <= b.r; r++) this.band(r, lo, hi);
  }
  // How far across C, its past rows starting s rows below this one's, sits
  // clear of this contour on `side` (1 right, -1 left).
  clear(C, s, side) {
    let m = -Infinity;
    const A = { K: this.K, R: this.R, L: this.L, tR: this.tR, tL: this.tL, bR: this.bR, bL: this.bL };
    const a = side > 0 ? A.R : A.L, c = side > 0 ? C.L : C.R, at = side > 0 ? A.tR : A.tL, ct = side > 0 ? C.tL : C.tR;
    const f = (x, y) => { const d = side * (x - y); if (d > m) m = d; };
    for (let i = 0; i < C.K; i++) f(i + s < A.K ? a[i + s] : at, c[i]);
    for (let r = s + C.K; r < A.K; r++) f(a[r], ct);
    f(at, ct);
    const ab = side > 0 ? A.bR : A.bL, cb = side > 0 ? C.bL : C.bR;
    for (let b = 0; b < Math.min(ab.length, cb.length); b++) f(ab[b], cb[b]);
    return side * Math.max(m, MIN_DX);
  }
  // C added, its past rows starting s rows below this one's, dx across.
  merge(C, s, dx) {
    for (let i = 0; i < C.K; i++) this.past(i + s, C.L[i] + dx, C.R[i] + dx);
    if (C.tR > -Infinity) this.tail(s + C.K, C.tL + dx, C.tR + dx);
    for (let b = 0; b < C.bL.length; b++) this.band(b, C.bL[b] + dx, C.bR[b] + dx);
  }
}

// A node has slack: today's `byTime`, over the past alone, a kid in the
// band counting as on the band's top row.
function byTime(O, Pp) {
  const row = (k) => (k.band ? Pp + 1 : k.rank);
  for (let i = O.length - 1; i >= 0; i--) {
    const v = O[i];
    if (v.band) continue;
    let r = Pp;
    for (const k of v.kids) if (!k.band) r = Math.min(r, k.late - 1);
    v.late = Math.max(v.rank, r);
    v.slack = v.late > v.rank;
  }
  for (const v of O) {
    let t = 0;
    for (const d of v.deps) t = Math.max(t, d.t0);
    const [t0, t1] = v.n.time ?? [t, t];
    v.t0 = t0; v.t1 = t1 ?? Infinity; v.mid = t1 == null ? t0 : (t0 + t1) / 2;
  }
  for (let sweep = 0; sweep < 4; sweep++) {
    for (const v of O) {
      if (v.band || !v.slack) continue;
      let yA = 0, lo = 0, tA = v.deps.length ? -Infinity : v.t0;
      for (const u of v.deps) { yA = Math.max(yA, u.rank); lo = Math.max(lo, u.rank + 1); tA = Math.max(tA, u.t1); }
      if (!v.kids.length) { v.rank = Math.min(v.late, lo); continue; }
      tA = Math.min(tA, v.t0);
      let yB = Infinity, tB = Infinity;
      for (const k of v.kids) { yB = Math.min(yB, row(k)); tB = Math.min(tB, k.t0); }
      tB = Math.max(tB, tA);
      const f = tB > tA ? Math.min(1, Math.max(0, (v.mid - tA) / (tB - tA))) : 0.5;
      const g = Math.min(0.5, (yB - yA) / 2);
      const want = Math.min(yB - g, Math.max(yA + g, yA + f * (yB - yA)));
      v.rank = Math.min(v.late, Math.max(lo, Math.round(want)));
    }
  }
}

// Each edge's kind, and which of its ends are its dots' own: layout.js's
// `kinds`, over the blocks.
function kinds(edges) {
  for (const e of edges) {
    const { v, d } = e;
    if (v.life === d.life) e.kind = "life";
    else if (v.life.first === v && v.life.from === d) e.kind = v.n.old ? "branch" : "grow";
    else if (d === d.life.last) e.kind = "fade";
    else e.kind = "port";
    e.top = e.kind === "life" || e.kind === "fade" ? 2 : e.kind === "branch" || (e.kind === "grow" && v.n.fork) ? 1 : 0;
    e.foot = e.kind === "port" || e.kind === "fade" ? 0 : 2;
  }
}

// The i-th bag of sides of a life: BAG / 2 of each, in an order drawn from
// its name and i (FNV-1a seeding mulberry32).
function bag(life, i) {
  let h = 2166136261;
  for (const c of `${life}/${i}`) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  const draw = () => {
    h = (h + 0x6d2b79f5) | 0;
    let t = Math.imul(h ^ (h >>> 15), 1 | h);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
  };
  /** @type {number[]} */
  const sides = Array.from({ length: BAG }, (_, j) => (j < BAG / 2 ? -1 : 1));
  for (let j = BAG - 1; j > 0; j--) {
    const r = Math.floor(draw() * (j + 1));
    [sides[j], sides[r]] = [sides[r], sides[j]];
  }
  return sides;
}
// ─── Lines ─────────────────────────────────────────────────────────────────
// Where a ray from node v's middle, along unit u, leaves it, plus gap.
function edge(v, u, gap) {
  const n = v.n;
  const t = n.big ? 1 / Math.hypot(u[0] / BIG_HALF, u[1] / (u[1] < 0 ? n.top : n.foot)) : n.r;
  return [v.x + u[0] * (t + gap), v.y + u[1] * (t + gap)];
}
// Each end not its dot's own gets a port, `a` on its upper dot's bottom or
// `b` on its lower dot's top: `p` where it leaves or arrives, `k` the slope
// (dx/dy) it does so at. Each line goes to the side its next point lies
// on, from the dot's own line's next point if it has one, or else from the
// dot; each side's lines in the order of those points, nearest the middle
// innermost, one step apart, the same step both sides.
function ports(edges) {
  const at = new Map(), own = new Map();
  const mine = (key, l, x) => { if (l > (own.get(key)?.l ?? 0)) own.set(key, { l, x }); };
  const add = (v, side, e, next) => {
    const key = `${v.id}:${side}`;
    (at.get(key) ?? at.set(key, { v, side, h: [] }).get(key)).h.push({ e, next });
  };
  for (const e of edges) {
    const below = e.mid[0] ?? e.v, above = e.mid.at(-1) ?? e.d;
    if (e.top) mine(`${e.d.id}:1`, e.top, below.x); else add(e.d, 1, e, below);
    if (e.foot) mine(`${e.v.id}:-1`, e.foot, above.x); else add(e.v, -1, e, above);
  }
  for (const [key, { v, side, h }] of at) {
    const mid = own.get(key)?.x ?? v.x;
    const halves = [-1, 1].map((s) => h.filter((p) => (p.next.x < mid ? -1 : 1) === s).sort((a, b) => s * (a.next.x - b.next.x)));
    const step = Math.min(STEP, WIDE / Math.max(...halves.map((h) => h.length)));
    halves.forEach((h, j) => h.forEach(({ e }, i) => {
      const s = j ? 1 : -1, g = step * (i + 1);
      e[side > 0 ? "a" : "b"] = { p: edge(v, [s * Math.sin(g), side * Math.cos(g)], NGAP), k: s * side * Math.tan(g * LEAN) };
    }));
  }
}

const smooth = (s) => s * s * s * (10 + s * (6 * s - 15));
// A taper's width s from its thin end: TIP to w along a smootherstep over
// TAPER (or all of a shorter line), so the outline too meets the lifeline
// with no change, then w; and over the last POINT eased down to nothing,
// so the end is a point.
function taper(s, L, w) {
  const t = Math.min(1, s / POINT);
  return TIP * t * (2 - t) + (w - TIP) * smooth(Math.min(1, s / Math.min(L, TAPER)));
}
// An edge's points, and its widths if it tapers or is a tool's. A line runs
// from its upper end through its hidden points to its lower end, which
// keep lines side by side apart. Its x is a smooth function of its y
// through those points that never swings past them (monotone cubic,
// Fritsch-Butland). It leaves and arrives at its ports' slopes.
function route(e) {
  const { v, d } = e;
  const P0 = e.a ? e.a.p : edge(d, [0, 1], TUCK);
  const P1 = e.b ? e.b.p : edge(v, [0, -1], TUCK);
  e.P = curve([P0, ...e.mid.map((u) => [u.x, u.y]), P1], e.a?.k ?? 0, e.b?.k ?? 0);
  const w = (e.kind === "fade" ? d : v).life.light ? TOOL : LIFE;
  if (e.kind === "branch" || ((e.kind === "life" || (e.kind === "grow" && v.n.fork)) && w === LIFE)) { e.W = null; return; }
  if (e.kind === "life") { e.W = e.P.map(() => w); return; }
  const len = [0];
  for (let i = 1; i < e.P.length; i++) len[i] = len[i - 1] + Math.hypot(e.P[i][0] - e.P[i - 1][0], e.P[i][1] - e.P[i - 1][1]);
  const Lt = len.at(-1) || 1;
  e.W = len.map((s) => (e.kind === "grow" ? taper(s, Lt, w) : taper(Lt - s, Lt, w)));
}
// x of y through points p, top down, leaving at slope k0 and arriving at
// k1, sampled each 6 px or so; a straight stretch stays two points. Inside,
// each point's slope is 0 where the line turns back and otherwise a
// weighted harmonic mean of its two stretches' (Fritsch-Butland), so it
// never overshoots; an end's slope is its port's, but at most three times
// its stretch's where they lean the same way.
function curve(p, k0, k1) {
  const n = p.length - 1, h = [], m = [];
  for (let i = 0; i < n; i++) { h[i] = Math.max(p[i + 1][1] - p[i][1], 1e-6); m[i] = (p[i + 1][0] - p[i][0]) / h[i]; }
  const end = (k, s) => (k * s > 0 && Math.abs(k) > 3 * Math.abs(s) ? 3 * s : k);
  const t = p.map((_, i) => {
    if (i === 0) return end(k0, m[0]);
    if (i === n) return end(k1, m[n - 1]);
    const [a, b] = [m[i - 1], m[i]];
    return a * b <= 0 ? 0 : (3 * (h[i - 1] + h[i])) / ((2 * h[i] + h[i - 1]) / a + (h[i] + 2 * h[i - 1]) / b);
  });
  const P = [p[0]];
  for (let i = 0; i < n; i++) {
    const [x0, y0] = p[i], [x1, y1] = p[i + 1];
    const S = Math.abs(t[i] - m[i]) + Math.abs(t[i + 1] - m[i]) < 1e-9 ? 1 : Math.max(2, Math.ceil(Math.hypot(x1 - x0, y1 - y0) / 6));
    for (let j = 1; j <= S; j++) {
      const s = j / S, s2 = s * s, s3 = s2 * s;
      P.push([(2 * s3 - 3 * s2 + 1) * x0 + (s3 - 2 * s2 + s) * h[i] * t[i] + (3 * s2 - 2 * s3) * x1 + (s3 - s2) * h[i] * t[i + 1], y0 + (y1 - y0) * s]);
    }
  }
  return P;
}

// ─── Crossings ─────────────────────────────────────────────────────────────
// Every place two lines of different lives cross, away from a node both
// end at: the more upright one goes over, the other under. Each as
// { over, under, at, seg, angle }: `over` and `under` the indices of the
// edges, `seg` the over one's segment there, ending at P[seg], `angle`
// between the two there, from 0 to a right angle. A line out of a dot into
// another life's counts as a life of its own. Segments are bucketed in a
// grid, so this is near linear.
function crossings(edges) {
  const CELL = 24, grid = new Map(), out = [];
  const segs = [];
  edges.forEach((e, i) => {
    for (let j = 1; j < e.P.length; j++) {
      const a = e.P[j - 1], b = e.P[j], s = { i, j, a, b };
      const k = segs.push(s) - 1;
      for (let cx = Math.floor(Math.min(a[0], b[0]) / CELL); cx <= Math.floor(Math.max(a[0], b[0]) / CELL); cx++)
        for (let cy = Math.floor(Math.min(a[1], b[1]) / CELL); cy <= Math.floor(Math.max(a[1], b[1]) / CELL); cy++) {
          // One number a cell, exact within 786k px of the origin; past
          // that, cells share a bucket, which costs only pairs to test.
          const c = (cx + 32768) * 65536 + (cy + 32768);
          (grid.get(c) ?? grid.set(c, []).get(c)).push(k);
        }
    }
  });
  const seen = new Set();
  for (const cell of grid.values()) {
    for (let x = 0; x < cell.length; x++) for (let y = x + 1; y < cell.length; y++) {
      const A = segs[cell[x]], B = segs[cell[y]], ea = edges[A.i], eb = edges[B.i];
      if (A.i === B.i || own(ea) === own(eb)) continue;
      const p = meet(A.a, A.b, B.a, B.b);
      if (!p) continue;
      const shared = [ea.v, ea.d].filter((n) => n === eb.v || n === eb.d);
      if (shared.some((n) => Math.hypot(p[0] - n.x, p[1] - n.y) < (n.n.big ? 24 : n.n.r + 10))) continue;
      const key = `${Math.min(A.i, B.i)}:${Math.max(A.i, B.i)}:${Math.round(p[0] / 4)}:${Math.round(p[1] / 4)}`;
      if (seen.has(key)) continue;
      seen.add(key);
      const [o, u] = slope(A) <= slope(B) ? [A, B] : [B, A];
      out.push({ over: o.i, under: u.i, at: p, seg: o.j, angle: angle(A, B) });
    }
  }
  return out;
}
// Whose line it is, by a name: a result's is the life that finished; a
// line out of a dot into another life's is its own.
const own = (e) => (e.kind === "port" ? `${e.d.id}>${e.v.id}` : (e.kind === "fade" ? e.d : e.v).n.life);
const slope = (s) => Math.abs((s.b[0] - s.a[0]) / (s.b[1] - s.a[1] || 1e-9));
const angle = (s, t) => {
  const u = [s.b[0] - s.a[0], s.b[1] - s.a[1]], v = [t.b[0] - t.a[0], t.b[1] - t.a[1]];
  return Math.atan2(Math.abs(u[0] * v[1] - u[1] * v[0]), Math.abs(u[0] * v[0] + u[1] * v[1]));
};
function meet(p, q, r, s) {
  const d = (q[0] - p[0]) * (s[1] - r[1]) - (q[1] - p[1]) * (s[0] - r[0]);
  if (!d) return null;
  const t = ((r[0] - p[0]) * (s[1] - r[1]) - (r[1] - p[1]) * (s[0] - r[0])) / d;
  const u = ((r[0] - p[0]) * (q[1] - p[1]) - (r[1] - p[1]) * (q[0] - p[0])) / d;
  return t >= 0 && t <= 1 && u >= 0 && u <= 1 ? [p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])] : null;
}

// The over line of a crossing near where it crosses, as { P, W }: SPAN
// along it each way. The page erases that band, GAP wider than it each
// side, from the line under it, so the gap follows both lines and touches
// nothing else. Two lines LIFE wide clear each other's gap once LIFE + GAP
// apart, within (LIFE + GAP) / sin(STEEP) of a crossing at STEEP, the
// shallowest that has a gap; SPAN is twice that, room for them to bend.
const SPAN = 2 * (LIFE + GAP) / Math.sin(STEEP);
function near(e, { at, seg }) {
  const w = (i) => e.W?.[i] ?? LIFE, [a, b] = [e.P[seg - 1], e.P[seg]];
  const t = Math.hypot(at[0] - a[0], at[1] - a[1]) / (Math.hypot(b[0] - a[0], b[1] - a[1]) || 1);
  const mid = [...at, w(seg - 1) + t * (w(seg) - w(seg - 1))];
  const walk = (i, step) => {
    const out = [];
    let p = mid, s = 0;
    for (; i >= 0 && i < e.P.length; i += step) {
      const q = [...e.P[i], w(i)], d = Math.hypot(q[0] - p[0], q[1] - p[1]);
      if (s + d >= SPAN) return [...out, p.map((v, k) => v + ((SPAN - s) / d) * (q[k] - v))];
      out.push(q); s += d; p = q;
    }
    return out;
  };
  const Q = [...walk(seg - 1, -1).reverse(), mid, ...walk(seg, 1)];
  return { P: Q.map(([x, y]) => [x, y]), W: e.W && Q.map((q) => q[2]) };
}
// Each line under others on a sheet, the page's one mask for all of a
// sheet's bands: the first sheet where none of its bands touches another
// line, and no other line's band touches it, so a band erases only the line
// it was made for. Few sheets, so few masks. Each edge's sheet, or
// undefined.
function sheets(edges, gaps) {
  const box = (P, r) => { const xs = P.map((p) => p[0]), ys = P.map((p) => p[1]); return [Math.min(...xs) - r, Math.min(...ys) - r, Math.max(...xs) + r, Math.max(...ys) + r]; };
  const lines = edges.map((e) => ({ P: e.P, box: box(e.P, LIFE) }));
  const bands = gaps.map((G) => G.map((g) => ({ ...g, box: box(g.P, LIFE + 2 * GAP) })));
  const apart = (a, b) => a[2] < b[0] || b[2] < a[0] || a[3] < b[1] || b[3] < a[1];
  const touches = (i, j) => bands[i].some((g) => {
    if (apart(g.box, lines[j].box)) return false;
    const P = lines[j].P;
    for (let m = 1; m < P.length; m++) {
      const c = P[m - 1], q = P[m];
      if (apart(g.box, [Math.min(c[0], q[0]), Math.min(c[1], q[1]), Math.max(c[0], q[0]), Math.max(c[1], q[1])])) continue;
      for (let k = 1; k < g.P.length; k++) {
        const a = g.P[k - 1], p = g.P[k], r = Math.max(g.W?.[k - 1] ?? LIFE, g.W?.[k] ?? LIFE) / 2 + GAP + LIFE / 2;
        if (meet(a, p, c, q) || close(c, q, a, r) || close(c, q, p, r) || close(a, p, c, r) || close(a, p, q, r)) return true;
      }
    }
    return false;
  });
  const on = [], out = [];
  gaps.forEach((G, i) => {
    if (!G.length) return;
    let s = on.findIndex((S) => S.every((j) => !touches(i, j) && !touches(j, i)));
    if (s < 0) s = on.push([]) - 1;
    on[s].push(i);
    out[i] = s;
  });
  return out;
}
// Whether point p is within r of the segment from a to b.
function close(a, b, p, r) {
  const vx = b[0] - a[0], vy = b[1] - a[1], t = Math.max(0, Math.min(1, ((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / (vx * vx + vy * vy || 1)));
  return Math.hypot(a[0] + t * vx - p[0], a[1] + t * vy - p[1]) < r;
}

// ─── Drawing a line ────────────────────────────────────────────────────────
const f1 = (v) => (Math.round(v * 10) / 10).toString();
// A line of one width, as a stroke's path.
export const polyline = (P) => `M${P.map((p) => `${f1(p[0])},${f1(p[1])}`).join("L")}`;
// A taper, as a filled outline: out along its left, back along its right,
// so every outline winds the same way and many in one path fill as their
// union.
export function outline(P, W) {
  const left = [], right = [];
  P.forEach((p, i) => {
    const a = P[Math.max(0, i - 1)], b = P[Math.min(P.length - 1, i + 1)];
    const tx = b[0] - a[0], ty = b[1] - a[1], m = Math.hypot(tx, ty) || 1, h = W[i] / 2;
    left.push(`${f1(p[0] - (ty / m) * h)},${f1(p[1] + (tx / m) * h)}`);
    right.push(`${f1(p[0] + (ty / m) * h)},${f1(p[1] - (tx / m) * h)}`);
  });
  return `M${left.join("L")}L${right.reverse().join("L")}Z`;
}
// A line's paths, as laid out, or with its points moved by `at` and those
// of the lines over it by `ats`: its taper's outline or its stroke (`d`),
// its centre if it is dashed (`mid`), and the bands its sheet's mask erases
// round the lines over it, stroked (`s`) and filled (`f`).
export function paths(r, at = null, ats = []) {
  const P = at ? r.P.map(at) : r.P, out = { d: r.W ? outline(P, r.W) : polyline(P), mid: r.dashed ? polyline(P) : "", s: "", f: "" };
  r.gaps.forEach((g, i) => {
    const Q = ats[i] ? g.P.map(ats[i]) : g.P;
    if (g.W) out.f += outline(Q, g.W.map((w) => w + 2 * GAP));
    else out.s += polyline(Q);
  });
  return out;
}

// ─── A project, laid out and its lines drawn ───────────────────────────────
// The colours of lines: an agent's, an old version's, a call's, Max's, and
// a result done or not. Solid, so nothing shows through anything.
export const LINE = { ink: "#a3a19a", faint: "#d5d3cb", tool: "#87a0b4", max: "#e0975c", green: "#86ad87", red: "#cc7d74" };
// A project's nodes laid out (by its `composer`, as `layOut`): where each
// is (`at`), how far the project reaches, across from `x0` to `x1` and down
// to `y1`, any dots it had to misplace (`misplaced`), and each edge's line
// as drawn, keyed "from>to": its points and widths, sheet, gaps, colour,
// whether it is dashed, and its `paths` as laid out. Dashed into what is
// planned, but for a solid one's line from its own leg. A line takes its
// life's colour and keeps it: a life's own line and its start the colour
// into the dot it reaches, an old version's faint, a result how its life
// ended.
export function project(ns, composer = new Composer()) {
  const { misplaced, at, edges } = layOut(ns, composer), by = new Map(ns.map((n) => [n.id, n]));
  let x0 = Infinity, x1 = -Infinity, y1 = 0;
  for (const n of ns) { const q = at.get(n.id); x0 = Math.min(x0, q.x - n.lo); x1 = Math.max(x1, q.x + n.hi); y1 = Math.max(y1, q.y + n.along / 2); }
  const planned = (id) => by.get(id).kind === "planned";
  const dashed = (e) => (planned(e.from) && by.get(e.from).solid !== e.to) || planned(e.to);
  const colour = (e) => LINE[e.kind === "branch" ? "faint" : e.kind === "life" || e.kind === "grow" ? by.get(e.from).line : by.get(e.to).end ?? by.get(e.to).line];
  const lines = edges.map((e) => {
    const r = { P: e.P, W: e.W, sheet: e.sheet, gaps: e.gaps, dashed: dashed(e), colour: colour(e) };
    return [`${e.from}>${e.to}`, Object.assign(r, paths(r))];
  });
  return { at, lines, x0, x1, y1, misplaced };
}
