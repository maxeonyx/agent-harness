// ─── The map's layout: composed, and its lines ─────────────────────────────
// Across, each life is a block: its dots on one upright line, and the
// blocks of the lives that grow from its dots beside that line, packed
// against what is already there by per-row contours (Reingold-Tilford over
// rows). They nest: the one that starts last goes innermost, and of those
// from one dot the one read first, so an older or longer one passes outside
// it. Each takes the side where it sits nearer the line, a crossing of its
// result with another's counting as CROSS further out, or, when neither is
// nearer, the side its life's bag deals it (`bag`). One whose start or
// result goes by others stands out as far as they do (`out`), so its line
// runs out to it and back, and never past it and in again. A life that
// carries on from another's last dot stands right below it. Where a block
// is thin and it saves enough width, it steps across on its way down
// (`Contour.steps`), its children with it; a life that grew
// from no other never does.
//
// A line that crosses rows (a child's start, from the dot it grew from to
// its first dot; its result, down to the life above that reads it, its
// parent or one further up) has a lane: its place in each row's order, just
// past what its block passes there. Blocks are stiff and lanes are not, so
// a long line costs a row its own width and pushes no block out. The line
// is then pulled tight through its lane (`taut`): straight from end to end
// but where something is in the way.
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
// A small node's name takes no room: once the lines are laid, it goes
// beside its dot where it hides nothing but a plain stretch of line, or isn't
// drawn (`Lines.names`).
//
// A node: { id, deps, life, light, old, big, r, lo, hi, along, top, foot,
// now, planned, fork }. `life` names its life, `light` a tool's, `old` an
// old version's, `fork` a fork's (a copy of its maker's context); `r` is a
// dot's radius, and a big node reaches `top` above its centre and `foot`
// below. `lo` and `hi` are how far it reaches left and right of its centre
// (what is always drawn beside it included), `along` how tall it is. `now`
// is a live node, `planned` one that waits on what it depends on. `time`, if
// known, is [when it began, when it ended], in ms, the end null while it
// goes on. `name` is how wide its name is that is drawn only where there is
// room, 0 for none; `unseen` whether Max hasn't seen it, and `tasks` how
// many it stands for, which say whose name goes first.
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

