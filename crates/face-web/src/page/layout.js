// ─── The map's layout: a layered graph, and its lines ──────────────────────
// Rows are a layered graph's, flowing down, with the present on one row at
// y = 0: every live node sits on the lowest row the past reaches, but one
// that a live node depends on sits just above it, and what waits hangs
// below. Across, it is the standard layered layout Graphviz `dot` uses: a
// line that spans rows passes through a hidden point on each row between,
// rows are ordered by barycentre sweeps, and then every point is placed at
// once, where its lines travel least sideways and the whole is narrowest
// (`place`). Nothing here asks the browser
// for geometry: sizes come in with the nodes, and lines are points.
//
// A node: { id, deps, life, light, old, big, r, lo, hi, along, top, foot,
// now, planned, fork }. `life` names its life, `light` a tool's, `old` an
// old version's, `fork` a fork's (a copy of its maker's context); `r` is a
// dot's radius, and a big node reaches `top` above its centre and `foot`
// below. `lo` and `hi` are how far it reaches
// left and right of its centre (its label is to the right), `along` how
// tall it is. `now` is a live node, `planned` one that waits on what it
// depends on. `time`, if known, is [when it began, when it ended], in ms,
// the end null while it goes on. Nodes come after everything they depend on.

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
// A life's dots, from its first, share sides in runs of BAG, half each side,
// shuffled; a dot with an odd line out sends it to its own.
const BAG = 4;
// The flattest a line between two rows runs on average, from upright.
const FLAT = Math.PI / 3;

// One project laid out: each node's centre, y = 0 on the present row, and
// each edge's line.
export function layOut(nodes) {
  const ids = new Set(nodes.map((n) => n.id));
  const V = nodes.map((n, i) => ({ n, id: n.id, key: i, deps: n.deps.filter((d) => ids.has(d)) }));
  const by = new Map(V.map((v) => [v.id, v]));
  const P = rows(V, by);
  const edges = [];
  for (const v of V) for (const d of v.deps) edges.push({ v, d: by.get(d) });
  kinds(V, edges);
  const layers = layered(V, edges);
  // Down: each row as tall as its tallest node plus 17, and apart enough
  // that no line between two rows runs flatter than FLAT on average, the
  // present row at y = 0.
  const tall = [], wide = [], ys = [0];
  for (const v of V) tall[v.rank] = Math.max(tall[v.rank] ?? 0, v.n.along);
  for (const L of layers) for (const u of L) for (const w of u.up) wide[w.rank] = Math.max(wide[w.rank] ?? 0, Math.abs(u.x - w.x));
  for (let r = 1; r < tall.length; r++) ys[r] = ys[r - 1] + Math.max((tall[r - 1] ?? 0) / 2 + (tall[r] ?? 0) / 2 + 17, (wide[r - 1] ?? 0) / Math.tan(FLAT));
  for (const [r, L] of layers.entries()) for (const u of L) u.y = ys[r] - ys[P];
  ports(edges);
  for (const e of edges) route(e);
  const cuts = crossings(edges);
  const key = (e) => `${e.v.id}>${e.d.id}`;
  const gaps = edges.map((_e, i) => cuts.filter((c) => c.under === i && c.angle >= STEEP).map((c) => ({ over: key(edges[c.over]), ...near(edges[c.over], c) })));
  const sheet = sheets(edges, gaps);
  return { at: new Map(V.map((v) => [v.id, { x: v.x, y: v.y }])), edges: edges.map((e, i) => ({ from: e.v.id, to: e.d.id, kind: e.kind, P: e.P, W: e.W, sheet: sheet[i], gaps: gaps[i] })) };
}

