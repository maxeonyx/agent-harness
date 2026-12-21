// node measure.mjs [--early EARLY] AREAS BEFORE [AFTER]
// Lays out each area of AREAS (from capture.mjs) with a copy of layout.js,
// or two, and prints, per area, how each does:
//   extra   area width minus its widest band's (bands BAND px tall, dots
//           and lines, not labels): how far something reaches past what
//           the widest section forces (property 1)
//   stagger the same, window by window, at windows of 2, 4, 8 and 16
//           bands from the present up, summed: sections that don't keep
//           within the widest one near them (property 3)
//   tilt    the largest unforced lean of a life with at least LONG dots:
//           the net sideways shift from the middle of its first third to
//           its last third's, so a bend at either end doesn't count, less
//           how far its row neighbours force it (property 2): either third
//           moved to the other's x, keeping its rows' order and GAP clear,
//           or a step, a dot its row pushes GAP or more past the dot
//           before it, which forces the lean as far as that dot's room is
//           from the first third, wherever the step falls
//   travel  lifelines' summed sideways travel, px (property 5)
//   turns   lifelines' summed turns away from their ends: a life's line,
//           dot to dot, coming back TURN px or more sideways, outside its
//           first and last tenth, where a bend is allowed (property 6)
//   wig     lifelines' summed back-and-forth: travel beyond each line's net
//           shift, halved, px (property 6, its depth)
//   swap    the column-swap X: for each pair of lifelines that change sides
//           while within NEAR px of each other, the height of that run, px,
//           so a steep crossing adds little and a long shallow X a lot
//   cross   crossings that get a gap (property 9)
//   outF    lines' summed reach sideways past their two ends that
//           something forces: a dot, or another line, in the way of the
//           point coming back in, GAP clear of it (property 16)
//   outU    the rest of that reach, which nothing forces (property 16)
//   moved   with --early, the same area from EARLY laid out with the same
//           layout and aligned to it by the median shift: the median and
//           (movedX) the largest sideways move of the nodes both hold, px
//   iters   the layout's `iterations`, where it returns one
//   ms      layout time, the fastest of three
// Then a verdict on each against bars for what properties.md asks and Max
// judged by eye. A layout fails if it leaves a life leaning (tilt over
// SLACK in any area). AFTER also fails if it doesn't cut the extra width
// over all areas by a third (property 1 asks for none; a third is what
// Max saw and approved, 507 -> 284 px), or makes any area's extra, turns,
// wig or outU, or the travel over all areas, worse than BEFORE's by more
// than a tenth (and a little slack). swap, outF and cross are reported, not barred: a swap is
// often two parallel uprights crossing cleanly, and outF is forced. So are
// stagger and moved: keeping big clusters within each other (property 3)
// is the envelope's task, if Max asks for it.
import { pathToFileURL } from "node:url";
import fs from "node:fs";

// Math.min and max of an array too long to spread into a call.
const least = (xs) => xs.reduce((a, b) => Math.min(a, b), Infinity), most = (xs) => xs.reduce((a, b) => Math.max(a, b), -Infinity);
const BAND = 150, LONG = 10, SLACK = 24, TURN = 2, GAP = 4, NEAR = 24;
const args = process.argv.slice(2), early = args[0] === "--early" ? args.splice(0, 2)[1] : null;
const [AREAS, ...LAYOUTS] = args;
const areas = JSON.parse(fs.readFileSync(AREAS, "utf8"));
const earlier = new Map(early ? JSON.parse(fs.readFileSync(early, "utf8")).map((a) => [a.name, a.ns]) : []);
const layOuts = [];
for (const f of LAYOUTS) layOuts.push((await import(pathToFileURL(f).href)).layOut);
// Each warmed up on every area first, so neither is timed cold.
for (const layOut of layOuts) for (const { ns } of areas) layOut(ns);
const outs = layOuts.map((layOut) => areas.map(({ name, ns }) => ({ ...measure(ns, layOut), ...moved(earlier.get(name), ns, layOut) })));

