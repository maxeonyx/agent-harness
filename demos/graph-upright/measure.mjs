// node measure.mjs AREAS BEFORE AFTER
// Lays out each area of AREAS (from capture.mjs) with two copies of
// layout.js and prints, per area, how each does:
//   extra   area width minus its widest band's (bands BAND px tall, dots
//           and lines, not labels): how far something reaches past what
//           the widest section forces (property 1)
//   tilt    the largest net sideways shift of a life with at least LONG
//           dots, from the middle of its first third to its last third's,
//           so a bend at either end doesn't count (property 2)
//   travel  lifelines' summed sideways travel, px (property 5)
//   turns   lifelines' summed turns away from their ends: a life's line,
//           dot to dot, coming back TURN px or more sideways, outside its
//           first and last tenth, where a bend is allowed (property 6)
//   cross   crossings that get a gap (property 9)
//   out     lines' summed reach sideways past their two ends, px, forced
//           or not (property 16; reported, not judged)
//   ms      layout time, the fastest of three
// It exits 1 if AFTER leaves a life leaning (tilt over SLACK in any area),
// doesn't halve the extra width over all areas, widens an area by more
// than SLACK, or adds more than a tenth to travel, turns or crossings over
// all areas.
import { pathToFileURL } from "node:url";
import fs from "node:fs";

const BAND = 150, LONG = 10, SLACK = 24, TURN = 2;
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
  let tilt = 0, travel = 0, turns = 0;
  for (const [, D] of dots) {
    if (D.length < LONG || D[0].light) continue;
    const xs = D.map((n) => l.at.get(n.id).x), k = Math.floor(D.length / 3);
    tilt = Math.max(tilt, Math.abs(median(xs.slice(-k)) - median(xs.slice(0, k))));
  }
  for (const [, P] of line) {
    P.sort((a, b) => a[1] - b[1]);
    const y0 = P[0][1], span = P.at(-1)[1] - y0;
    let dir = 0, end = P[0][0];
    for (let i = 1; i < P.length; i++) {
      const x = P[i][0], f = (P[i][1] - y0) / span;
      travel += Math.abs(x - P[i - 1][0]);
      if (dir * (x - end) >= 0) { if (dir || Math.abs(x - end) >= TURN) { dir ||= Math.sign(x - end); end = x; } }
      else if (Math.abs(x - end) >= TURN) { if (f > .1 && f < .9) turns++; dir = -dir; end = x; }
    }
  }
  const cross = l.edges.reduce((s, e) => s + e.gaps.length, 0);
  let out = 0;
  for (const { P } of l.edges) {
    const lo = Math.min(P[0][0], P.at(-1)[0]), hi = Math.max(P[0][0], P.at(-1)[0]);
    out += Math.max(0, ...P.map(([x]) => Math.max(lo - x, x - hi)));
  }
  return { extra: R - L - widest, tilt, travel, turns, cross, out, ms };
}
function median(xs) { const s = [...xs].sort((a, b) => a - b); return s[s.length >> 1]; }

const r = (v) => String(Math.round(v));
const cols = ["extra", "tilt", "travel", "turns", "cross", "out", "ms"];
const row = (name, get) => console.log([name.slice(0, 35).padEnd(36), ...cols.map((c) => outs.map((o) => r(get(o, c)).padStart(8)).join(""))].join(""));
console.log(["area".padEnd(36), ...cols.map((c) => outs.map((_, i) => `${c}${"AB"[i]}`.padStart(8)).join(""))].join(""));
areas.forEach((a, i) => row(a.name, (o, c) => o[i][c]));
const sum = (o, c) => o.reduce((s, x) => s + x[c], 0);
row("all", sum);
const [A, B] = outs, bad = [];
areas.forEach((a, i) => {
  if (B[i].tilt > SLACK) bad.push(`${a.name} leans ${r(B[i].tilt)} px`);
  if (B[i].extra > A[i].extra + SLACK) bad.push(`${a.name} reaches out ${r(A[i].extra)} -> ${r(B[i].extra)} px`);
});
if (sum(B, "extra") > sum(A, "extra") / 2) bad.push(`extra width over all areas ${r(sum(A, "extra"))} -> ${r(sum(B, "extra"))} px, not halved`);
for (const c of ["travel", "turns", "cross"]) if (sum(B, c) > sum(A, c) * 1.1) bad.push(`${c} over all areas ${r(sum(A, c))} -> ${r(sum(B, c))}`);
console.log(bad.length ? `\nB (${LAYOUTS[1]}) fails:\n  ${bad.join("\n  ")}` : `\nB (${LAYOUTS[1]}) passes: every life upright, extra width halved, lines no less straight.`);
process.exit(bad.length ? 1 : 0);