// ─── Rows ──────────────────────────────────────────────────────────────────
// 1. One below the lowest dependency. 2. The present: every live node down
// to the lowest row the past reaches, but for one that a live node depends
// on (a running child of a parent that runs on), which sits just above it;
// a planned node one below what it waits on. 3. Everything else by its
// time, within its slack. Returns the present row.
function rows(V, by) {
  const below = (v) => { let r = -1; for (const d of v.deps) r = Math.max(r, by.get(d).rank); return r + 1; };
  for (const v of V) v.rank = below(v);
  let P = 0;
  for (const v of V) if (!v.n.planned && !v.n.now) P = Math.max(P, v.rank);
  const behind = new Set(), kids = new Map(V.map((v) => [v.id, []]));
  for (const v of V) for (const d of v.deps) { kids.get(d).push(v); if (v.n.now && by.get(d).n.now) behind.add(d); }
  for (const v of V) if ((v.n.now && !behind.has(v.id)) || v.n.planned) v.rank = Math.max(v.n.now ? P : 0, below(v));
  for (let i = V.length - 1; i >= 0; i--) {
    const v = V[i];
    if (behind.has(v.id)) v.rank = Math.max(below(v), Math.min(...kids.get(v.id).filter((k) => k.n.now).map((k) => k.rank)) - 1);
  }
  byTime(V, by, P, kids);
  return P;
}

// A node has slack: from one row below what it depends on (as early as it
// can be) to one row above what depends on it, or the present row if
// nothing does (as late as it can be). The critical path, which sets how
// many rows there are, and live and planned nodes have none. Every other
// node that something depends on sits as far through the rows between its
// neighbours as the middle of its life is through the time between what it
// depends on ending and what depends on it beginning, on the nearest row its
// slack allows; one still going counts from when it began. One that nothing
// depends on sits as early as its slack allows: nothing reads the clock, so
// an append moves nothing else. A node with no `time` began with what it
// depends on. A few sweeps, as its neighbours move with it.
function byTime(V, by, P, kids) {
  const fixed = (v) => v.n.now || v.n.planned;
  for (let i = V.length - 1; i >= 0; i--) {
    const v = V[i];
    let r = fixed(v) ? v.rank : P;
    for (const k of kids.get(v.id)) r = Math.min(r, k.late - 1);
    v.late = Math.max(v.rank, r);
    v.slack = v.late > v.rank && !fixed(v);
  }
  for (const v of V) {
    let t = 0;
    for (const d of v.deps) t = Math.max(t, by.get(d).t0);
    const [t0, t1] = v.n.time ?? [t, t];
    v.t0 = t0; v.t1 = t1 ?? Infinity; v.mid = t1 == null ? t0 : (t0 + t1) / 2;
  }
  for (let sweep = 0; sweep < 4; sweep++) {
    for (const v of V) {
      if (!v.slack) continue;
      let yA = 0, lo = 0, tA = v.deps.length ? -Infinity : v.t0;
      for (const d of v.deps) { const u = by.get(d); yA = Math.max(yA, u.rank); lo = Math.max(lo, u.rank + 1); tA = Math.max(tA, u.t1); }
      const ks = kids.get(v.id);
      if (!ks.length) { v.rank = Math.min(v.late, lo); continue; }
      tA = Math.min(tA, v.t0);
      let yB = Infinity, tB = Infinity;
      for (const k of ks) { yB = Math.min(yB, k.rank); tB = Math.min(tB, k.t0); }
      tB = Math.max(tB, tA);
      const f = tB > tA ? Math.min(1, Math.max(0, (v.mid - tA) / (tB - tA))) : 0.5;
      // Off its neighbours' rows when there is room.
      const g = Math.min(0.5, (yB - yA) / 2);
      const want = Math.min(yB - g, Math.max(yA + g, yA + f * (yB - yA)));
      v.rank = Math.min(v.late, Math.max(lo, Math.round(want)));
    }
  }
}