// A layout with each line's points as [x, y] pairs, from a layout that
// gives them as x and y in turn.
function points(l) {
  return { ...l, edges: l.edges.map((e) => (Array.isArray(e.P) ? e : { ...e, P: Array.from({ length: e.P.length / 2 }, (_, i) => [e.P[2 * i], e.P[2 * i + 1]]) })) };
}
function measure(ns, layOut) {
  // The fastest of three, so a busy machine counts less.
  let l, ms = Infinity;
  for (let i = 0; i < 3; i++) { const t0 = performance.now(); l = layOut(ns); ms = Math.min(ms, performance.now() - t0); }
  l = points(l);
  // Width, band by band, from the present up.
  const pts = [];
  for (const n of ns) { const p = l.at.get(n.id); pts.push([p.y, p.x - n.lo, p.x + n.lo]); }
  for (const e of l.edges) for (const [x, y] of e.P) pts.push([y, x, x]);
  const top = least(pts.map((p) => p[0])), bot = most(pts.map((p) => p[0]));
  const bands = [];
  for (let y = bot; y > top - BAND; y -= BAND) {
    const ps = pts.filter((p) => p[0] <= y && p[0] > y - BAND);
    bands.push(ps.length ? [least(ps.map((p) => p[1])), most(ps.map((p) => p[2]))] : null);
  }
  // A run of bands' width minus its widest band's.
  const over = (B) => {
    const b = B.filter(Boolean);
    return b.length ? most(b.map((x) => x[1])) - least(b.map((x) => x[0])) - most(b.map((x) => x[1] - x[0])) : 0;
  };
  let stagger = 0;
  for (const w of [2, 4, 8, 16]) for (let i = 0; i < bands.length; i += w) stagger += over(bands.slice(i, i + w));
  // Each life's dots, and its own line as one run of points, top down.
  const dots = new Map(), line = new Map(), life = new Map(ns.map((n) => [n.id, n.life]));
  for (const n of ns) (dots.get(n.life) ?? dots.set(n.life, []).get(n.life)).push(n);
  for (const e of l.edges) if (e.kind === "life") { const k = life.get(e.from); (line.get(k) ?? line.set(k, []).get(k)).push(...e.P); }
  // What sits on each row, but each life's own dots and line: to find how
  // far a life's ends force it to lean.
  const row = new Map(), at = (y) => row.get(Math.round(y)) ?? row.set(Math.round(y), []).get(Math.round(y));
  for (const n of ns) { const p = l.at.get(n.id); at(p.y).push([p.x - n.lo, p.x + n.lo, n.life]); }
  for (const e of l.edges) for (const [x, y] of e.P) at(y).push([x - 1, x + 1, e.kind === "life" ? life.get(e.from) : null]);
  // How far a dot of life k must move to reach x, in the order its row has.
  const forced = (n, k, x) => {
    const p = l.at.get(n.id), others = at(p.y).filter((o) => o[2] !== k && (o[1] < p.x - n.lo || o[0] > p.x + n.lo));
    const lo = Math.max(-Infinity, ...others.filter((o) => o[1] < p.x).map((o) => o[1] + n.lo + GAP));
    const hi = Math.min(Infinity, ...others.filter((o) => o[0] > p.x).map((o) => o[0] - n.lo - GAP));
    return Math.max(0, lo - x, x - hi);
  };
  // Where a dot of life k can sit, in the order its row has.
  const room = (n, k) => {
    const p = l.at.get(n.id), others = at(p.y).filter((o) => o[2] !== k && (o[1] < p.x - n.lo || o[0] > p.x + n.lo));
    return [Math.max(-Infinity, ...others.filter((o) => o[1] < p.x).map((o) => o[1] + n.lo + GAP)), Math.min(Infinity, ...others.filter((o) => o[0] > p.x).map((o) => o[0] - n.lo - GAP))];
  };
  let tilt = 0, travel = 0, turns = 0, wig = 0, swap = 0;
  for (const [k, D] of dots) {
    if (D.length < LONG || D[0].light) continue;
    const xs = D.map((n) => l.at.get(n.id).x), m = Math.floor(D.length / 3), a = median(xs.slice(0, m)), b = median(xs.slice(-m));
    const must = Math.min(median(D.slice(0, m).map((n) => forced(n, k, b))), median(D.slice(-m).map((n) => forced(n, k, a))));
    // A step: a dot that its row pushes GAP or more past the dot before
    // it, the way the life leans. It forces the life to lean as far as that
    // dot's room is from the life's first third, wherever the step falls.
    const dir = Math.sign(b - a);
    let step = 0;
    for (let i = 1; i < D.length; i++) {
      const [lo, hi] = room(D[i], k), x = l.at.get(D[i - 1].id).x;
      if ((dir > 0 ? lo - x : x - hi) >= GAP) step = Math.max(step, dir > 0 ? lo - a : a - hi);
    }
    tilt = Math.max(tilt, Math.abs(b - a) - Math.max(must, step));
  }
  for (const [, P] of line) {
    P.sort((a, b) => a[1] - b[1]);
    const y0 = P[0][1], span = P.at(-1)[1] - y0;
    let dir = 0, end = P[0][0], run = 0;
    for (let i = 1; i < P.length; i++) {
      const x = P[i][0], f = (P[i][1] - y0) / span;
      run += Math.abs(x - P[i - 1][0]);
      if (dir * (x - end) >= 0) { if (dir || Math.abs(x - end) >= TURN) { dir ||= Math.sign(x - end); end = x; } }
      else if (Math.abs(x - end) >= TURN) { if (f > .1 && f < .9) turns++; dir = -dir; end = x; }
    }
    travel += run;
    wig += (run - Math.abs(P.at(-1)[0] - P[0][0])) / 2;
  }
  // Pairs of lifelines that swap sides while running within NEAR of each
  // other: the y-length of each such run, so a steep crossing adds little
  // and a long shallow X a lot.
  const xAt = [...line.values()].map((P) => new Map(P.map(([x, y]) => [Math.round(y), x])));
  for (let i = 0; i < xAt.length; i++) for (let j = i + 1; j < xAt.length; j++) {
    const d = [...xAt[i].keys()].filter((y) => xAt[j].has(y)).sort((a, b) => a - b).map((y) => [y, xAt[i].get(y) - xAt[j].get(y)]);
    for (let s = 0; s < d.length; s++) {
      if (Math.abs(d[s][1]) >= NEAR) continue;
      let e = s;
      while (e + 1 < d.length && Math.abs(d[e + 1][1]) < NEAR) e++;
      if (Math.sign(d[Math.max(s - 1, 0)][1]) * Math.sign(d[Math.min(e + 1, d.length - 1)][1]) < 0) swap += d[e][0] - d[s][0];
      s = e;
    }
  }
  const cross = l.edges.reduce((s, e) => s + e.gaps.length, 0);
  // Each line's reach past its ends, split at what is in the way of its
  // furthest-out point coming back in: a dot whose height spans the
  // point's y, or another line crossing that y, between the point and its
  // ends' side. What lies within GAP of that is forced; the rest isn't.
  const SEG = 16, segs = new Map();
  l.edges.forEach(({ P }, i) => {
    for (let j = 1; j < P.length; j++) {
      const [x0, y0] = P[j - 1], [x1, y1] = P[j];
      for (let b = Math.floor(Math.min(y0, y1) / SEG); b <= Math.floor(Math.max(y0, y1) / SEG); b++) (segs.get(b) ?? segs.set(b, []).get(b)).push([x0, y0, x1, y1, i]);
    }
  });
  const box = ns.map((n) => { const p = l.at.get(n.id); return [p.x - n.lo, p.x + n.lo, p.y - n.top, p.y + n.foot, n.id]; });
  const inWay = (_x, y, i, e) => {
    const xs = [];
    for (const [l0, r0, t, b, id] of box) if (y >= t && y <= b && id !== e.from && id !== e.to) xs.push([l0, r0]);
    for (const [x0, y0, x1, y1, k] of segs.get(Math.floor(y / SEG)) ?? []) {
      if (k === i || y < Math.min(y0, y1) || y > Math.max(y0, y1)) continue;
      const xc = y1 === y0 ? x0 : x0 + ((x1 - x0) * (y - y0)) / (y1 - y0);
      xs.push([xc - 1, xc + 1]);
    }
    return xs;
  };
  let outF = 0, outU = 0;
  l.edges.forEach((e, i) => {
    const { P } = e, lo = Math.min(P[0][0], P.at(-1)[0]), hi = Math.max(P[0][0], P.at(-1)[0]);
    let far = 0, x = 0, y = 0;
    for (const [px, py] of P) { const d = Math.max(lo - px, px - hi); if (d > far) [far, x, y] = [d, px, py]; }
    if (far < 0.5) return;
    // How far in the point can come before it meets something.
    const right = x > hi, ws = inWay(x, y, i, e);
    const stop = right
      ? Math.max(hi, ...ws.filter((w) => w[1] < x && w[1] > hi - GAP).map((w) => Math.min(x, w[1] + GAP)))
      : Math.min(lo, ...ws.filter((w) => w[0] > x && w[0] < lo + GAP).map((w) => Math.max(x, w[0] - GAP)));
    const f = right ? stop - hi : lo - stop;
    outF += f; outU += far - f;
  });
  return { extra: over(bands), stagger, tilt, travel, turns, wig, swap, cross, outF, outU, iters: l.iterations ?? NaN, ms };
}

