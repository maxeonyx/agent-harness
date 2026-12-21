// node replay.mjs AREAS TODAY OUT [--samples N] [AREA...]
// node replay.mjs AREAS TODAY OUT --draw STEP AREA
// Replays each area of Max's map (AREAS, capture.mjs's nodes at the
// snapshot) as it grew, and lays out every step with today's layout (TODAY,
// a copy of layout.js) and with the composition (composed.js), so each
// append and each finish has a cost and a count of what moved.
//
// A step is one instant of the area's history: every node that began then
// joins (after what it depends on; a node with no times joins with its
// latest dependency) and every leg that ended then leaves the present. A
// leg is live from its start to its end; any other node is as it is at the
// snapshot. Each node keeps its size at the snapshot, so a leg live in the
// past is drawn the size of the dot it became (its label and blob are not
// measured): the steps' shapes and rows are right, their widths roughly.
//
// The composition runs on one Composer through every step, as the page
// would, timed in its stages; today's layout from scratch, as the page
// does, at N steps evenly spread (default 120, every step for an area of
// fewer steps), each with the step before it, since it takes seconds at
// the snapshot's size. For each, between a step and the one before it,
// over the nodes both hold:
//   moved   nodes that moved over 1 px once the whole is shifted by the
//           median move (x and y)
//   movedX, movedY  the same, across and down alone: down is mostly the
//           rows' heights (a gap that grows moves what is below it)
//   offRow  nodes whose move down differs by over 1 px from the median
//           of their old row's: what moved down other than a row sliding
//           whole
//   grew    how much taller the whole got, in px (shorter if negative):
//           what a view held on the present sees the top of the past do
//   bent    nodes whose sideways move differs by over 1 px from their own
//           life's first node's: their lifeline changed shape, not merely
//           slid
// and for the composition, blocks recomposed and the nodes in them, and
// nodes of the past whose row changed. Writes OUT/replay-<area>.json, one
// entry a step, and prints a summary by size.
//
// With --draw, it writes instead the composition of the area before step
// STEP beside it after, at one scale: OUT/flip-<area>-<STEP>-whole.svg,
// both whole and aligned at the present (as the view that follows the band
// shows them), and -detail.svg, a window held on what stayed nearest the
// top of the life that moved furthest across. The nodes that moved across and the lines
// between them are purple on both sides; what joined is ringed.
import fs from "node:fs";
import { pathToFileURL } from "node:url";
import { Composer, LIFE, LINE, project } from "./composed.js";

const args = process.argv.slice(2);
const opt = (name) => { const i = args.indexOf(name); return i < 0 ? null : args.splice(i, 2)[1]; };
const SAMPLES = +(opt("--samples") ?? 120);
const DRAW = opt("--draw");
const [AREAS, TODAY, OUT, ...named] = args;
const { layOut: today } = await import(pathToFileURL(TODAY).href);
const areas = JSON.parse(fs.readFileSync(AREAS, "utf8")).filter((a) => a.ns.length > 1 && (!named.length || named.some((n) => a.name.startsWith(n))));
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");

// The area at each step: [{ T, ns, joined, ended }].
function history(ns) {
  const at = new Map(), end = new Map();
  for (const n of ns) {
    let a = n.time?.[0] ?? -Infinity;
    for (const d of n.deps) if (at.has(d)) a = Math.max(a, at.get(d));
    at.set(n.id, a);
    end.set(n.id, n.kind === "leg" && n.time?.[1] != null ? n.time[1] : Infinity);
  }
  const Ts = [...new Set([...at.values(), ...[...end.values()].filter(Number.isFinite)])].sort((a, b) => a - b);
  const last = new Map();
  return Ts.map((T) => {
    const out = [];
    let joined = 0, ended = 0;
    for (const n of ns) {
      if (at.get(n.id) > T) continue;
      const live = n.kind === "leg" && n.time ? (end.get(n.id) === Infinity ? n.now : T < end.get(n.id)) : n.now;
      const open = n.kind === "leg" && n.time && T < end.get(n.id);
      const was = last.get(n.id);
      if (!was) joined++;
      else if (was.now && !live) ended++;
      const m = was && was.now === live && (was.time?.[1] === null) === !!open ? was : { ...n, now: live, time: n.time && (open ? [n.time[0], null] : n.time) };
      last.set(n.id, m);
      out.push(m);
    }
    return { T, ns: out, joined, ended };
  });
}