// One project laid out: each node's centre, y from the top row, with the side
// its name goes (`name`: 1 right, -1 left, 0 not drawn), the
// present row's y (`y0`), and each edge's line. With the project's Composer from its last layout, only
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
    this.lines = new Lines();
    this.drawn = new Map();   // edge key -> its line as `project` drew it last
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
      // Each with every field it gets, so all share one shape.
      if (!v) V.set(n.id, (v = { id: n.id, n, i, x: 0, y: 0, deps: [], kids: [], life: null, band: false, b: 0, rank: 0, row: 0, late: 0, slack: false, t0: 0, t1: 0, mid: 0, at: null, dot: null, slices: [slice(), slice()], lines: new Map(), moved: false }));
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
        k.own = []; k.kids = []; k.head = []; k.foot = []; k.light = v.n.light;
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
    for (const k of this.list) k.reads = lowest(k);
    for (const k of this.list) k.top = !k.parent ? (k.first.band ? BAND : k.first.rank) : k.from.band ? BAND : k.from.rank + 1;
    for (let i = this.list.length - 1; i >= 0; i--) {
      const k = this.list[i], key = this.keyOf(k);
      if (k.memo && same(k.memo.key, key)) continue;
      blocks++; nodes += k.own.length;
      const R = this.arrange(k, 1), L = R.turns ? this.arrange(k, -1) : R;
      if (!k.memo || !sameBlock(k.memo[1], R) || !sameBlock(k.memo[-1], L)) k.ver++;
      k.memo = { key, 1: R, [-1]: L };
    }
    return { blocks, nodes };
  }

  // A row's code in a key: past rows from the block's top, band rows past
  // a million.
  code(k, v) { return v.band ? 1e6 + v.b : v.rank - k.top; }

  // Where a block's line ends: its last dot, or the row above the lowest dot
  // of a life above it that reads its result, whichever is lower.
  end(k) {
    const end = this.last(k), v = k.reads;
    if (!v) return end;
    const e = v.band ? { band: true, r: v.b - 1 } : { band: false, r: v.rank - k.top - 1 };
    if (e.band && e.r < 0) { e.band = false; e.r = Infinity; }
    return later(e, end) ? e : end;
  }
  last(k) { return { band: k.last.band, r: k.last.band ? k.last.b : k.last.rank - k.top }; }

  keyOf(k) {
    const key = [k.top === BAND ? 1 : 0, k.own.length];
    for (const v of k.own) key.push(this.code(k, v), v.n.lo, v.n.hi);
    const e = this.end(k);
    key.push(e.band ? 1e6 + e.r : e.r, k.reads ? this.code(k, k.reads) : 2e6);
    const at = new Map(k.own.map((v, i) => [v, i]));
    for (const c of k.kids) key.push(c.serial, c.ver, c.top === BAND ? -1 : c.top - k.top, at.get(c.from), c.reads ? this.code(k, c.reads) : 2e6, c.reads && c.reads.life !== k ? 1 : 0, this.code(k, c.last));
    return key;
  }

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

  // A block's own dots and line, then its children either side, innermost
  // first. `out` is the side of its parent it is on: a result that leaves
  // for a life above goes by on the way there, so a block with one is
  // arranged for each side (`turns`). Gives its contour; each child's offset
  // across (`dx`); the lanes beside its own rows (`placed`); and, left to
  // right, those past them (`lanes`), which are its parent's to place.
  arrange(k, out) {
    const A = new Contour();
    for (const v of k.own) A.put(this.slot(v, k.top), -(v.n.lo + PAD), v.n.hi + PAD);
    const first = this.slot(k.first, k.top), last = this.last(k), gone = k.reads ? k.reads.row : Infinity;
    A.span(first, last, -LINE_HALF, LINE_HALF);
    const pos = new Map(k.own.map((v, i) => [v, i])), turn = new Map(), deal = new Map();
    for (const c of k.kids) {
      const p = pos.get(c.from), j = turn.get(c.from) ?? 0, s0 = bag(k.id, Math.floor(p / BAG))[p % BAG];
      turn.set(c.from, j + 1);
      deal.set(c, j % 2 ? -s0 : s0);
    }
    const kids = k.kids.map((c, i) => ({ c, i, top: c.top === BAND ? 0 : c.top - k.top, s: c.from.row, e: c.reads ? c.reads.row : Infinity, away: !!c.reads && c.reads.life !== k }));
    kids.sort((p, q) => q.s - p.s || p.e - q.e || q.i - p.i);
    // The rows the block fills: past them its lanes are its parent's to place.
    let full = last.band ? Infinity : last.r + 1;
    for (const { c, top } of kids) { const C = c.memo[1].contour; full = Math.max(full, C.open || c.memo[-1].contour.open ? Infinity : top + Math.max(C.K, c.memo[-1].contour.K)); }
    const placed = [], left = [], right = [];
    const lane = (l, top, side) => {
      const a = l.a.band ? l.a : { band: false, r: l.a.r + top }, b = l.b.band ? l.b : { band: false, r: l.b.r + top };
      const past = !b.band && b.r < full;
      if (a.band || a.r < full) placed.push({ of: l.of, foot: l.foot, ...A.lane(a, past || full === Infinity ? b : { band: false, r: full - 1 }, side) });
      if (!past && full !== Infinity) (side > 0 ? right : left).push({ of: l.of, foot: l.foot, a: { band: false, r: Math.max(a.r, full) }, b });
    };
    const dx = new Map(), put = [];
    let turns = false;
    const add = (q, d, side) => {
      const m = q.c.memo[side];
      A.merge(m.contour, q.top, d);
      for (const l of side > 0 ? m.lanes : m.lanes.toReversed()) lane(l, q.top, side);
      dx.set(q.c, d);
      put.push({ s: q.s, e: q.e, d: side });
    };
    // A life that carries on from this one's last dot stands right below it,
    // and this one's result goes by on the side it came from.
    const own = k.reads && later(this.end(k), last) ? { of: k, foot: true, a: last.band ? { band: true, r: last.r + 1 } : { band: false, r: last.r + 1 }, b: this.end(k) } : null;
    const on = kids.findLast((q) => q.c.from === k.last && !q.c.light && !last.band && q.c.top !== BAND);
    if (on) { turns = true; add(on, 0, out); if (own) lane(own, 0, -out); }
    else if (own) {
      const b = full === Infinity || (!own.b.band && own.b.r < full) ? own.b : { band: false, r: full - 1 };
      if (own.a.band || own.a.r < full) { A.span(own.a, b, -LINE_HALF, LINE_HALF); placed.push({ of: k, foot: true, a: own.a, upright: true, xs: [], tail: 0, bs: [], open: true, b }); }
      if (later(own.b, b)) right.push({ ...own, a: own.a.band ? own.a : { band: false, r: Math.max(own.a.r, full) } });
    }
    for (const q of kids) {
      if (q === on) continue;
      const { c, e, away } = q, r = this.out(A, k, q, 1), l = this.out(A, k, q, -1);
      let cr = 0, cl = 0;
      for (const o of put) if (o.s < e && o.e > e) { if (o.d > 0) cr++; else cl++; }
      // A result for a life further up crosses nothing from the outside if
      // it leaves after this one's does, or from the inside if before.
      if (away) { turns = true; if ((e > gone ? out : -out) > 0) cl++; else cr++; }
      const w = middle(r) + cr * CROSS + middle(l) - cl * CROSS, side = w < -MIN_DX ? 1 : w > MIN_DX ? -1 : deal.get(c) > 0 ? 1 : -1;
      add(q, side > 0 ? r : l, side);
    }
    const head = !k.parent ? null : first.band ? (k.top !== BAND || first.r > 0 ? { band: true, r: first.r - 1 } : null) : first.r > 0 ? { band: false, r: first.r - 1 } : null;
    if (head && head.band && head.r < 0) { head.band = false; head.r = Infinity; }
    const heads = head ? [{ of: k, foot: false, a: k.top === BAND ? { band: true, r: 0 } : { band: false, r: 0 }, b: head }] : [];
    return { contour: A, dx, placed, lanes: [...heads, ...left.reverse(), ...right], turns };
  }

  // How far across a child of k sits on `side` of what is there already
  // (`A`): clear of it, and out as far as the rows its start and its result
  // go by, or as far as they need to run straight past those, if that is
  // nearer. A wide child stops where it would stick out more than SPARE past
  // what its line does. One that steps across is as near as it can be.
  out(A, k, { c, top, away }, side) {
    const C = c.memo[side].contour, steps = A.steps(C, top, side);
    if (steps) return steps;
    const near = A.clear(C, top, side);
    if (c.first.band) return near;
    let straight = 0, most = 0;
    // The rows from a line's far end at row a to the child's dot at row b.
    const by = (a, b) => {
      for (let r = Math.min(a, b) + 1; r < Math.max(a, b); r++) {
        const x = A.reach(r, side) + LANE_HALF;
        if (x > 0) { most = Math.max(most, x); straight = Math.max(straight, (x * (b - a)) / (r - a)); }
      }
    };
    by(top - 1, c.first.rank - k.top);
    if (c.reads && !away && !c.reads.band) by(c.reads.rank - k.top, c.last.rank - k.top);
    let wide = 0;
    for (let r = 0; r < C.K; r++) { wide = Math.max(wide, C.reach(r, side)); most = Math.max(most, A.reach(top + r, side) - LANE_HALF); }
    return side * Math.max(side * near, Math.min(straight, most, most + LANE_HALF + SPARE - wide));
  }

  // Each node's x: its block's on its row (`x`), which is its parent's there
  // plus its offset; roots side by side, packed.
  place() {
    const F = new Contour(), at = new Map();
    let top = Infinity;
    for (const k of this.roots) if (k.top !== BAND) top = Math.min(top, k.top);
    for (const [i, k] of this.roots.entries()) {
      const C = k.memo[1].contour, s = k.top === BAND ? 0 : k.top - top;
      const d = i === 0 ? 0 : F.clear(C, s, 1);
      F.merge(C, s, d);
      at.set(k, d);
    }
    for (const k of this.list) { k.head = []; k.foot = []; }
    const walk = (k, x, out) => {
      const m = k.memo[out];
      for (const l of m.placed) (l.foot ? l.of.foot : l.of.head).push({ x, from: l.a.band ? this.Pp + 1 + l.a.r : k.top + l.a.r, past: k.top === BAND ? 0 : this.Pp + 1, l });
      for (const v of k.own) v.x = x(v.row);
      k.x = x;
      for (const c of k.kids) {
        const d = m.dx.get(c), side = Math.sign(middle(d)) || out, { top } = c, band = this.Pp + 1;
        const by = typeof d === "number" ? () => d : (row) => (row < band ? d.past[row - top] : d.band[row - band]) ?? d.tail;
        walk(c, (row) => x(row) + by(row), side);
      }
    };
    for (const k of this.roots) walk(k, () => at.get(k), 1);
  }

  // The layout: each node's centre, y from the top row, and its name's side,
  // `y0` the present row's y, and each edge's line (`Lines`). `stats.lines` is its ms, and
  // `stats.routed` how many lines it routed again.
  laid() {
    const t0 = performance.now(), l = this.lines.lay(this.order, this.present);
    Object.assign(this.stats ?? (this.stats = {}), { lines: performance.now() - t0, routed: l.routed });
    return { misplaced: this.misplaced, ...l };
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
// A line that goes by other blocks takes LANE_HALF either side.
const LANE_HALF = 4;
const CROSS = 16, SPARE = 10;
// What a step across is worth (`Contour.steps`). The rows past a block's
// last count as TAIL_ROWS, and each of the band's as BAND_ROWS.
const BEND = 40, BEND_AREA = 3500, WAIST = 30, BEND_ROWS = 6, TAIL_ROWS = 6, BAND_ROWS = 4;
// How far out a block sits: its offset, or its steps' middle.
const middle = (d) => (typeof d === "number" ? d : d.mid);
function sameBlock(a, b) {
  return sameContour(a.contour, b.contour) && a.lanes.length === b.lanes.length && a.lanes.every((l, i) => { const m = b.lanes[i]; return l.of === m.of && l.foot === m.foot && l.a.band === m.a.band && l.a.r === m.a.r && l.b.band === m.b.band && l.b.r === m.b.r; });
}

// The lowest dot that reads a life's result, of the lives above it.
function lowest(k) {
  let low = null;
  for (const v of k.last.kids) {
    if (v.life === k || (low && v.row <= low.row)) continue;
    let p = k.parent;
    while (p && p !== v.life) p = p.parent;
    if (p) low = v;
  }
  return low;
}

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
  // How far row r of the past reaches on `side`.
  reach(r, side) { return side > 0 ? (r < this.K ? this.R[r] : this.tR) : -(r < this.K ? this.L[r] : this.tL); }
  get open() { return this.tR > -Infinity || this.bL.length > 0; }
  // A line from slot a to slot b, on each row just past what is on its
  // `side`: its x from row a on (`xs`), below the rows filled (`tail`), and
  // on the band's rows (`bs`, from a's if it is in the band).
  lane(a, b, side) {
    const xs = [], bs = [], H = LANE_HALF;
    let x = 0, tail = 0;
    const at = (lo, hi) => { const e = side > 0 ? hi : lo; if (Number.isFinite(e)) x = e + side * H; return x; };
    if (!a.band) {
      const on = b.band || b.r === Infinity, z = on ? Math.max(this.K, a.r) : b.r + 1;
      this.grow(z);
      for (let r = a.r; r < z; r++) { xs.push(at(this.L[r], this.R[r])); this.past(r, x - H, x + H); }
      if (on) { tail = at(this.tL, this.tR); this.tail(z, x - H, x + H); }
    }
    if (b.band) for (let r = a.band ? a.r : 0; r <= b.r; r++) { bs.push(at(this.bL[r] ?? Infinity, this.bR[r] ?? -Infinity)); this.band(r, x - H, x + H); }
    return { a, xs, tail, bs, open: b.band || b.r === Infinity };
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
  // C's offset on each row, where it is worth stepping across on the way
  // down, or null where it isn't: `past` by its past rows, `tail` past
  // them, `band` by the band's rows, and `mid`, how far out it sits (half
  // its mean, half its most). Between steps it stands against what is there,
  // never part of the way. A step is worth it where it is BEND or more, and
  // the width it saves, over the rows it saves it on, is more than the
  // step's price: BEND_AREA for each WAIST of C's width where it steps, twice
  // that where the step beside it goes the other way, since a line that swings
  // out and back looks worse than one that steps once. So it steps where C is
  // thin, on the side of the step with room to.
  steps(C, s, side) {
    const { open } = C, K = open ? Math.max(C.K, this.K - s) : C.K;
    if (K + C.bL.length < BEND_ROWS) return null;
    // Each row: how far out C must sit, how many rows it counts as, and how
    // wide C is there.
    const need = [], w = [], wide = [];
    const row = (lo, hi, l, h, n) => { need.push(Math.max(MIN_DX, side > 0 ? hi - l : h - lo)); w.push(n); wide.push(Math.max(0, h - l)); };
    for (let i = 0; i < K; i++) row(this.L[i + s] ?? this.tL, this.R[i + s] ?? this.tR, C.L[i] ?? C.tL, C.R[i] ?? C.tR, 1);
    if (open) row(this.tL, this.tR, C.tL, C.tR, TAIL_ROWS);
    for (let b = 0; b < C.bL.length; b++) row(this.bL[b] ?? Infinity, this.bR[b] ?? -Infinity, C.bL[b], C.bR[b], BAND_ROWS);
    // The runs of rows at one offset, each with what its step from the run
    // above is worth (`gain`), and the row that starts it (`at`).
    const runs = [];
    for (let i = 0; i < need.length; i++) {
      const p = runs.at(-1);
      if (p?.d === need[i]) { p.w += w[i]; p.to++; } else runs.push({ d: need[i], w: w[i], from: i, to: i + 1, gain: 0, at: i });
    }
    const price = (j) => {
      if (j < 1 || j >= runs.length) return;
      const p = runs[j - 1], q = runs[j], m = Math.abs(p.d - q.d), down = p.d < q.d, low = down ? p : q;
      let least = Infinity;
      for (let t = 0, area = 0; t < low.to - low.from; t++) {
        const at = down ? q.from - t : q.from + t, z = area + (BEND_AREA * Math.max(wide[at - 1], wide[at])) / WAIST;
        if (z < least) { least = z; q.at = at; }
        area += m * w[down ? at - 1 : at];
      }
      const r = runs[j - 2], n = runs[j + 1];
      const swings = (r && r.d < p.d !== down) || (n && q.d < n.d !== down);
      q.gain = m * low.w - (m < BEND ? 1e9 : swings ? 2 * least : least);
    };
    for (let j = 1; j < runs.length; j++) price(j);
    // The step worth least goes, until each is worth its price.
    while (runs.length > 1) {
      let j = 1;
      for (let i = 2; i < runs.length; i++) if (runs[i].gain < runs[j].gain) j = i;
      if (runs[j].gain >= 0) break;
      const [q] = runs.splice(j, 1), p = runs[j - 1];
      p.d = Math.max(p.d, q.d); p.w += q.w; p.to = q.to;
      for (let i = j - 2; i <= j + 1; i++) price(i);
    }
    if (runs.length < 2) return null;
    const all = [];
    let area = 0, rows = 0, most = 0;
    for (const [j, p] of runs.entries()) {
      for (const to = runs[j + 1]?.at ?? need.length; all.length < to;) all.push(side * p.d);
      area += p.d * p.w; rows += p.w; most = Math.max(most, p.d);
    }
    return { past: all.slice(0, K), tail: all[open ? K : K - 1], band: all.slice(open ? K + 1 : K), mid: (side * (area / rows + most)) / 2 };
  }
  // C added, its past rows starting s rows below this one's, dx across:
  // one offset, or its steps.
  merge(C, s, dx) {
    if (typeof dx !== "number") {
      for (let i = 0; i < dx.past.length; i++) this.past(i + s, (C.L[i] ?? C.tL) + dx.past[i], (C.R[i] ?? C.tR) + dx.past[i]);
      if (C.tR > -Infinity) this.tail(s + dx.past.length, C.tL + dx.tail, C.tR + dx.tail);
      for (let b = 0; b < C.bL.length; b++) this.band(b, C.bL[b] + dx.band[b], C.bR[b] + dx.band[b]);
      return;
    }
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
// An edge's line is a function of its ends' places and shapes, the rows it
// crosses and its ports; its ports, of the lines that share its ends'
// slices; and its gaps, of the lines that cross it. `Lines` keeps each and
// makes it again only when what it is a function of changed, so a layout
// costs what changed: one that moved a line moves its crossings, and
// nothing else. Whatever depends on an order (a port's ties, a crossing
// found twice, the gaps of a line) takes the
// edges' order or their names, never the order lines were made in, so a
// kept layout is the same as a fresh one, byte for byte.
//
// A line: its edge (`key`, `v` below, `d` above, `kind`), what it is a
// function of besides its ends' places and shapes (the dots' `at` and
// `dot`): its kind as last laid (`was`), whose line it is (`own`), its
// width (`w`), and the x and y of each row it crosses (`sk`); its ports
// (`a`, `b`), its points (`P`, x and y in turn) and widths (`W`), their
// `box` and how far they bend (`bends`), its crossings by the line they are
// with (`cross`), its `gaps`, and the edge as laid out (`out`).
class Lines {
  constructor() {
    this.E = [];
    this.epoch = 0;
    this.boxes = new Float64Array(0); // each of `E`'s, 4 numbers a line, so finding who is near one reads one array
  }

  lay(order, present) {
    const epoch = ++this.epoch, E = [];
    for (const v of order) {
      for (const d of v.deps) {
        let e = v.lines.get(d.id);
        if (!e || e.d !== d) v.lines.set(d.id, (e = { key: `${v.id}>${d.id}`, port: `${d.id}>${v.id}`, v, d, sk: new Float64Array(0), way: null, cross: new Map(), gaps: [], out: null, kind: "", top: 0, foot: 0, a: null, b: null, own: null, w: 0, was: "", moved: true, P: null, W: null, box: null, bends: null, i: 0, epoch: 0, crossed: false }));
        e.epoch = epoch; e.i = E.length;
        E.push(e);
      }
    }
    // Lines whose gaps are found again.
    const regap = new Set();
    for (const e of this.E) if (e.epoch !== epoch) this.drop(e, regap);
    this.E = E;
    kinds(E);
    // The lines' ways need the rows' y, and the rows' y the ways, to keep
    // lines steep: twice round is enough.
    let ys = ruler(order, E, false);
    taut(order, E, ys);
    ys = ruler(order, E, true);
    // Which dots moved or changed shape, and their slices emptied.
    for (const v of order) {
      const n = v.n;
      v.y = ys[v.row];
      const was = v.dot;
      v.moved = v.at?.x !== v.x || v.at.y !== v.y || was.r !== n.r || was.big !== n.big || was.top !== n.top || was.foot !== n.foot;
      if (v.moved) { v.at = { x: v.x, y: v.y, name: 0 }; v.dot = { r: n.r, big: n.big, top: n.top, foot: n.foot }; }
      for (const S of v.slices) S.n = S.l = 0, S.same = true;
    }
    taut(order, E, ys);
    // What each line is a function of, and its ends in its dots' slices.
    for (const e of E) {
      const { v, d } = e, n = v.row - d.row;
      // Whose line it is, by a name: a result's is the life that finished;
      // a line out of a dot into another life's is its own.
      const own = e.kind === "port" ? e.port : (e.kind === "fade" ? d : v).n.life, w = (e.kind === "fade" ? d : v).life.light ? TOOL : LIFE;
      e.moved = !e.out || v.moved || d.moved || e.own !== own || e.w !== w || e.was !== e.kind;
      e.own = own; e.w = w; e.was = e.kind;
      if (e.sk.length !== 2 * Math.max(0, n - 1)) { e.sk = new Float64Array(2 * Math.max(0, n - 1)); e.moved = true; }
      for (let r = d.row + 1, i = 0; r < v.row; r++, i += 2) {
        const x = e.way.length ? e.way[i / 2] : v.x;
        if (e.sk[i] !== x || e.sk[i + 1] !== ys[r]) { e.sk[i] = x; e.sk[i + 1] = ys[r]; e.moved = true; }
      }
      const below = e.sk.length ? e.sk[0] : v.x, above = e.sk.length ? e.sk[e.sk.length - 2] : d.x;
      end(d.slices[0], e, e.top, below);
      end(v.slices[1], e, e.foot, above);
      if (e.top) e.a = null;
      if (e.foot) e.b = null;
    }
    for (const v of order) for (const side of [1, -1]) ports(v, side);
    let routed = 0;
    const moved = E.filter((e) => e.moved);
    for (const e of moved) {
      for (const [f, cs] of e.cross) { f.cross.delete(e); for (const c of cs) regap.add(c.under); }
      e.cross.clear();
      regap.add(e);
    }
    for (const e of moved) { route(e); routed++; }
    if (this.boxes.length !== 4 * E.length) this.boxes = new Float64Array(4 * E.length);
    for (const e of E) this.boxes.set(e.box, 4 * e.i);
    for (const e of moved) { this.crossings(e, regap); e.crossed = true; }
    for (const e of moved) e.crossed = false;
    for (const e of regap) if (e.epoch === epoch) gaps(e);
    for (const e of E) {
      const o = e.out;
      if (!o || o.P !== e.P || o.W !== e.W || o.gaps !== e.gaps || o.kind !== e.kind) e.out = { key: e.key, from: e.v.id, to: e.d.id, kind: e.kind, P: e.P, W: e.W, gaps: e.gaps };
    }
    this.names(order);
    return { y0: ys[Math.max(0, present)] ?? 0, at: new Map(order.map((v) => [v.id, v.at])), edges: E.map((e) => e.out), routed };
  }

  // The side each name goes: right of its dot, else left, where it is further
  // from every other dot than its own, overlaps no other name, and either keeps clear of every line
  // or lies over lines that only pass through (`plain`), which then run on
  // beneath it; else none. The clear places go first. Rows stand further
  // apart than a name is tall, so only a row's own dots and names, and the
  // lines through it, are ever in the way. A row's names choose in turn: those
  // Max hasn't seen, then those of more tasks, then the latest to end.
  names(order) {
    const rows = new Map();
    for (const v of order) {
      if (v.n.name > 0) { if (!rows.has(v.row)) rows.set(v.row, { dots: [], edges: [] }); }
      else if (v.at.name) v.at = { x: v.x, y: v.y, name: 0 };
    }
    for (const v of order) rows.get(v.row)?.dots.push(v);
    for (const e of this.E) for (let r = e.d.row; r <= e.v.row; r++) rows.get(r)?.edges.push(e);
    for (const { dots: R, edges } of rows.values()) {
      const named = R.filter((v) => v.n.name > 0).sort((a, b) => Number(b.n.unseen) - Number(a.n.unseen) || b.n.tasks - a.n.tasks || b.n.time[1] - a.n.time[1] || a.i - b.i);
      const sides = new Map(), taken = R.map((v) => ({ of: v, x0: v.x - v.n.lo - NAME_APART, x1: v.x + v.n.hi + NAME_APART })), lines = through(edges, R[0].y - NAME_HALF, R[0].y + NAME_HALF);
      for (const over of [false, true])
        for (const v of named)
          for (const side of [1, -1]) {
            if (sides.has(v)) break;
            const [x0, x1] = beside(v.x, v.n.name, side);
            if (taken.some((t) => t.of !== v && t.x0 < x1 && x0 < t.x1)) continue;
            const met = lines.filter((l) => l.x1 > x0 - NAME_CLEAR && l.x0 < x1 + NAME_CLEAR);
            if (met.length && !(over && plain(met, v))) continue;
            sides.set(v, side);
            taken.push({ of: v, x0, x1 });
          }
      for (const v of named) { const side = sides.get(v) ?? 0; if (v.at.name !== side) v.at = { x: v.x, y: v.y, name: side }; }
    }
  }
  // A line gone: its crossings undone.
  drop(e, regap) {
    for (const [f, cs] of e.cross) { f.cross.delete(e); for (const c of cs) regap.add(c.under); }
    if (e.v.lines.get(e.d.id) === e) e.v.lines.delete(e.d.id);
  }

  // Every place line e crosses a line of another life, away from a node
  // both end at: the more upright one goes over, the other under; with a
  // line also moved, once. Each as { over, under, at, seg, angle }: `seg`
  // the over line's segment there, ending at P[seg], `angle` between the
  // two there, from 0 to a right angle; only those at STEEP or more are
  // kept, the ones with gaps. A pair's segments are taken in order, the
  // line first by name first, so of two crossings 4 px apart (where a
  // line's segments meet) the same one is kept however it was found.
  crossings(e, regap) {
    const { E, boxes: B } = this, [x0, y0, x1, y1] = e.box;
    for (let i = 0; i < E.length; i++) {
      if (x1 < B[4 * i] || B[4 * i + 2] < x0 || y1 < B[4 * i + 1] || B[4 * i + 3] < y0) continue;
      const f = E[i];
      if (f.crossed || f.own === e.own) continue;
      const [ea, eb] = e.key < f.key ? [e, f] : [f, e], PA = ea.P, PB = eb.P, pairs = meet(ea, eb);
      const near = [], cs = [];
      for (let p = 0; p < pairs.length; p += 2) {
        const A = pairs[p], B = pairs[p + 1];
        const px = PA[2 * A - 2], py = PA[2 * A - 1], qx = PA[2 * A], qy = PA[2 * A + 1];
        const rx = PB[2 * B - 2], ry = PB[2 * B - 1], sx = PB[2 * B], sy = PB[2 * B + 1];
        const d = (qx - px) * (sy - ry) - (qy - py) * (sx - rx);
        if (!d) continue;
        const t = ((rx - px) * (sy - ry) - (ry - py) * (sx - rx)) / d, u = ((rx - px) * (qy - py) - (ry - py) * (qx - px)) / d;
        if (!(t >= 0 && t <= 1 && u >= 0 && u <= 1)) continue;
        const x = px + t * (qx - px), y = py + t * (qy - py);
        if ((ea.v === eb.v || ea.v === eb.d) && apex(ea.v, x, y)) continue;
        if ((ea.d === eb.v || ea.d === eb.d) && apex(ea.d, x, y)) continue;
        const kx = Math.round(x / 4), ky = Math.round(y / 4);
        let again = false;
        for (let k = 0; k < near.length; k += 2) if (near[k] === kx && near[k + 1] === ky) again = true;
        if (again) continue;
        near.push(kx, ky);
        const ux = qx - px, uy = qy - py, vx = sx - rx, vy = sy - ry;
        const ang = Math.atan2(Math.abs(ux * vy - uy * vx), Math.abs(ux * vx + uy * vy));
        if (ang < STEEP) continue;
        const first = Math.abs(ux / (uy || 1e-9)) <= Math.abs(vx / (vy || 1e-9));
        cs.push({ over: first ? ea : eb, under: first ? eb : ea, at: [x, y], seg: first ? A : B, angle: ang });
      }
      if (!cs.length) continue;
      e.cross.set(f, cs); f.cross.set(e, cs);
      for (const c of cs) regap.add(c.under);
    }
  }
}
// A name `w` wide on `side` of a dot at `x`: from NAME_AT px off the dot's
// centre (`map.css` puts it there), NAME_HALF px above and below it, and
// NAME_APART from what other dots reach.
export const NAME_AT = 9;
const NAME_HALF = 6, NAME_CLEAR = 2.5, NAME_APART = 8;
const beside = (x, w, side) => (side > 0 ? [x + NAME_AT, x + NAME_AT + w] : [x - NAME_AT - w, x - NAME_AT]);
// Each edge's line between two heights, left to right: how far it reaches
// across there (`x0` to `x1`), and where it comes in and goes out (`top`,
// `foot`), each null where it ends between them. A line's points run down.
function through(edges, y0, y1) {
  const out = [];
  for (const e of edges) {
    const P = e.P, l = { e, x0: Infinity, x1: -Infinity, top: null, foot: null };
    for (let j = 2; j < P.length && P[j - 1] <= y1; j += 2) {
      const ax = P[j - 2], ay = P[j - 1], bx = P[j], by = P[j + 1];
      if (by < y0) continue;
      const at = (y) => (ay === by ? ax : ax + ((bx - ax) * (y - ay)) / (by - ay)), p = at(Math.max(y0, ay)), q = ay === by ? bx : at(Math.min(y1, by));
      l.x0 = Math.min(l.x0, p, q); l.x1 = Math.max(l.x1, p, q);
      if (ay <= y0) l.top = p;
      if (by >= y1) l.foot = q;
    }
    if (l.x1 >= l.x0) out.push(l);
  }
  return out.sort((a, b) => a.top - b.top || a.e.i - b.e.i);
}
// Whether v's name may lie over these lines (`through`, left to right):
// each only passes through, none its own dot's, no flatter than 45 degrees,
// and no two meet there, so nothing is hidden but a stretch of plain line.
const plain = (lines, v) => lines.every(({ e, top, foot }, i) => {
  const p = lines[i - 1];
  return top !== null && foot !== null && e.v !== v && e.d !== v && Math.abs(top - foot) <= 2 * NAME_HALF && (!p || (top - p.top > NAME_CLEAR && foot - p.foot > NAME_CLEAR));
});
// Whether a crossing at x, y is too near a node both its lines end at.
const apex = (n, x, y) => Math.hypot(x - n.x, y - n.y) < (n.n.big ? 24 : n.n.r + 10);

// Rows' y from the top: each row as tall as its tallest node plus 17, and
// apart enough that no line between two rows runs flatter than FLAT. A
// line out of its own life's runs straight, each gap it crosses taking an
// equal share of its change of column, or its own once its way is known
// (`ways`); a life's own line is upright.
function ruler(order, E, ways) {
  let rows = 1;
  for (const v of order) rows = Math.max(rows, v.row + 1);
  const tall = new Float64Array(rows), wide = new Float64Array(rows), ys = new Float64Array(rows);
  for (const v of order) tall[v.row] = Math.max(tall[v.row], v.n.along);
  for (const e of E) {
    if (e.kind === "life" && e.v.x === e.d.x) continue;
    const { v, d } = e, n = v.row - d.row;
    let px = d.x;
    for (let r = d.row + 1; r <= v.row; r++) {
      const X = r < v.row ? ways ? e.way[r - d.row - 1] : d.x + ((v.x - d.x) * (r - d.row)) / n : v.x;
      wide[r - 1] = Math.max(wide[r - 1], Math.abs(X - px));
      px = X;
    }
  }
  for (let r = 1; r < rows; r++) ys[r] = ys[r - 1] + Math.max(tall[r - 1] / 2 + tall[r] / 2 + 17, wide[r - 1] / Math.tan(FLAT));
  return ys;
}

// Each line's way: its x on each row it crosses, straight from end to end
// but where a dot or a life's line is in the way, which it goes round as a
// string pulled tight would. On each row the lines stand in their lanes'
// order (a line with none, where it would run straight) between the dots
// and lives' lines there, up to APART from each other across the line (at
// most SLANT times that along the row), so slanted ones don't bunch. Each
// keeps to its gap, whatever the others do in theirs, so each is found
// alone and in one pass, and no two change order.
function taut(order, E, ys) {
  const rows = [];
  for (let r = 0; r < ys.length; r++) rows.push([]);
  for (const v of order) rows[v.row].push({ x: v.x, lo: v.x - v.n.lo - 1, hi: v.x + v.n.hi + 1, e: null, i: 0 });
  for (const e of E) {
    const { v, d } = e, n = v.row - d.row - 1;
    if (n < 1) { e.way = NO_WAY; continue; }
    if (e.kind === "life" && v.x === d.x) { e.way = NO_WAY; for (let r = d.row + 1; r < v.row; r++) rows[r].push({ x: v.x, lo: v.x - 1, hi: v.x + 1, e: null, i: 0 }); continue; }
    const h = ys[v.row] - ys[d.row];
    e.apart = APART * Math.min(SLANT, Math.hypot(v.x - d.x, h) / h);
    e.way = new Float64Array(n); e.lo = new Float64Array(n); e.hi = new Float64Array(n);
    const kept = v.life.from === d && v.life.first === v ? v.life.head : d.life.last === d && d.life.reads === v ? d.life.foot : null;
    for (let r = d.row + 1; r < v.row; r++) e.way[r - d.row - 1] = e.kind === "life" ? v.life.x(r) : d.x + ((v.x - d.x) * (ys[r] - ys[d.row])) / (ys[v.row] - ys[d.row]);
    for (const { x, from, past, l } of kept ?? []) {
      for (let r = Math.max(from, d.row + 1); r < v.row; r++) {
        const i = r - from, q = l.upright ? 0 : l.a.band || r >= past ? l.bs[l.a.band ? i : r - past] : l.xs[i] ?? l.tail;
        if (l.upright && !l.b.band && r - from + l.a.r > l.b.r) break;
        if (q === undefined || (!l.a.band && r < past && i >= l.xs.length && !l.open)) break;
        e.way[r - d.row - 1] = x(r) + q;
      }
    }
    for (let r = d.row + 1; r < v.row; r++) rows[r].push({ x: e.way[r - d.row - 1], lo: 0, hi: 0, e, i: r - d.row - 1 });
  }
  for (const R of rows) R.sort((a, b) => a.x - b.x);
  const gaps = () => {
    for (const R of rows) {
      for (let i = 0, left = -Infinity; i < R.length; i++) {
        if (!R[i].e) { left = Math.max(left, R[i].hi); continue; }
        let j = i;
        while (j < R.length && R[j].e) j++;
        const right = j < R.length ? R[j].lo : Infinity, last = R[j - 1].e.apart;
        let sum = last;
        for (let m = i; m < j; m++) sum += R[m].e.apart;
        const f = Math.min(1, Math.max(0, right - left) / sum);
        for (let m = i, at = 0; m < j; m++) { const q = R[m]; at += q.e.apart; q.e.lo[q.i] = left + f * at; q.e.hi[q.i] = right - f * (sum - at); }
        i = j - 1;
      }
    }
  };
  gaps();
  // A life that steps across is pulled tight first, and the others keep
  // clear of it as of any life's.
  const bent = new Set(E.filter((e) => e.kind === "life" && e.way.length));
  if (bent.size) {
    for (const e of bent) pull(e, ys);
    for (const R of rows) for (const q of R) if (q.e && bent.has(q.e)) { const x = q.e.way[q.i]; q.lo = x - 1; q.hi = x + 1; q.e = null; }
    gaps();
  }
  for (const e of E) if (e.way.length && !bent.has(e)) pull(e, ys);
}
const NO_WAY = new Float64Array(0), APART = 2 * LANE_HALF, SLANT = 2;
// The shortest way from a line's upper dot to its lower through its gaps:
// from each corner on to the furthest row in sight, turning at the gap's
// edge that closed the view.
function pull(e, ys) {
  const { v, d, way, lo, hi } = e, n = way.length, y0 = d.row + 1;
  let x = d.x, y = ys[d.row], from = 0;
  while (from <= n) {
    let a = -Infinity, b = Infinity, ai = -1, bi = -1, turn = -1, tx = 0;
    for (let i = from; i <= n; i++) {
      const h = ys[y0 + i] - y, l = i < n ? lo[i] : v.x, r = i < n ? hi[i] : v.x;
      const sl = (l - x) / h, sr = (r - x) / h;
      if (sl > b) { turn = bi; tx = hi[bi]; break; }
      if (sr < a) { turn = ai; tx = lo[ai]; break; }
      if (sl >= a) { a = sl; ai = i; }
      if (sr <= b) { b = sr; bi = i; }
    }
    const to = turn < 0 ? n : turn, X = turn < 0 ? v.x : tx, h = ys[y0 + to] - y;
    for (let i = from; i < Math.min(n, to + 1); i++) way[i] = x + ((X - x) * (ys[y0 + i] - y)) / h;
    if (turn < 0) return;
    x = tx; y = ys[y0 + turn]; from = turn + 1;
  }
}

// Where a ray from node v's middle, along unit u, leaves it, plus gap.
function edge(v, u, gap) {
  const n = v.n;
  const t = n.big ? 1 / Math.hypot(u[0] / BIG_HALF, u[1] / (u[1] < 0 ? n.top : n.foot)) : n.r;
  return [v.x + u[0] * (t + gap), v.y + u[1] * (t + gap)];
}
// A dot's slice, its bottom or its top: the ends of lines that take a port
// there (`es`, the first `n` of them) and the next point along each (`xs`),
// written over the last layout's, `same` while they match it; and its
// middle `x`, set by the most own end there (`l`, a line's `top` or `foot`,
// the first on a tie) from the next point along it, and the last `mid`.
const slice = () => ({ es: [], xs: [], n: 0, same: true, l: 0, x: 0, mid: NaN });
function end(S, e, l, next) {
  if (!l) {
    if (S.es[S.n] !== e || S.xs[S.n] !== next) { S.same = false; S.es[S.n] = e; S.xs[S.n] = next; }
    S.n++;
  } else if (l > S.l) { S.l = l; S.x = next; }
}
// Each end not its dot's own gets a port, `a` on its upper dot's bottom or
// `b` on its lower dot's top: `p` where it leaves or arrives, `k` the slope
// (dx/dy) it does so at. Each line goes to the side its next point lies
// on, from the dot's own line's next point if it has one, or else from the
// dot; each side's lines in the order of those points, nearest the middle
// innermost, one step apart, the same step both sides. A slice's ports are
// made again only when its dot, its middle or its ends changed, and a line
// whose port moved is routed again.
function ports(v, side) {
  const S = v.slices[side > 0 ? 0 : 1], mid = S.l ? S.x : v.x;
  const same = !v.moved && mid === S.mid && S.same && S.es.length === S.n;
  S.mid = mid;
  if (S.es.length !== S.n) S.es.length = S.xs.length = S.n;
  if (same || !S.n) return;
  const h = S.es.map((e, i) => ({ e, next: S.xs[i] }));
  const halves = [-1, 1].map((s) => h.filter((p) => (p.next < mid ? -1 : 1) === s).sort((a, b) => s * (a.next - b.next)));
  const step = Math.min(STEP, WIDE / Math.max(...halves.map((h) => h.length)));
  halves.forEach((h, j) => h.forEach(({ e }, i) => {
    const s = j ? 1 : -1, g = step * (i + 1), at = side > 0 ? "a" : "b", was = e[at];
    const p = { p: edge(v, [s * Math.sin(g), side * Math.cos(g)], NGAP), k: s * side * Math.tan(g * LEAN) };
    if (!was || was.p[0] !== p.p[0] || was.p[1] !== p.p[1] || was.k !== p.k) { e[at] = p; e.moved = true; }
  }));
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
// An edge's points, and its widths if it tapers or is a tool's, and its
// box. A line runs from its upper end through its hidden points (one on
// each row it crosses) to its lower end, which keep lines side by side
// apart. Its x is a smooth function of its y through those points that
// never swings past them (monotone cubic, Fritsch-Butland). It leaves and
// arrives at its ports' slopes.
function route(e) {
  const { v, d, sk } = e, n = sk.length / 2 + 2, p = new Float64Array(2 * n);
  const a = e.a ? e.a.p : edge(d, [0, 1], TUCK), b = e.b ? e.b.p : edge(v, [0, -1], TUCK);
  p[0] = a[0]; p[1] = a[1]; p.set(sk, 2); p[2 * n - 2] = b[0]; p[2 * n - 1] = b[1];
  const P = (e.P = curve(p, e.a?.k ?? 0, e.b?.k ?? 0)), m = P.length / 2;
  e.box = box(P, LIFE);
  e.bends = bends(P);
  const w = e.w;
  if (e.kind === "branch" || ((e.kind === "life" || (e.kind === "grow" && v.n.fork)) && w === LIFE)) { e.W = null; return; }
  if (e.kind === "life") { e.W = new Float64Array(m).fill(w); return; }
  const W = (e.W = new Float64Array(m));
  for (let i = 1; i < m; i++) W[i] = W[i - 1] + Math.hypot(P[2 * i] - P[2 * i - 2], P[2 * i + 1] - P[2 * i - 1]);
  const Lt = W[m - 1] || 1, grow = e.kind === "grow";
  for (let i = 0; i < m; i++) W[i] = grow ? taper(W[i], Lt, w) : taper(Lt - W[i], Lt, w);
}
// x of y through points p, top down, leaving at slope k0 and arriving at
// k1, sampled each 6 px or so; a straight stretch stays two points. Inside,
// each point's slope is 0 where the line turns back and otherwise a
// weighted harmonic mean of its two stretches' (Fritsch-Butland), so it
// never overshoots; an end's slope is its port's, but at most three times
// its stretch's where they lean the same way.
function curve(p, k0, k1) {
  const n = p.length / 2 - 1, h = new Float64Array(n), m = new Float64Array(n), t = new Float64Array(n + 1), S = new Int32Array(n);
  for (let i = 0; i < n; i++) { h[i] = Math.max(p[2 * i + 3] - p[2 * i + 1], 1e-6); m[i] = (p[2 * i + 2] - p[2 * i]) / h[i]; }
  const end = (k, s) => (k * s > 0 && Math.abs(k) > 3 * Math.abs(s) ? 3 * s : k);
  for (let i = 0; i <= n; i++) {
    if (i === 0) t[i] = end(k0, m[0]);
    else if (i === n) t[i] = end(k1, m[n - 1]);
    else { const a = m[i - 1], b = m[i]; t[i] = a * b <= 0 ? 0 : (3 * (h[i - 1] + h[i])) / ((2 * h[i] + h[i - 1]) / a + (h[i] + 2 * h[i - 1]) / b); }
  }
  let points = 1;
  for (let i = 0; i < n; i++) {
    S[i] = Math.abs(t[i] - m[i]) + Math.abs(t[i + 1] - m[i]) < 1e-9 ? 1 : Math.max(2, Math.ceil(Math.hypot(p[2 * i + 2] - p[2 * i], p[2 * i + 3] - p[2 * i + 1]) / 6));
    points += S[i];
  }
  const P = new Float64Array(2 * points);
  P[0] = p[0]; P[1] = p[1];
  for (let i = 0, k = 2; i < n; i++) {
    const x0 = p[2 * i], y0 = p[2 * i + 1], x1 = p[2 * i + 2], y1 = p[2 * i + 3];
    for (let j = 1; j <= S[i]; j++, k += 2) {
      const s = j / S[i], s2 = s * s, s3 = s2 * s;
      P[k] = (2 * s3 - 3 * s2 + 1) * x0 + (s3 - 2 * s2 + s) * h[i] * t[i] + (3 * s2 - 2 * s3) * x1 + (s3 - s2) * h[i] * t[i + 1];
      P[k + 1] = y0 + (y1 - y0) * s;
    }
  }
  return P;
}

// ─── Crossings ─────────────────────────────────────────────────────────────
// How far a line strays sideways from the straight one between its ends:
// all of its segments, then each half of them, each half of those, and so on,
// the halves of the `k`th at 2k and 2k + 1.
function bends(P) {
  const n = P.length / 2 - 1, out = new Float64Array(2 ** (Math.ceil(Math.log2(n)) + 1));
  const bend = (k, i, j) => {
    if (j - i < 2) return;
    const x = P[2 * i], y = P[2 * i + 1], a = (P[2 * j] - x) / (P[2 * j + 1] - y), mid = (i + j) >> 1;
    let most = 0;
    for (let m = i + 1; m < j; m++) most = Math.max(most, Math.abs(P[2 * m] - x - a * (P[2 * m + 1] - y)));
    out[k] = most;
    bend(2 * k, i, mid); bend(2 * k + 1, mid, j);
  };
  bend(1, 0, n);
  return out;
}
// The segments of lines e and f that may cross, a pair of numbers each,
// down both lines: a segment is known by the point it ends at. A line runs
// down all the way, so where the straight lines between the ends of two
// stretches stay further apart than both stretches stray from them, the
// stretches don't meet. Those that might are halved, the taller one first.
// So lines side by side cost a look or two, however long they run.
function meet(e, f) {
  const P = e.P, Q = f.P, E = e.bends, F = f.bends, out = [];
  const look = (k, i, j, l, m, n) => {
    const py = P[2 * i + 1], qy = Q[2 * m + 1], ph = P[2 * j + 1] - py, qh = Q[2 * n + 1] - qy;
    const top = Math.max(py, qy), foot = Math.min(py + ph, qy + qh);
    if (top > foot) return;
    const px = P[2 * i], qx = Q[2 * m], a = (P[2 * j] - px) / ph, b = (Q[2 * n] - qx) / qh;
    const s = px + a * (top - py) - qx - b * (top - qy), t = px + a * (foot - py) - qx - b * (foot - qy), r = E[k] + F[l] + 1e-6;
    if ((s > r && t > r) || (s < -r && t < -r)) return;
    if (j - i === 1 && n - m === 1) { out.push(j, n); return; }
    if (n - m === 1 || (j - i > 1 && ph > qh)) { const mid = (i + j) >> 1; look(2 * k, i, mid, l, m, n); look(2 * k + 1, mid, j, l, m, n); }
    else { const mid = (m + n) >> 1; look(k, i, j, 2 * l, m, mid); look(k, i, j, 2 * l + 1, mid, n); }
  };
  look(1, 0, P.length / 2 - 1, 1, 0, Q.length / 2 - 1);
  return out;
}

// A line's gaps: for each crossing it is under, the over line near there
// (`near`), named; by the over line's name, then along the pair.
function gaps(e) {
  const under = [];
  for (const [f, cs] of e.cross) for (const c of cs) if (c.under === e) under.push([f, c]);
  if (!under.length && !e.gaps.length) return;
  under.sort((p, q) => (p[0].key < q[0].key ? -1 : p[0].key > q[0].key ? 1 : 0));
  e.gaps = under.map(([f, c]) => ({ over: f.key, ...near(f, c) }));
}
// The over line of a crossing near where it crosses, as { P, W }: SPAN
// along it each way. The line under it is drawn without that band, GAP
// wider than it each side (`outlines`), so the gap follows both lines. Two lines LIFE wide clear each other's gap once LIFE + GAP
// apart, within (LIFE + GAP) / sin(STEEP) of a crossing at STEEP, the
// shallowest that has a gap; SPAN is twice that, room for them to bend.
const SPAN = 2 * (LIFE + GAP) / Math.sin(STEEP);
function near(e, { at, seg }) {
  const P = e.P, n = P.length / 2, w = (i) => (e.W ? e.W[i] : LIFE);
  const t = Math.hypot(at[0] - P[2 * seg - 2], at[1] - P[2 * seg - 1]) / (Math.hypot(P[2 * seg] - P[2 * seg - 2], P[2 * seg + 1] - P[2 * seg - 1]) || 1);
  const mid = [at[0], at[1], w(seg - 1) + t * (w(seg) - w(seg - 1))];
  const walk = (i, step) => {
    const out = [];
    let p = mid, s = 0;
    for (; i >= 0 && i < n; i += step) {
      const q = [P[2 * i], P[2 * i + 1], w(i)], d = Math.hypot(q[0] - p[0], q[1] - p[1]);
      if (s + d >= SPAN) { out.push(p.map((v, k) => v + ((SPAN - s) / d) * (q[k] - v))); return out; }
      out.push(q); s += d; p = q;
    }
    return out;
  };
  const Q = [...walk(seg - 1, -1).reverse(), mid, ...walk(seg, 1)], QP = new Float64Array(2 * Q.length);
  Q.forEach((q, i) => { QP[2 * i] = q[0]; QP[2 * i + 1] = q[1]; });
  return { P: QP, W: e.W && Float64Array.from(Q, (q) => q[2]) };
}
const box = (P, r) => {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (let i = 0; i < P.length; i += 2) { x0 = Math.min(x0, P[i]); y0 = Math.min(y0, P[i + 1]); x1 = Math.max(x1, P[i]); y1 = Math.max(y1, P[i + 1]); }
  return [x0 - r, y0 - r, x1 + r, y1 + r];
};

// ─── Drawing a line ────────────────────────────────────────────────────────
// A number to a tenth, as the shortest text that reads back as it: the
// tenths' digits, so no float is printed.
const f1 = (v) => {
  const k = Math.round(v * 10);
  if (k === 0) return "0";
  const a = k < 0 ? -k : k, q = Math.floor(a / 10), r = a - 10 * q;
  return (k < 0 ? "-" : "") + (r ? q + "." + r : "" + q);
};
// A line's points (x and y in turn), as a stroke's path. Pieces are joined
// at the end: text grown by `+=` keeps every piece, six times its size.
export function polyline(P) {
  const s = ["M" + f1(P[0]) + "," + f1(P[1])];
  for (let i = 2; i < P.length; i += 2) s.push("L" + f1(P[i]) + "," + f1(P[i + 1]));
  return s.join("");
}
// A line's two edges, its left and its right, `W` wide at each point: their
// points, as `P`'s.
function edges(P, W) {
  const n = P.length / 2, L = new Float64Array(2 * n), R = new Float64Array(2 * n);
  for (let i = 0; i < n; i++) {
    const a = Math.max(0, i - 1), b = Math.min(n - 1, i + 1);
    const tx = P[2 * b] - P[2 * a], ty = P[2 * b + 1] - P[2 * a + 1], m = Math.hypot(tx, ty) || 1, h = (W ? W[i] : LIFE) / 2;
    L[2 * i] = P[2 * i] - (ty / m) * h; L[2 * i + 1] = P[2 * i + 1] + (tx / m) * h;
    R[2 * i] = P[2 * i] + (ty / m) * h; R[2 * i + 1] = P[2 * i + 1] - (tx / m) * h;
  }
  return [L, R];
}
// Where an edge meets a band, the polygon between the edges `L` and `R` of
// the line over it: the first and last places along the edge that do, as
// a point's number and the fraction to the next, or null if none does. An
// edge that starts or ends inside the band meets it from there on.
function within(E, L, R) {
  let first = Infinity, last = -Infinity;
  const n = L.length;
  // The edge's pieces that are by the band: few of a long line's.
  const close = [], [x0, y0, x1, y1] = box([...L, ...R], 0);
  for (let i = 2; i < E.length; i += 2) {
    const px = E[i - 2], py = E[i - 1], x = E[i], y = E[i + 1];
    if ((px >= x0 || x >= x0) && (px <= x1 || x <= x1) && (py >= y0 || y >= y0) && (py <= y1 || y <= y1)) close.push(i);
  }
  if (!close.length) return null;
  const side = (ax, ay, bx, by) => {
    for (const i of close) {
      const px = E[i - 2], py = E[i - 1], rx = E[i] - px, ry = E[i + 1] - py, sx = bx - ax, sy = by - ay, d = rx * sy - ry * sx;
      if (d === 0) continue;
      const t = ((ax - px) * sy - (ay - py) * sx) / d, u = ((ax - px) * ry - (ay - py) * rx) / d;
      if (t < 0 || t > 1 || u < 0 || u > 1) continue;
      const at = i / 2 - 1 + t;
      if (at < first) first = at;
      if (at > last) last = at;
    }
  };
  for (let i = 2; i < n; i += 2) { side(L[i - 2], L[i - 1], L[i], L[i + 1]); side(R[i - 2], R[i - 1], R[i], R[i + 1]); }
  side(L[0], L[1], R[0], R[1]); side(L[n - 2], L[n - 1], R[n - 2], R[n - 1]);
  if (inside(E[0], E[1], L, R)) { first = 0; last = Math.max(last, 0); }
  if (inside(E[E.length - 2], E[E.length - 1], L, R)) { last = E.length / 2 - 1; first = Math.min(first, last); }
  return first > last ? null : [first, last];
}
// Whether a point is in the band between two edges.
function inside(x, y, L, R) {
  const n = L.length;
  let odd = false;
  const side = (ax, ay, bx, by) => { if (ay > y !== by > y && x < ax + (y - ay) / (by - ay) * (bx - ax)) odd = !odd; };
  for (let i = 2; i < n; i += 2) { side(L[i - 2], L[i - 1], L[i], L[i + 1]); side(R[i - 2], R[i - 1], R[i], R[i + 1]); }
  side(L[0], L[1], R[0], R[1]); side(L[n - 2], L[n - 1], R[n - 2], R[n - 1]);
  return odd;
}
// A line of more than a stroke, as filled outlines: each out along its left
// and back along its right, so all wind the same way and many in one path
// fill as their union. One for a taper; one for each dash of a dashed one;
// and none of it within the bands of the lines over it (`over`: each its
// points and widths), whose edges cut its two edges each where it meets
// them, so a gap is parallel to the line over it.
export function outlines(P, W, dashed, over, skip = 0) {
  const [L, R] = edges(P, W), n = P.length / 2;
  // What is drawn: from a place on the left and one on the right, to another
  // of each.
  let drawn = dashed ? dashes(P, skip).map(([a, b]) => [a, a, b, b]) : [[0, 0, n - 1, n - 1]];
  for (const g of over) {
    const [gl, gr] = edges(g.P, g.W ? g.W.map((w) => w + 2 * GAP) : new Float64Array(g.P.length / 2).fill(LIFE + 2 * GAP));
    const l = within(L, gl, gr), r = within(R, gl, gr) ?? l;
    if (!r) continue;
    const [la, lb] = l ?? r, [ra, rb] = r;
    drawn = drawn.flatMap(([a, b, c, d]) => [[a, b, Math.min(c, la), Math.min(d, ra)], [Math.max(a, lb), Math.max(b, rb), c, d]].filter(([a, b, c, d]) => c > a && d > b));
  }
  const s = [];
  const point = (E, at) => {
    const i = Math.min(n - 2, Math.floor(at)), u = at - i;
    return f1(E[2 * i] + (E[2 * i + 2] - E[2 * i]) * u) + "," + f1(E[2 * i + 1] + (E[2 * i + 3] - E[2 * i + 1]) * u);
  };
  for (const [a, b, c, d] of drawn) {
    s.push("M" + point(L, a));
    for (let i = Math.floor(a) + 1; i < c; i++) s.push("L" + f1(L[2 * i]) + "," + f1(L[2 * i + 1]));
    s.push("L" + point(L, c) + "L" + point(R, d));
    for (let i = Math.ceil(d) - 1; i > b; i--) s.push("L" + f1(R[2 * i]) + "," + f1(R[2 * i + 1]));
    s.push("L" + point(R, b) + "Z");
  }
  return s.join("");
}
// A line's dashes, DASH drawn and DASH_GAP not, the first `skip` along it:
// where each starts and ends.
export const DASH = 3.5, DASH_GAP = 3;
function dashes(P, skip) {
  const out = [];
  let next = skip, len = 0, a = null;  // the length at which the next dash starts or ends
  for (let i = 2; i < P.length; i += 2) {
    const d = Math.hypot(P[i] - P[i - 2], P[i + 1] - P[i - 1]);
    while (next <= len + d && d > 0) {
      const at = i / 2 - 1 + (next - len) / d;
      if (a === null) { a = at; next += DASH; } else { out.push([a, at]); a = null; next += DASH_GAP; }
    }
    len += d;
  }
  if (a !== null) out.push([a, P.length / 2 - 1]);
  return out;
}
// A dashed line in lengths of `size` or a little more, each a line of its own
// that draws its part of the whole's dashes, so the ones out of sight need no
// drawing: cut at points of the line, between two dashes, with the lines over
// it there.
export function lengths(r, size) {
  const { P, W } = spaced(r, size / 4), n = P.length / 2, over = r.gaps.map((g) => box(g.P, LIFE + GAP)), out = [];
  for (let i = 1, len = 0, from = 0, skip = 0, next = size; i < n; i++) {
    len += Math.hypot(P[2 * i] - P[2 * i - 2], P[2 * i + 1] - P[2 * i - 1]);
    const into = len % (DASH + DASH_GAP);
    if (i < n - 1 && (len < next || into < DASH)) continue;
    const part = P.subarray(2 * from, 2 * i + 2), [x0, y0, x1, y1] = box(part, 0);
    const gaps = r.gaps.filter((_, k) => over[k][0] <= x1 && over[k][2] >= x0 && over[k][1] <= y1 && over[k][3] >= y0);
    const w = W && W.subarray(from, i + 1), even = !gaps.length && (!w || w.every((v) => v === w[0]));
    out.push({ ...r, P: part, W: even ? null : w, width: w ? w[0] : LIFE, skip, gaps });
    from = i; skip = DASH + DASH_GAP - into; next = len + size;
  }
  return out;
}
// A line's points and widths, with more along a straight stretch, which is
// two points however long it is, for none to be over `by` below the last.
function spaced({ P, W }, by) {
  const n = P.length / 2, p = [P[0], P[1]], w = [W?.[0]], down = (i) => P[2 * i + 1] - P[2 * i - 1];
  let i = 1;
  while (i < n && down(i) <= by) i++;
  if (i === n) return { P, W };
  for (i = 1; i < n; i++) {
    const x = P[2 * i - 2], y = P[2 * i - 1], m = Math.max(1, Math.ceil(down(i) / by));
    for (let j = 1; j <= m; j++) { p.push(x + (P[2 * i] - x) * j / m, y + down(i) * j / m); if (W) w.push(W[i - 1] + (W[i] - W[i - 1]) * j / m); }
  }
  return { P: Float64Array.from(p), W: W && Float64Array.from(w) };
}
// Points moved by `at`, which takes and gives an [x, y].
function moved(P, at) {
  const out = new Float64Array(P.length);
  for (let i = 0; i < P.length; i += 2) { const [x, y] = at([P[i], P[i + 1]]); out[i] = x; out[i + 1] = y; }
  return out;
}
// Whether a line is filled outlines, or a stroke: one width all along, with
// no gap.
export const filled = (r) => !!r.W || r.gaps.length > 0;
// A line's path, as laid out, or with its points moved by `at` and those of
// the lines over it by `ats`.
export function path(r, at = null, ats = []) {
  const P = at ? moved(r.P, at) : r.P;
  return filled(r) ? outlines(P, r.W, r.dashed, r.gaps.map((g, i) => (ats[i] ? { P: moved(g.P, ats[i]), W: g.W } : g)), r.skip) : polyline(r.skip ? after(P, r.skip) : P);
}
// A line's points from `skip` along it on.
function after(P, skip) {
  let i = 2, d;
  while ((d = Math.hypot(P[i] - P[i - 2], P[i + 1] - P[i - 1])) <= skip && i < P.length - 2) { skip -= d; i += 2; }
  const Q = P.slice(i - 2), u = Math.min(1, skip / d);
  Q[0] += (Q[2] - Q[0]) * u; Q[1] += (Q[3] - Q[1]) * u;
  return Q;
}

// ─── A project, laid out and its lines drawn ───────────────────────────────
// The colours of lines: an agent's, an old version's, a call's, Max's, and
// a result done or not. Solid, so nothing shows through anything.
export const LINE = { ink: "#a3a19a", faint: "#d5d3cb", tool: "#87a0b4", max: "#e0975c", green: "#86ad87", red: "#cc7d74" };
// A project's nodes laid out (by its `composer`, as `layOut`): where each
// is and its name goes (`at`), in the project's own frame, with y from its
// top row and the present row at `y0`; how far it reaches, across from `x0` to `x1` and
// down to `y1`; any dots it had to misplace (`misplaced`); and each edge's
// line as drawn, keyed "from>to": its points and widths, gaps, colour, and
// whether it is dashed, the same object as the composer's last project had
// while those are the same (its path follows from them: `path`). Dashed
// into what is planned, but for a solid one's line from its own leg. A line takes its
// life's colour and keeps it: a life's own line and its start the colour
// into the dot it reaches, an old version's faint, a result how its life
// ended. Each dot and line has a `mark`, a number for all it is, and the
// layout one for all of it (`markOf`), so two alike have the same mark.
export function project(ns, composer = new Composer()) {
  const { misplaced, at, y0, edges } = layOut(ns, composer), by = new Map(ns.map((n) => [n.id, n]));
  let x0 = Infinity, x1 = -Infinity, y1 = y0;
  for (const n of ns) { const q = at.get(n.id); const [l, r] = q.name ? beside(q.x, n.name, q.name) : [q.x, q.x]; x0 = Math.min(x0, q.x - n.lo, l); x1 = Math.max(x1, q.x + n.hi, r); y1 = Math.max(y1, q.y + n.along / 2); }
  const planned = (id) => by.get(id).kind === "planned";
  const dashed = (e) => (planned(e.from) && by.get(e.from).solid !== e.to) || planned(e.to);
  const colour = (e) => LINE[e.kind === "branch" ? "faint" : e.kind === "life" || e.kind === "grow" ? by.get(e.from).line : by.get(e.to).end ?? by.get(e.to).line];
  const was = composer.drawn, drawn = new Map();
  const lines = edges.map((e) => {
    const p = was.get(e.key), r = { P: e.P, W: e.W, gaps: e.gaps, dashed: dashed(e), colour: colour(e) };
    const kept = p && p.P === r.P && p.W === r.W && p.gaps === r.gaps && p.dashed === r.dashed && p.colour === r.colour;
    const line = kept ? p : Object.assign(r, { mark: lineMark(e.key, r) });
    drawn.set(e.key, line);
    return [e.key, line];
  });
  composer.drawn = drawn;
  for (const [id, q] of at) q.mark ??= mixed(mixed(mixed(text(0, id), q.x), q.y), q.name);
  const l = { at, y0, lines, x0, x1, y1, misplaced };
  return { ...l, mark: markOf(l) };
}
// A mark takes in one number (to a thousandth), a list of them, or a text
// after another. Each step keeps apart what the one before did.
const mixed = (h, v) => Math.imul(h ^ Math.round(v * 1000), 16777619);
const list = (h, vs) => { h = mixed(h, vs?.length ?? -1); for (const v of vs ?? []) h = mixed(h, v); return h; };
const text = (h, s) => { h = mixed(h, s.length); for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619); return h; };
function lineMark(key, { P, W, gaps, dashed, colour }) {
  let h = text(mixed(text(0, key), dashed ? 1 : 0), colour);
  h = list(list(h, P), W);
  for (const g of gaps ?? []) h = list(list(text(h, g.over), g.P), g.W);
  return h;
}
// A layout's mark, from its dots' in any order, its lines' in theirs, and its extent.
function markOf({ at, lines, x0, x1, y0, y1 }) {
  let h = 0;
  for (const q of at.values()) h = (h + q.mark) | 0;
  for (const [, r] of lines) h = Math.imul(h ^ r.mark, 16777619);
  return list(h, [x0, x1, y0, y1]);
}

// ─── What crosses between the page and a worker ────────────────────────────
// A project's input goes to the worker that lays it, and its layout comes
// back, as what changed since the last that crossed, so a change costs the
// page's thread in proportion to what it touched. Each side keeps the last
// that crossed: the page the nodes it told and the layout it heard, the
// worker the nodes it heard and the layout it sent. Every message names the
// copy it changes (the nodes' version, the layout's mark), so neither side
// can take a change to a copy it doesn't hold.

// Two nodes' inputs alike: each field equal, or a list of equal elements.
const alike = (a, b) => {
  for (const k in a) {
    const x = a[k], y = b[k];
    if (x !== y && !(Array.isArray(x) && Array.isArray(y) && x.length === y.length && x.every((v, i) => v === y[i]))) return false;
  }
  return true;
};

// The list `now` as it crosses after `was` (the list that crossed last),
// each item known by its `key`: `{put, gone}`, the items new or `changed`
// from the one of their key as `[i, item]`, `i` the item's index in `now`,
// and the keys of those gone; or, when the items that stayed changed order,
// every key in order (`keys`) in place of `gone`. Nothing changed when
// `put` and `gone` are empty and there are no `keys`.
function listed(was, now, key, changed) {
  const put = [];
  let by = null, kept = null, j = 0;
  for (let i = 0; i < now.length; i++) {
    const n = now[i], k = key(n);
    if (j === was.length || key(was[j]) !== k) {
      // An item came or left: index both, and pass over those gone.
      by ??= new Map(was.map((w) => [key(w), w]));
      kept ??= new Set(now.map(key));
      while (j < was.length && !kept.has(key(was[j]))) j++;
    }
    const w = j < was.length && key(was[j]) === k ? was[j++] : null;
    if (!w && by.has(k)) return { put: [...now.entries()].filter(([, n]) => !by.has(key(n)) || changed(n, by.get(key(n)))), gone: [], keys: now.map(key) };
    if (!w || changed(n, w)) put.push([i, n]);
  }
  return { put, gone: (kept ? was.filter((w) => !kept.has(key(w))) : was.slice(j)).map(key) };
}

// The list heard from `listed`, after `was` (the list heard last).
function relisted(was, { put, gone, keys }, key) {
  if (keys) {
    const by = new Map([...was, ...put.map(([, n]) => n)].map((n) => [key(n), n]));
    return keys.map((k) => by.get(k));
  }
  const at = new Map(put), left = new Set(gone), stay = was.filter((w) => !left.has(key(w))), now = [];
  for (let i = 0, j = 0; j < stay.length || at.has(i); i++) {
    const n = at.get(i);
    if (n && !(j < stay.length && key(stay[j]) === key(n))) now.push(n);
    else { now.push(n ?? stay[j]); j++; }
  }
  return now;
}

// A project's nodes as told to its worker after those told last (`was`), and
// heard there.
const byId = (n) => n.id, byKey = (p) => p[0];
export const toldInput = (was, ns) => listed(was, ns, byId, (n, w) => n !== w && !alike(n, w));
export const heardInput = (was, told) => relisted(was, told, byId);

// The layout `l` (`project`'s) as sent after `was` (the one sent last, or
// null for none, and then `whole`): its extent, the dots whose place is a
// new object (`project` keeps a dot's while it stays) and those gone, and
// its lines as `listed`, a line changed when it is a new object.
export function sentLayout(was, l) {
  const { x0, x1, y0, y1 } = l, at = [...l.at].filter(([id, q]) => was?.at.get(id) !== q);
  const gone = was ? [...was.at.keys()].filter((id) => !l.at.has(id)) : [];
  return { whole: !was, mark: l.mark, x0, x1, y0, y1, at, gone, lines: listed(was?.lines ?? [], l.lines, byKey, (p, w) => p[1] !== w[1]) };
}

// The layout heard from `sentLayout`, after `was` (the one heard last,
// which stays as it was). Throws when it isn't the layout sent.
export function heardLayout(was, { whole, mark, x0, x1, y0, y1, at, gone, lines }) {
  const places = new Map(whole ? [] : was.at);
  for (const id of gone) places.delete(id);
  for (const [id, q] of at) places.set(id, q);
  const l = { at: places, y0, lines: relisted(whole ? [] : was.lines, lines, byKey), x0, x1, y1, mark };
  if (markOf(l) !== mark) throw new Error(`the page's copy of a layout is not the one its worker sent: ${places.size} dots and ${l.lines.length} lines after ${whole ? "the whole of it" : "a change"} crossed`);
  return l;
}

// How many of a layout's dots and lines `sentLayout`'s `d` carried.
export const carried = (d) => d.at.length + d.gone.length + d.lines.put.length + d.lines.gone.length + (d.lines.keys?.length ?? 0);