// How far the nodes AREAS and EARLY both hold move sideways between the
// two layouts, once the later is shifted by their median move.
function moved(then, ns, layOut) {
  if (!then) return { moved: NaN, movedX: NaN };
  const a = layOut(then).at, b = layOut(ns).at, dx = [];
  for (const [id, p] of a) if (b.has(id)) dx.push(b.get(id).x - p.x);
  if (!dx.length) return { moved: NaN, movedX: NaN };
  const m = median(dx), d = dx.map((x) => Math.abs(x - m));
  return { moved: median(d), movedX: most(d) };
}
function median(xs) { const s = [...xs].sort((a, b) => a - b); return s[s.length >> 1]; }

const r = (v) => (Number.isNaN(v) ? "-" : String(Math.round(v)));
const cols = ["extra", "stagger", "tilt", "travel", "turns", "wig", "swap", "cross", "outF", "outU", ...(early ? ["moved", "movedX"] : []), "iters", "ms"];
const row = (name, get) => console.log([name.slice(0, 35).padEnd(36), ...cols.map((c) => outs.map((o) => r(get(o, c)).padStart(8)).join(""))].join(""));
console.log(["area".padEnd(36), ...cols.map((c) => outs.map((_, i) => `${c}${"AB"[i]}`.padStart(8)).join(""))].join(""));
areas.forEach((a, i) => row(a.name, (o, c) => o[i][c]));
const sum = (o, c) => (o.every((x) => Number.isNaN(x[c])) ? NaN : o.reduce((s, x) => s + (Number.isNaN(x[c]) ? 0 : x[c]), 0));
row("all", sum);
const [A, B] = outs;
// Bars any layout must meet on its own.
const own = (X) => areas.flatMap((a, i) => (X[i].tilt > SLACK ? [`${a.name} leans ${r(X[i].tilt)} px`] : []));
// Bars AFTER must meet against BEFORE.
const vs = (X, W) => [
  ...areas.flatMap((a, i) => [["extra", SLACK], ["turns", 2], ["wig", SLACK], ["outU", SLACK]].filter(([c, slack]) => X[i][c] > W[i][c] * 1.1 + slack).map(([c]) => `${a.name} ${c} ${r(W[i][c])} -> ${r(X[i][c])}`)),
  ...(sum(X, "travel") > sum(W, "travel") * 1.1 ? [`travel over all areas ${r(sum(W, "travel"))} -> ${r(sum(X, "travel"))} px`] : []),
  ...(sum(X, "extra") > (sum(W, "extra") * 2) / 3 ? [`extra width over all areas ${r(sum(W, "extra"))} -> ${r(sum(X, "extra"))} px, not cut by a third`] : []),
];
const say = (name, bad) => console.log(bad.length ? `\n${name} fails:\n  ${bad.join("\n  ")}` : `\n${name} passes.`);
const bad = B ? [...own(B), ...vs(B, A)] : own(A);
say(`A (${LAYOUTS[0]}), on its own`, own(A));
if (B) say(`B (${LAYOUTS[1]}), on its own and against A`, bad);
process.exit(bad.length ? 1 : 0);