// What moved between two layouts' places, over the nodes both hold.
function moved(a, b, lifeOf) {
  const ids = [...a.keys()].filter((id) => b.has(id));
  const ys = (m) => [...m.values()].map((q) => q.y), grew = Math.max(...ys(b)) - Math.min(...ys(b)) - (Math.max(...ys(a)) - Math.min(...ys(a)));
  if (!ids.length) return { moved: 0, movedX: 0, movedY: 0, offRow: 0, grew, bent: 0 };
  const dx = ids.map((id) => b.get(id).x - a.get(id).x), dy = ids.map((id) => b.get(id).y - a.get(id).y);
  const mx = median(dx), my = median(dy), ref = new Map(), row = new Map();
  ids.forEach((id, i) => { const y = Math.round(a.get(id).y); if (!row.has(y)) row.set(y, []); row.get(y).push(dy[i]); });
  const rowDy = new Map([...row].map(([y, d]) => [y, median(d)]));
  const offRow = ids.filter((id, i) => Math.abs(dy[i] - rowDy.get(Math.round(a.get(id).y))) > 1).length;
  let m = 0, mX = 0, mY = 0, bent = 0;
  ids.forEach((id, i) => {
    const x = Math.abs(dx[i] - mx) > 1, y = Math.abs(dy[i] - my) > 1;
    if (x || y) m++;
    if (x) mX++;
    if (y) mY++;
    const life = lifeOf(id);
    if (!ref.has(life)) ref.set(life, dx[i]);
    if (Math.abs(dx[i] - ref.get(life)) > 1) bent++;
  });
  return { moved: m, movedX: mX, movedY: mY, offRow, grew, bent };
}