// ─── Lives ─────────────────────────────────────────────────────────────────
// Each node's life, and each edge's kind. `life`: a life's own line, from
// one of its dots to the next. `grow`: a life starting, from its maker into
// its first dot (`branch` for an old version, which keeps one width).
// `fade`: a life's result, from its last dot into its reader. `port`: a
// line out of a dot its life goes on from, into another life's. An end is
// its dot's own, `top` or `foot` (the line leaves its upper dot or reaches
// its lower one), where the line is that dot's life going on: a life's own
// line at both ends, a start into the life it starts, a result out of the
// life that ends: 2 for the dot's own lifeline. An old version and a fork
// are their maker's context carrying on, so are its own too, but beside its
// lifeline: 1. Else 0.
function kinds(V, edges) {
  const L = new Map();
  for (const v of V) {
    let l = L.get(v.n.life);
    if (!l) L.set(v.n.life, l = { first: v, light: v.n.light });
    l.last = v;
    v.life = l;
  }
  for (const e of edges) {
    const { v, d } = e;
    if (v.life === d.life) e.kind = "life";
    else if (v.life.first === v && !v.life.from) { e.kind = v.n.old ? "branch" : "grow"; v.life.from = d; }
    else if (d === d.life.last) e.kind = "fade";
    else e.kind = "port";
    e.top = e.kind === "life" || e.kind === "fade" ? 2 : e.kind === "branch" || (e.kind === "grow" && v.n.fork) ? 1 : 0;
    e.foot = e.kind === "port" || e.kind === "fade" ? 0 : 2;
  }
}

// ─── Placement ─────────────────────────────────────────────────────────────
// Each edge becomes a chain, through a hidden point on each row it crosses.
// Rows are ordered by barycentre sweeps, where a dot's lines into the row
// sit in its port order (its lifeline in the middle, its other own lines
// either side of it, the rest either side of those), so siblings fan out
// either side of the line their maker goes on down. Each sweep ends by
// swapping neighbours that cross less swapped, and the order kept is the
// sweep's with fewest crossings. Then across, every point at once, where
// one convex cost is least (`place`). Sets each node's x; each edge's
// hidden points, top down, as `mid`. Returns the rows.
function layered(V, edges) {
  const layers = [], chains = [];
  const put = (v) => (layers[v.rank] ??= []).push(v);
  for (const v of V) { Object.assign(v, { up: [], down: [], lo: v.n.lo, hi: v.n.hi, own: new Map() }); put(v); }
  for (const e of edges) {
    const { v, d } = e, chain = [v];
    for (let r = v.rank - 1; r > d.rank; r--) {
      const x = { dummy: true, rank: r, key: d.key + .5, up: [], down: [], lo: 1, hi: 1, own: new Map() };
      put(x);
      chain.push(x);
    }
    chain.push(d);
    for (let i = 0; i < chain.length - 1; i++) { chain[i].up.push(chain[i + 1]); chain[i + 1].down.push(chain[i]); }
    if (e.foot) v.own.set(chain[1], e.foot);
    if (e.top) d.own.set(chain.at(-2), e.top);
    e.mid = chain.slice(1, -1).reverse();
    chains.push({ P: chain, life: e.kind === "life" });
  }
  for (let r = 0; r < layers.length; r++) layers[r] ??= [];
  for (const L of layers) { L.sort((a, b) => a.key - b.key); L.forEach((v, i) => (v.pos = i)); }
  odd(V);
  // Where u's line to w sits among u's lines that way, from -1/2 to 1/2 of
  // a place: in its port order, each level's lines either side of the more
  // central ones, in their order so far. Down, the lines a dot starts, half
  // each side, an odd one out on its side; up, the lines that come back to
  // it, each on the side it comes from.
  const nest = (u, way, them, l) => {
    const out = them.filter((x) => (u.own.get(x) ?? 0) === l).sort((a, b) => a.pos - b.pos), inner = them.filter((x) => (u.own.get(x) ?? 0) > l);
    if (!inner.length) return out;
    const mid = inner.reduce((s, x) => s + x.pos, 0) / inner.length;
    const half = way === "up" ? out.filter((x) => x.pos < mid).length : (out.length + (u.odd.get(l) === -1 ? 1 : 0)) >> 1;
    return [...out.slice(0, half), ...nest(u, way, inner, l + 1), ...out.slice(half)];
  };
  const slot = (u, w, way) => (u[way].length < 2 ? 0 : (nest(u, way, u[way], 0).indexOf(w) - (u[way].length - 1) / 2) / u[way].length);
  let best, fewest = Infinity;
  for (let it = 0; it < 9; it++) {
    const down = it % 2 === 0;
    for (const L of down ? layers.slice(1) : layers.slice(0, -1).reverse()) {
      for (const v of L) {
        const nb = down ? v.up : v.down;
        v.bary = nb.length ? nb.reduce((s, u) => s + u.pos + slot(u, v, down ? "down" : "up"), 0) / nb.length : v.pos;
      }
      L.sort((a, b) => a.bary - b.bary || a.pos - b.pos);
      L.forEach((v, i) => (v.pos = i));
    }
    transpose(layers);
    const n = layers.reduce((s, L) => s + crossCount(L), 0);
    if (n < fewest) { fewest = n; best = layers.map((L) => [...L]); }
  }
  best.forEach((L, r) => { layers[r] = L; L.forEach((v, i) => (v.pos = i)); });
  const sep = (a, b) => a.hi + b.lo + (a.dummy || b.dummy ? 4 : 8);
  const gaps = layers.map((L) => L.slice(1).map((v, i) => sep(L[i], v)));
  for (const [r, L] of layers.entries()) {
    let x = 0;
    L.forEach((v, i) => { if (i) x += gaps[r][i - 1]; v.x = x; });
    for (const v of L) v.x -= x / 2;
  }
  const heights = layers.map((L) => L.reduce((h, v) => Math.max(h, v.dummy ? 0 : v.n.along), 0));
  place(layers, chains, gaps, heights);
  return layers;
}

