// node measure.mjs AREAS BEFORE AFTER
// Lays out each area of AREAS (from capture.mjs) with two copies of
// layout.js and prints, per area, how each does:
//   extra   area width minus its widest band's (bands BAND px tall, dots
//           and lines, not labels): how far something reaches past what
//           the widest section forces (property 1)
//   tilt    the largest unforced lean of a life with at least LONG dots:
//           the net sideways shift from the middle of its first third to
//           its last third's, so a bend at either end doesn't count, less
//           how far its row neighbours force it (property 2): either third
//           moved to the other's x, keeping its rows' order and GAP clear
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
//   out     lines' summed reach sideways past their two ends, px, forced
//           or not (property 16)
//   ms      layout time, the fastest of three
// It exits 1 if AFTER leaves a life leaning (tilt over SLACK in any area),
// doesn't halve the extra width over all areas, widens an area by more
// than SLACK, makes any area's turns, wig, swap or out worse by more than a
// tenth (and a little slack), or adds more than a tenth to travel, turns
// or crossings over all areas.
import { pathToFileURL } from "node:url";
import fs from "node:fs";

const BAND = 150, LONG = 10, SLACK = 24, TURN = 2, GAP = 4, NEAR = 24;
const [AREAS, ...LAYOUTS] = process.argv.slice(2);
const areas = JSON.parse(fs.readFileSync(AREAS, "utf8"));
const layOuts = [];
for (const f of LAYOUTS) layOuts.push((await import(pathToFileURL(f).href)).layOut);
// Each warmed up on every area first, so neither is timed cold.
for (const layOut of layOuts) for (const { ns } of areas) layOut(ns);
const outs = layOuts.map((layOut) => areas.map(({ ns }) => measure(ns, layOut)));

function measure(ns, layOut) {
  // The fastest of three, so a busy machine counts less.
  let l, ms = Infinity;
  for (let i = 0; i < 3; i++) { const t0 = performance.now(); l = layOut(ns); ms = Math.min(ms, performance.now() - t0); }
  // Width, band by band, from the present up.
  const pts = [];
  for (const n of ns) { const p = l.at.get(n.id); pts.push([p.y, p.x - n.lo, p.x + n.lo]); }
  for (const e of l.edges) for (const [x, y] of e.P) pts.push([y, x, x]);
  const top = Math.min(...pts.map((p) => p[0])), bot = Math.max(...pts.map((p) => p[0]));
  let L = Infinity, R = -Infinity, widest = 0;
  for (let y = bot; y > top - BAND; y -= BAND) {
    const ps = pts.filter((p) => p[0] <= y && p[0] > y - BAND);
    if (!ps.length) continue;
    const l0 = Math.min(...ps.map((p) => p[1])), r0 = Math.max(...ps.map((p) => p[2]));
    widest = Math.max(widest, r0 - l0); L = Math.min(L, l0); R = Math.max(R, r0);
  }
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
  let tilt = 0, travel = 0, turns = 0, wig = 0, swap = 0;
  for (const [k, D] of dots) {
    if (D.length < LONG || D[0].light) continue;
    const xs = D.map((n) => l.at.get(n.id).x), m = Math.floor(D.length / 3), a = median(xs.slice(0, m)), b = median(xs.slice(-m));
    const must = Math.min(median(D.slice(0, m).map((n) => forced(n, k, b))), median(D.slice(-m).map((n) => forced(n, k, a))));
    tilt = Math.max(tilt, Math.abs(b - a) - must);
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
  let out = 0;
  for (const { P } of l.edges) {
    const lo = Math.min(P[0][0], P.at(-1)[0]), hi = Math.max(P[0][0], P.at(-1)[0]);
    out += Math.max(0, ...P.map(([x]) => Math.max(lo - x, x - hi)));
  }
  return { extra: R - L - widest, tilt, travel, turns, wig, swap, cross, out, ms };
}
function median(xs) { const s = [...xs].sort((a, b) => a - b); return s[s.length >> 1]; }

const r = (v) => String(Math.round(v));
const cols = ["extra", "tilt", "travel", "turns", "wig", "swap", "cross", "out", "ms"];
const row = (name, get) => console.log([name.slice(0, 35).padEnd(36), ...cols.map((c) => outs.map((o) => r(get(o, c)).padStart(8)).join(""))].join(""));
console.log(["area".padEnd(36), ...cols.map((c) => outs.map((_, i) => `${c}${"AB"[i]}`.padStart(8)).join(""))].join(""));
areas.forEach((a, i) => row(a.name, (o, c) => o[i][c]));
const sum = (o, c) => o.reduce((s, x) => s + x[c], 0);
row("all", sum);
const [A, B] = outs, bad = [];
areas.forEach((a, i) => {
  if (B[i].tilt > SLACK) bad.push(`${a.name} leans ${r(B[i].tilt)} px`);
  if (B[i].extra > A[i].extra + SLACK) bad.push(`${a.name} reaches out ${r(A[i].extra)} -> ${r(B[i].extra)} px`);
  for (const [c, slack] of [["turns", 2], ["wig", SLACK], ["swap", SLACK], ["out", SLACK]]) if (B[i][c] > A[i][c] * 1.1 + slack) bad.push(`${a.name} ${c} ${r(A[i][c])} -> ${r(B[i][c])}`);
});
if (sum(B, "extra") > sum(A, "extra") / 2) bad.push(`extra width over all areas ${r(sum(A, "extra"))} -> ${r(sum(B, "extra"))} px, not halved`);
for (const c of ["travel", "turns", "cross"]) if (sum(B, c) > sum(A, c) * 1.1) bad.push(`${c} over all areas ${r(sum(A, c))} -> ${r(sum(B, c))}`);
console.log(bad.length ? `\nB (${LAYOUTS[1]}) fails:\n  ${bad.join("\n  ")}` : `\nB (${LAYOUTS[1]}) passes: every life upright, extra width halved, lines no less straight.`);
process.exit(bad.length ? 1 : 0);