// Steps STEP-1 and STEP of an area, composed, side by side (see the top).
function draw(area, step) {
  const steps = history(area.ns), sides = [steps[step - 1].ns, steps[step].ns].map((ns) => ({ ns, ...project(ns) }));
  const [A, B] = sides, ids = [...A.at.keys()].filter((id) => B.at.has(id));
  const mx = median(ids.map((id) => B.at.get(id).x - A.at.get(id).x)), my = median(ids.map((id) => B.at.get(id).y - A.at.get(id).y));
  const across = new Set(ids.filter((id) => Math.abs(B.at.get(id).x - A.at.get(id).x - mx) > 1));
  const joined = new Set([...B.at.keys()].filter((id) => !A.at.has(id)));
  // The window: both sides whole, at one scale, aligned at the present (y 0)
  // as the view that follows the band would show them.
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const s of sides) for (const q of s.at.values()) { x0 = Math.min(x0, q.x); x1 = Math.max(x1, q.x); y0 = Math.min(y0, q.y); y1 = Math.max(y1, q.y); }
  // The detail: a window held on what stayed nearest the top of the life
  // that moved furthest across, so that life is seen to move.
  const far = [...across].reduce((f, id) => (Math.abs(B.at.get(id).x - A.at.get(id).x) > Math.abs(B.at.get(f).x - A.at.get(f).x) ? id : f));
  const lifeOf = new Map(B.ns.map((n) => [n.id, n.life])), mine = [...across].filter((id) => lifeOf.get(id) === lifeOf.get(far));
  const top = mine.reduce((t, id) => (A.at.get(id).y < A.at.get(t).y ? id : t));
  const d2 = (id) => Math.hypot(A.at.get(id).x - A.at.get(top).x, A.at.get(id).y - A.at.get(top).y);
  const still = ids.filter((id) => !across.has(id)).reduce((n, id) => (d2(id) < d2(n) ? id : n));
  const M = 80, DW = 1600, DH = 1800, size = (h) => Math.max(18, h / 350);
  /** @type {Record<string, [number, number, number, number][]>} */
  const views = {
    whole: sides.map(() => [x0 - M, y0 - M, x1 - x0 + 2 * M, y1 - y0 + 2 * M]),
    detail: sides.map((s) => [s.at.get(still).x - DW / 2, s.at.get(still).y - 400, DW, DH]),
  };
  const half = (s, k, [vx, vy, w, h]) => {
    const by = new Map(s.ns.map((n) => [n.id, n]));
    const purple = "#9b59b6", out = [];
    for (const [key, r] of s.lines) {
      const [from, to] = key.split(">"), hot = across.has(from) && across.has(to);
      const c = hot ? purple : r.colour, dash = r.dashed ? ` stroke-dasharray="4 3"` : "";
      out.push(r.W ? `<path d="${r.d}" fill="${c}"/>` : `<path d="${r.d}" fill="none" stroke="${c}" stroke-width="${LIFE}"${dash}/>`);
    }
    for (const [id, q] of s.at) {
      const n = by.get(id), c = across.has(id) ? purple : LINE[n.end ?? n.line] ?? LINE.ink;
      out.push(`<circle cx="${q.x}" cy="${q.y}" r="${n.r}" fill="${c}"/>`);
      if (k === 1 && joined.has(id)) out.push(`<circle cx="${q.x}" cy="${q.y}" r="${n.r + 6}" fill="none" stroke="#222" stroke-width="2"/>`);
    }
    const tall = Math.round(-Math.min(...[...s.at.values()].map((q) => q.y)));
    const ended = steps[step].ended ? `, ${steps[step].ended} ended` : "";
    const what = k ? [`After: ${joined.size} joined${ended}`, `${across.size} moved across`, `${tall} px tall`] : [`Before: step ${step - 1}`, `${s.ns.length} nodes`, `${tall} px tall`];
    const fs = size(h), head = 3.8 * fs, text = what.map((t, i) => `<text x="${fs / 2}" y="${(i + 1.1) * fs * 1.15}" font-family="sans-serif" font-size="${fs}" fill="#333">${t}</text>`).join("");
    return `<g transform="translate(${k * (w + 20)},0)"><rect width="${w}" height="${h + head}" fill="#fbfaf7"/>${text}`
      + `<svg y="${head}" width="${w}" height="${h}" viewBox="${vx} ${vy} ${w} ${h}">${out.join("")}</svg></g>`;
  };
  for (const [name, vb] of Object.entries(views)) {
    const [, , w, h] = vb[0], head = 3.8 * size(h);
    const file = `${OUT}/flip-${slug(area.name)}-${step}-${name}.svg`;
    fs.writeFileSync(file, `<svg xmlns="http://www.w3.org/2000/svg" width="${2 * w + 20}" height="${h + head}"><rect width="100%" height="100%" fill="#fff"/>${sides.map((s, k) => half(s, k, vb[k])).join("")}</svg>`);
    console.log(`${file}: ${Math.round(2 * w + 20)} × ${Math.round(h + head)} px`);
  }
  console.log(`${across.size} across, ${joined.size} joined; median move ${mx.toFixed(1)}, ${my.toFixed(1)}; the detail holds ${still} still, by ${top}, ${mine.length} of whose life's nodes moved across`);
}
function median(xs) { const s = [...xs].sort((a, b) => a - b); return s[s.length >> 1]; }
const q = (xs, p) => { if (!xs.length) return NaN; const s = [...xs].sort((a, b) => a - b); return s[Math.min(s.length - 1, Math.floor(p * s.length))]; };