// The cost `place` minimises, over every point's x:
//   Σ links  a·|Δx| + B·Δx²/Δy      each two consecutive points of a line
// + LAMBDA·(R − L)                   the width of the whole box
// + EPS_C·Σ rows (last − first)      each row's own width, to break ties
// + EPS_0·Σ x²                       so the least is one point
// with each row in its order, at least its gap apart, and the box round
// every row. A link's |Δx| is its line's sideways travel, charged once
// however long the line, so a side pull weaker than twice a moves nothing,
// and a line moves all the way to where it is pulled or not at all; a
// life's own links have a = A_LIFE, the rest A_LINE, so a life moves whole.
// Among lines that travel as far, B·Δx²/Δy (Δy the rows' distance, from
// their heights) picks the straight one. A line held out of the box's way
// by less than LAMBDA comes in. Measured on Max's map against weights half
// and double these (demos/graph-upright): lower A_LIFE wiggles lifelines,
// lower LAMBDA leaves outliers out, higher LAMBDA makes lines travel.
const A_LIFE = 16, A_LINE = 1, LAMBDA = 12, B = .05, EPS_C = .05, EPS_0 = 1e-6;
// Sets each point's x where that cost is least, the box centred on 0.
function place(rows, chains, gaps, heights) {
  const start = [0];
  rows.forEach((L, r) => { L.forEach((v, i) => (v.i = start[r] + i)); start[r + 1] = start[r] + L.length; });
  const n = start.at(-1);
  const lp = [], lq = [], la = [], lw = [];
  for (const { P, life } of chains) for (let i = 0; i + 1 < P.length; i++) {
    const r = P[i].rank;
    lp.push(P[i].i); lq.push(P[i + 1].i); la.push(life ? A_LIFE : A_LINE); lw.push(1 / (heights[r - 1] / 2 + heights[r] / 2 + 17));
  }
  const F = [], E = [], lo = [], hi = [], c = new Float64Array(n), x0 = new Float64Array(n);
  rows.forEach((L, r) => {
    if (!L.length) return;
    F.push(start[r]); E.push(start[r + 1] - 1); lo.push(L[0].lo); hi.push(L.at(-1).hi);
    c[start[r]] -= EPS_C; c[start[r + 1] - 1] += EPS_C;
    for (const v of L) x0[v.i] = v.x;
  });
  const x = interior({ n, x0, lp, lq, la, lw, start, gaps, F, E, lo, hi, c });
  let L = Infinity, R = -Infinity;
  F.forEach((i, j) => { L = Math.min(L, x[i] - lo[j]); R = Math.max(R, x[E[j]] + hi[j]); });
  for (const row of rows) for (const v of row) v.x = x[v.i] - (L + R) / 2;
}
// The least of `place`'s cost by a primal-dual interior point (Mehrotra's
// predictor-corrector), over x, each link's travel t ≥ |Δx|, and the box's
// ends L and R: exact to TOL, in 10 to 30 steps on Max's map. Each step
// solves one system in x, L and R, the travel eliminated: x in a skyline
// (points are stored row by row, so a point's band reaches back only to the
// row above), L and R two full rows at its end. Starts from x0.
const TOL = 1e-4, STEPS = 100;
function interior({ n, x0, lp, lq, la, lw, start, gaps, F, E, lo, hi, c }) {
  const m = lp.length, nr = F.length, N = n + 2, Lv = n, Rv = n + 1;
  const gi = [], gv = [];
  for (let r = 0; r + 1 < start.length; r++) for (let i = start[r]; i + 1 < start[r + 1]; i++) { gi.push(i); gv.push(gaps[r][i - start[r]]); }
  const ng = gi.length, M = 2 * m + ng + 2 * nr;
  // Constraints C·y ≥ h, y = (x, L, R, t): m of t − Δx, m of t + Δx, the
  // gaps, each row's left end past L, each right end short of R.
  const h = new Float64Array(M);
  for (let j = 0; j < ng; j++) h[2 * m + j] = gv[j];
  for (let j = 0; j < nr; j++) { h[2 * m + ng + j] = lo[j]; h[2 * m + ng + nr + j] = hi[j]; }
  const Cy = (x, t, out) => {
    for (let k = 0; k < m; k++) { const d = x[lp[k]] - x[lq[k]]; out[k] = t[k] - d; out[m + k] = t[k] + d; }
    for (let j = 0; j < ng; j++) out[2 * m + j] = x[gi[j] + 1] - x[gi[j]];
    for (let j = 0; j < nr; j++) { out[2 * m + ng + j] = x[F[j]] - x[Lv]; out[2 * m + ng + nr + j] = x[Rv] - x[E[j]]; }
  };
  const CTw = (w, gx, gt) => {
    gx.fill(0);
    for (let k = 0; k < m; k++) { const v = w[m + k] - w[k]; gx[lp[k]] += v; gx[lq[k]] -= v; gt[k] = w[k] + w[m + k]; }
    for (let j = 0; j < ng; j++) { gx[gi[j] + 1] += w[2 * m + j]; gx[gi[j]] -= w[2 * m + j]; }
    for (let j = 0; j < nr; j++) { const a = w[2 * m + ng + j], b = w[2 * m + ng + nr + j]; gx[F[j]] += a; gx[Lv] -= a; gx[Rv] += b; gx[E[j]] -= b; }
  };
  // The skyline: row i from column f[i], at off[i].
  const f = new Int32Array(N);
  for (let i = 0; i < N; i++) f[i] = i;
  const reach = (i, j) => { if (i < j) [i, j] = [j, i]; f[i] = Math.min(f[i], j); };
  for (let k = 0; k < m; k++) reach(lp[k], lq[k]);
  for (const i of gi) reach(i, i + 1);
  f[Lv] = 0; f[Rv] = 0;
  const off = new Int32Array(N + 1);
  for (let i = 0; i < N; i++) off[i + 1] = off[i] + i - f[i] + 1;
  const at = (i, j) => (i < j ? off[j] + i - f[j] : off[i] + j - f[i]);
  const pair = (D, i, j, w) => { D[at(i, i)] += w; D[at(j, j)] += w; D[at(i, j)] -= w; };
  // Q, the cost's quadratic, and Q·x + p, its gradient in x, L and R.
  const Q = new Float64Array(off[N]);
  for (let i = 0; i < n; i++) Q[at(i, i)] += 2 * EPS_0;
  for (let k = 0; k < m; k++) pair(Q, lp[k], lq[k], 2 * B * lw[k]);
  const grad = (x, out) => {
    out.fill(0);
    for (let i = 0; i < n; i++) out[i] = c[i] + 2 * EPS_0 * x[i];
    for (let k = 0; k < m; k++) { const g = 2 * B * lw[k] * (x[lp[k]] - x[lq[k]]); out[lp[k]] += g; out[lq[k]] -= g; }
    out[Lv] = -LAMBDA; out[Rv] = LAMBDA;
  };
  // Start: x0, t just over |Δx|, the box just round it, every slack at
  // least 1, every dual 1.
  const x = new Float64Array(N), t = new Float64Array(m);
  x.set(x0);
  x[Lv] = Math.min(...F.map((i, j) => x0[i] - lo[j])); x[Rv] = Math.max(...E.map((i, j) => x0[i] + hi[j]));
  for (let k = 0; k < m; k++) t[k] = Math.abs(x0[lp[k]] - x0[lq[k]]) + 1;
  const s = new Float64Array(M), z = new Float64Array(M).fill(1);
  Cy(x, t, s);
  for (let i = 0; i < M; i++) s[i] = Math.max(s[i] - h[i], 1);
  const D = new Float64Array(off[N]), cy = new Float64Array(M), rp = new Float64Array(M), qx = new Float64Array(N), gx = new Float64Array(N), gt = new Float64Array(m);
  const rdx = new Float64Array(N), rdt = new Float64Array(m), W = new Float64Array(M), dx = new Float64Array(N), dt = new Float64Array(m), ds = new Float64Array(M), dz = new Float64Array(M);
  const rc = new Float64Array(M), dsA = new Float64Array(M), dzA = new Float64Array(M);
  // One Newton direction towards s∘z = rc's target:
  // (Q + CᵀS⁻¹ZC)·Δy = −r_d − Cᵀ·S⁻¹·(rc + Z·r_p), Δt eliminated.
  const direction = () => {
    for (let i = 0; i < M; i++) W[i] = (rc[i] + z[i] * rp[i]) / s[i];
    CTw(W, gx, gt);
    for (let i = 0; i < N; i++) dx[i] = -rdx[i] - gx[i];
    for (let k = 0; k < m; k++) {
      const d1 = z[k] / s[k], d2 = z[m + k] / s[m + k], e = (d2 - d1) / (d1 + d2) * (-rdt[k] - gt[k]);
      dx[lp[k]] -= e; dx[lq[k]] += e;
    }
    solve(D, f, off, N, dx);
    for (let k = 0; k < m; k++) {
      const d1 = z[k] / s[k], d2 = z[m + k] / s[m + k];
      dt[k] = (-rdt[k] - gt[k] - (d2 - d1) * (dx[lp[k]] - dx[lq[k]])) / (d1 + d2);
    }
    Cy(dx, dt, ds);
    for (let i = 0; i < M; i++) { ds[i] += rp[i]; dz[i] = -(rc[i] + z[i] * ds[i]) / s[i]; }
  };
  // The longest step along ds, dz that keeps s and z positive, up to 1.
  const longest = () => { let a = 1; for (let i = 0; i < M; i++) { if (ds[i] < 0) a = Math.min(a, -s[i] / ds[i]); if (dz[i] < 0) a = Math.min(a, -z[i] / dz[i]); } return a; };
  for (let it = 0; ; it++) {
    // Residuals: dual r_d = Q·y + p − Cᵀz, primal r_p = C·y − h − s.
    grad(x, qx);
    CTw(z, gx, gt);
    for (let i = 0; i < N; i++) rdx[i] = qx[i] - gx[i];
    for (let k = 0; k < m; k++) rdt[k] = la[k] - gt[k];
    Cy(x, t, cy);
    for (let i = 0; i < M; i++) rp[i] = cy[i] - h[i] - s[i];
    let mu = 0, res = 0;
    for (let i = 0; i < M; i++) mu += s[i] * z[i];
    mu /= M;
    for (const r of [rdx, rdt, rp]) for (const v of r) res = Math.max(res, Math.abs(v));
    if (res < TOL && mu < TOL) break;
    if (it === STEPS) { console.warn(`layout: placement stopped after ${STEPS} steps, ${res} px off and ${mu} short of the least cost`); break; }
    D.set(Q);
    for (let k = 0; k < m; k++) { const d1 = z[k] / s[k], d2 = z[m + k] / s[m + k]; pair(D, lp[k], lq[k], 4 * d1 * d2 / (d1 + d2)); }
    for (let j = 0; j < ng; j++) pair(D, gi[j], gi[j] + 1, z[2 * m + j] / s[2 * m + j]);
    for (let j = 0; j < nr; j++) { pair(D, F[j], Lv, z[2 * m + ng + j] / s[2 * m + ng + j]); pair(D, E[j], Rv, z[2 * m + ng + nr + j] / s[2 * m + ng + nr + j]); }
    cholesky(D, f, off, N);
    // Predictor: straight for s∘z = 0.
    for (let i = 0; i < M; i++) rc[i] = s[i] * z[i];
    direction();
    const aA = longest();
    let muA = 0;
    for (let i = 0; i < M; i++) muA += (s[i] + aA * ds[i]) * (z[i] + aA * dz[i]);
    const sigma = (muA / M / mu) ** 3;
    dsA.set(ds); dzA.set(dz);
    // Corrector: for s∘z = σμ, with the predictor's second-order term.
    for (let i = 0; i < M; i++) rc[i] = s[i] * z[i] + dsA[i] * dzA[i] - sigma * mu;
    direction();
    const a = .99 * longest();
    for (let i = 0; i < N; i++) x[i] += a * dx[i];
    for (let k = 0; k < m; k++) t[k] += a * dt[k];
    for (let i = 0; i < M; i++) { s[i] += a * ds[i]; z[i] += a * dz[i]; }
  }
  return x.subarray(0, n);
}
// Cholesky in place on a symmetric matrix stored as its lower triangle by
// rows, row i from column f[i] at off[i].
function cholesky(D, f, off, n) {
  for (let i = 0; i < n; i++) {
    const fi = f[i], oi = off[i] - fi;
    for (let j = fi; j <= i; j++) {
      const oj = off[j] - f[j];
      let s = D[oi + j];
      for (let k = Math.max(fi, f[j]); k < j; k++) s -= D[oi + k] * D[oj + k];
      D[oi + j] = j < i ? s / D[oj + j] : Math.sqrt(s);
    }
  }
}
// y solved in place for L·Lᵀ·x = y, L as `cholesky` left it.
function solve(D, f, off, n, y) {
  for (let i = 0; i < n; i++) {
    const oi = off[i] - f[i];
    let s = y[i];
    for (let k = f[i]; k < i; k++) s -= D[oi + k] * y[k];
    y[i] = s / D[oi + i];
  }
  for (let i = n - 1; i >= 0; i--) {
    const oi = off[i] - f[i], xi = (y[i] /= D[oi + i]);
    for (let k = f[i]; k < i; k++) y[k] -= D[oi + k] * xi;
  }
}
// Which side each dot's odd one out goes, where a level of the lines it
// starts is odd round more central ones. A life's dots, in the order they
// came, are dealt sides from bags of BAG, half each side, each shuffled by
// its life and its place along it: a life stays balanced without a pattern,
// and a new node moves no earlier choice. A dot's further odd levels take
// turns from its own side. Sets each node's `odd`: level to -1 (left) or 1
// (right).
function odd(V) {
  const along = new Map();
  for (const v of V) {
    const pos = along.get(v.n.life) ?? 0;
    along.set(v.n.life, pos + 1);
    v.odd = new Map();
    const level = (x) => v.own.get(x) ?? 0;
    let s = bag(v.n.life, Math.floor(pos / BAG))[pos % BAG];
    for (let l = 0; v.down.some((x) => level(x) > l); l++) {
      if (v.down.filter((x) => level(x) === l).length % 2 === 0) continue;
      v.odd.set(l, s);
      s = -s;
    }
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
  const sides = Array.from({ length: BAG }, (_, j) => (j < BAG / 2 ? -1 : 1));
  for (let j = BAG - 1; j > 0; j--) {
    const r = Math.floor(draw() * (j + 1));
    [sides[j], sides[r]] = [sides[r], sides[j]];
  }
  return sides;
}
// Crossings between row L and the row above: inversions of the upper ends
// of its lines, in order of their lower ends, by a Fenwick tree.
function crossCount(L) {
  const ends = [];
  for (const v of L) for (const u of v.up) ends.push([v.pos, u.pos]);
  ends.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const n = ends.reduce((m, [, b]) => Math.max(m, b + 1), 0), T = new Int32Array(n + 1);
  let c = 0;
  ends.forEach(([, b], seen) => {
    for (let i = b + 1; i > 0; i -= i & -i) c -= T[i];
    c += seen;
    for (let i = b + 1; i <= n; i += i & -i) T[i]++;
  });
  return c;
}
// Neighbours swapped while that strictly lessens their crossings with the
// rows above and below.
function transpose(layers) {
  const c = (u, w, side) => { let n = 0; for (const a of u[side]) for (const b of w[side]) if (a.pos > b.pos) n++; return n; };
  for (let pass = 0, better = true; better && pass < 20; pass++) {
    better = false;
    for (const L of layers) for (let i = 0; i + 1 < L.length; i++) {
      const u = L[i], w = L[i + 1];
      if (c(w, u, "up") + c(w, u, "down") < c(u, w, "up") + c(u, w, "down")) { L[i] = w; L[i + 1] = u; u.pos = i + 1; w.pos = i; better = true; }
    }
  }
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
          const c = `${cx},${cy}`;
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
// A project's nodes laid out: where each is (`at`), how far the project
// reaches, across from `x0` to `x1` and down to `y1`, and each edge's line
// as drawn, keyed "from>to": its points and widths, sheet, gaps, colour,
// whether it is dashed, and its `paths` as laid out. Dashed into what is
// planned, but for a solid one's line from its own leg. A line takes its
// life's colour and keeps it: a life's own line and its start the colour
// into the dot it reaches, an old version's faint, a result how its life
// ended.
export function project(ns) {
  const { at, edges } = layOut(ns), by = new Map(ns.map((n) => [n.id, n]));
  let x0 = Infinity, x1 = -Infinity, y1 = 0;
  for (const n of ns) { const q = at.get(n.id); x0 = Math.min(x0, q.x - n.lo); x1 = Math.max(x1, q.x + n.hi); y1 = Math.max(y1, q.y + n.along / 2); }
  const planned = (id) => by.get(id).kind === "planned";
  const dashed = (e) => (planned(e.from) && by.get(e.from).solid !== e.to) || planned(e.to);
  const colour = (e) => LINE[e.kind === "branch" ? "faint" : e.kind === "life" || e.kind === "grow" ? by.get(e.from).line : by.get(e.to).end ?? by.get(e.to).line];
  const lines = edges.map((e) => {
    const r = { P: e.P, W: e.W, sheet: e.sheet, gaps: e.gaps, dashed: dashed(e), colour: colour(e) };
    return [`${e.from}>${e.to}`, Object.assign(r, paths(r))];
  });
  return { at, lines, x0, x1, y1 };
}