fs.mkdirSync(OUT, { recursive: true });
if (DRAW) { draw(areas[0], +DRAW); process.exit(0); }
for (const area of areas) {
  const steps = history(area.ns), life = new Map(area.ns.map((n) => [n.id, n.life]));
  const lifeOf = (id) => life.get(id);
  const every = Math.max(1, Math.floor(steps.length / SAMPLES));
  const c = new Composer();
  let prevC = null, prevPast = null, prevPp = -1;
  const rows = [];
  for (const [i, s] of steps.entries()) {
    c.apply(s.ns);
    const t0 = performance.now();
    c.ruler();
    const ruler = performance.now() - t0;
    const at = new Map(c.order.map((v) => [v.id, { x: v.x, y: v.y }]));
    const past = new Map(c.order.filter((v) => !v.band).map((v) => [v.id, v.rank]));
    /** @type {any} */
    const row = { i, T: s.T, n: s.ns.length, joined: s.joined, ended: s.ended, deepened: c.Pp > prevPp && i > 0,
      composed: { ...c.stats, ruler, total: c.stats.structure + c.stats.rank + c.stats.compose + c.stats.place + ruler, rerowed: prevPast ? [...past].filter(([id, r]) => prevPast.has(id) && prevPast.get(id) !== r).length : 0, ...(prevC ? moved(prevC, at, lifeOf) : { moved: 0, movedX: 0, movedY: 0, offRow: 0, grew: 0, bent: 0 }) } };
    if (i > 0 && (i % every === 0 || i === steps.length - 1)) {
      const before = today(steps[i - 1].ns).at;
      const t1 = performance.now();
      const after = today(s.ns).at;
      row.today = { ms: performance.now() - t1, ...moved(before, after, lifeOf) };
      const t2 = performance.now();
      c.laid();
      row.composed.route = performance.now() - t2;
    }
    rows.push(row);
    prevC = at; prevPast = past; prevPp = c.Pp;
  }
  // The incremental composition ends where a fresh one does.
  const fresh = new Composer().apply(steps.at(-1).ns);
  fresh.ruler();
  const differ = c.order.filter((v) => { const f = fresh.V.get(v.id); return Math.abs(f.x - v.x) > 1e-9 || Math.abs(f.y - v.y) > 1e-9; }).length;
  fs.writeFileSync(`${OUT}/replay-${slug(area.name)}.json`, JSON.stringify(rows));
  console.log(`\n${area.name}: ${area.ns.length} nodes, ${steps.length} steps, today's layout at ${rows.filter((r) => r.today).length}; the composition after every step ends ${differ ? `DIFFERENT from a fresh one at ${differ} nodes` : "the same as a fresh one"}`);
  const f = (v) => (Number.isNaN(v) ? "-" : v < 10 ? v.toFixed(2) : String(Math.round(v)));
  const line = (label, xs) => `${label} ${f(q(xs, 0.5))}/${f(q(xs, 0.95))}/${f(Math.max(...xs))}`;
  const sizes = [0, 0.25, 0.5, 0.75, 1].map((p) => Math.round(p * area.ns.length));
  /** @type {[string, (r: any) => boolean][]} */
  const kinds = [["appends", (r) => r.joined > 0 && r.ended === 0], ["finishes", (r) => r.ended > 0], ["deepenings", (r) => r.deepened]];
  for (const [kind, pick] of kinds) {
    console.log(`  ${kind} (median/p95/max):`);
    for (let k = 0; k + 1 < sizes.length; k++) {
      const R = rows.filter((r) => r.i > 0 && pick(r) && r.n > sizes[k] && r.n <= sizes[k + 1]);
      if (!R.length) continue;
      const T = R.filter((r) => r.today), C = R.map((r) => r.composed);
      console.log(`    ${String(sizes[k] + 1).padStart(5)}-${String(sizes[k + 1]).padEnd(5)} ${String(R.length).padStart(4)} steps | today (${T.length}): ${line("ms", T.map((r) => r.today.ms))}  ${line("movedX", T.map((r) => r.today.movedX))}  ${line("movedY", T.map((r) => r.today.movedY))}  ${line("offRow", T.map((r) => r.today.offRow))}  ${line("|grew|", T.map((r) => Math.abs(r.today.grew)))}  ${line("bent", T.map((r) => r.today.bent))} | composed: ${line("ms", C.map((x) => x.total))}  ${line("blocks", C.map((x) => x.blocks))}  ${line("movedX", C.map((x) => x.movedX))}  ${line("movedY", C.map((x) => x.movedY))}  ${line("offRow", C.map((x) => x.offRow))}  ${line("|grew|", C.map((x) => Math.abs(x.grew)))}  ${line("bent", C.map((x) => x.bent))}  ${line("rerowed", C.map((x) => x.rerowed))}`);
    }
  }
  const C = rows.slice(1).map((r) => r.composed);
  console.log(`  composition's stages over every step (median/p95/max ms): ${["structure", "rank", "compose", "place", "ruler"].map((k) => line(k, C.map((x) => x[k]))).join("  ")}  ${line("route (sampled)", C.filter((x) => x.route !== undefined).map((x) => x.route))}`);
}
