// Engraving: a copperplate plate from a natural-history book, 1750-1880.
//
// What it depicts. A plate of insects and a seed head as Moses Harris, Donovan or Curtis engraved
// them: specimens set out with air round each, a number under each figure, the plate number in the
// corner, all inside the plate mark the copper pressed into the cream paper. The text is the book's
// letterpress, so the column is plain paper by construction and the figures stand in the free space:
// down both margins on a wide window, in a row along the foot on a phone, under a thumbnail's quiet
// box. Moths are set as on a setting board, beetles in dorsal view, seed heads on their stalks.
//
// Who each agent is. Its place `at` picks one of six plates: its own sequence of specimens (tiger,
// hawk, emperor and geometer moths; stag, longhorn and chafer beetles; a dandelion clock or a poppy
// capsule) and its own hand-colouring, the pale wash a colourist laid over the printed lines: madder,
// Prussian blue, sap green, raw sienna, violet, verdigris, so agents in one area tell apart at a
// glance by colour as well as by what is on the plate. The seed moves every marking, the plate number
// and the drift of the clock's seeds, each from its own stream.
//
// Technique. Burin work, in Canvas 2D. Every tone is a family of lines whose width swells with
// darkness and lifts to nothing in the lights, each line one filled ribbon, a whole family one fill:
// radial lines from a wing's base, crossed by arcs where it is darkest; lines along an elytron and
// across a body, shaded as a dome lit from the upper left with a reflected light at the shadow's rim;
// stipple for the softest tones. The wash goes under the lines, a hair off register. Then the plate
// mark's bevel and the paper's grain.
//
// The tile is an engraver's ground: wavy lines, as a chart's water-lining or a plate's ruled sky,
// that swell and taper in drifting patches and break into flicks and dots where they fade, so nothing
// is ruled across the whole square. One shader, periodic by construction, cool grey on the map's paper.

import { kit } from "./theme.js";

const INK = "#2a2018";
const PAPER = "#f4efe3";
const MARGIN = "#f7f3ea";
const SERIF = "Playfair Display";
const TAU = Math.PI * 2;
const clamp = (x, a, b) => Math.min(b, Math.max(a, x));
const smooth = (a, b, x) => { const t = clamp((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
const bump = (x, c, w) => Math.exp(-(((x - c) / w) ** 2));

// A smooth curve through keys [[t, v], ...] (cubic Hermite with Catmull-Rom slopes).
function curve(keys) {
  const slope = (i) => { const a = keys[Math.max(0, i - 1)], b = keys[Math.min(keys.length - 1, i + 1)]; return (b[1] - a[1]) / (b[0] - a[0]); };
  return (t) => {
    let i = 0;
    while (i < keys.length - 2 && t > keys[i + 1][0]) i++;
    const [t0, v0] = keys[i], [t1, v1] = keys[i + 1], h = t1 - t0, u = clamp((t - t0) / h, 0, 1), u2 = u * u, u3 = u2 * u;
    return (2 * u3 - 3 * u2 + 1) * v0 + (u3 - 2 * u2 + u) * h * slope(i) + (-2 * u3 + 3 * u2) * v1 + (u3 - u2) * h * slope(i + 1);
  };
}

// One burin line: a ribbon along P ([x, y, ...]) whose half-width is H at each point, added to the
// current path, and lifted wherever it thins under a hair.
function ribbon(ctx, P, H, n) {
  for (let i = 0; i < n; ) {
    while (i < n && H[i] < 0.06) i++;
    let j = i;
    while (j < n && H[j] >= 0.06) j++;
    if (j - i >= 2) {
      const back = [];
      for (let k = i; k < j; k++) {
        const p = Math.max(i, k - 1), q = Math.min(j - 1, k + 1);
        const dx = P[2 * q] - P[2 * p], dy = P[2 * q + 1] - P[2 * p + 1], d = Math.hypot(dx, dy) || 1;
        const nx = (-dy / d) * H[k], ny = (dx / d) * H[k];
        if (k === i) ctx.moveTo(P[2 * k] + nx, P[2 * k + 1] + ny); else ctx.lineTo(P[2 * k] + nx, P[2 * k + 1] + ny);
        back.push(P[2 * k] - nx, P[2 * k + 1] - ny);
      }
      for (let k = back.length - 2; k >= 0; k -= 2) ctx.lineTo(back[k], back[k + 1]);
      ctx.closePath();
    }
    i = j;
  }
}

// A family of ni lines of nj steps: at(u, v, o) puts line u's point v (both in [0, 1]) in o as
// [x, y, spacing to the next line there]; tone(x, y, u, v) in [0, 1] sets its width. One fill.
const P = new Float32Array(1024), H = new Float32Array(512), O = [0, 0, 0];
function hatch(ctx, ni, nj, at, tone, gain = 0.5) {
  nj = Math.min(nj, 500);
  ctx.beginPath();
  for (let i = 0; i < ni; i++) {
    const u = ni > 1 ? i / (ni - 1) : 0.5;
    for (let j = 0; j <= nj; j++) {
      const v = j / nj;
      at(u, v, O);
      P[2 * j] = O[0]; P[2 * j + 1] = O[1];
      H[j] = O[2] * gain * clamp(tone(O[0], O[1], u, v), 0, 0.92);
    }
    ribbon(ctx, P, H, nj + 1);
  }
  ctx.fillStyle = INK;
  ctx.fill();
}

// Stipple: dots on a jittered grid of `step` over a box, each as big as rad(x, y) says. One fill.
function stipple(ctx, x0, y0, w, h, step, rad, r) {
  ctx.beginPath();
  for (let y = y0; y < y0 + h; y += step) for (let x = x0; x < x0 + w; x += step) {
    const px = x + (r() - 0.5) * step * 0.9, py = y + (r() - 0.5) * step * 0.9, q = rad(px, py);
    if (q > 0.14) { ctx.moveTo(px + q, py); ctx.arc(px, py, q, 0, TAU); }
  }
  ctx.fillStyle = INK;
  ctx.fill();
}

// The tone of a dome lit from the upper left at (dx, dy), each in the dome's radii: dark away from
// the light, a white highlight, and a reflected light along the rim on the shadow side.
const LX = -0.48, LY = -0.58, LZ = 0.66;
function dome(dx, dy, base = 0.8) {
  const r2 = dx * dx + dy * dy, z = Math.sqrt(Math.max(0, 1 - r2)), d = dx * LX + dy * LY + z * LZ;
  let t = base - 0.95 * Math.max(0, d) + 0.25 * Math.max(0, -d);
  t -= 0.3 * smooth(0.7, 0.98, r2) * Math.max(0, -(dx * LX + dy * LY)) / 0.76;
  if (d > 0.9) t -= (d - 0.9) * 8;
  return t;
}

// Fill a path with paper (hiding what lies under it), its hand-colouring a hair off register, then run.
function ground(ctx, path, wash, a) {
  ctx.fillStyle = PAPER; ctx.fill(path);
  if (!wash || a <= 0) return;
  ctx.save(); ctx.translate(0.5, 0.6);
  ctx.fillStyle = kit.alpha(wash, a); ctx.fill(path);
  ctx.strokeStyle = kit.alpha(wash, a * 0.6); ctx.lineWidth = 1.1; ctx.stroke(path);
  ctx.restore();
}
function outline(ctx, path, w) { ctx.strokeStyle = INK; ctx.lineWidth = w; ctx.lineJoin = "round"; ctx.stroke(path); }
function ellipse(x, y, rx, ry) { const p = new Path2D(); p.ellipse(x, y, rx, ry, 0, 0, TAU); return p; }
// The burin's spacing for a figure s px across: finer on a big figure, never finer than prints clean.
const spacing = (s, dpr) => clamp(s / 38, dpr > 1 ? 1.5 : 2, 2.7);

// An eyespot's rings at d, its distance from the centre over its radius (-1 outside it).
const eye = (d) => (d < 0.3 ? 0.86 : d < 0.44 ? 0.03 : d < 0.72 ? 0.56 : d < 1 ? 0.9 : d < 1.2 ? 0.03 : -1);

// The moths, set as on a setting board. A wing is a curve r(ψ) round its base, ψ from the costa (0)
// to the inner margin (1): fa is the costa's angle, fs the wing's spread, hl the hindwing's length;
// fc and hc a mark's place [ρ, ψ]; fore and hind the markings' tone at ρ (base to margin), ψ, and
// X, Y in wing lengths along and across the costa, with n the figure's noise and c the mark's X, Y.
const MOTHS = {
  tiger: {
    fa: -0.32, fs: 0.8, fk: [[0, 0.9], [0.07, 1], [0.45, 0.86], [0.72, 0.62], [0.9, 0.34], [1, 0.05]],
    ha: 0.18, hs: 1.12, hl: 0.74, hk: [[0, 0.66], [0.3, 0.78], [0.62, 0.72], [0.86, 0.48], [1, 0.06]],
    body: 0.085, abd: 0.6, ant: "fil",
    fore: (ρ, ψ, X, Y, n) => 0.05 + 0.78 * smooth(-0.05, 0.05, n.n2(X * 4.4, Y * 4.4) + 0.4 * n.n2(X * 9 + 3, Y * 9)) + 0.3 * (1 - ρ) ** 5,
    hind: (ρ, ψ, X, Y, n) => 0.04 + 0.35 * (1 - ρ) ** 4 + 0.85 * smooth(0.38, 0.48, n.n2(X * 5.5 + 11, Y * 5.5 - 4)) * smooth(0.3, 0.45, ρ),
  },
  hawk: {
    fa: -0.2, fs: 0.5, fk: [[0, 0.94], [0.05, 1], [0.35, 0.86], [0.7, 0.58], [0.88, 0.36], [1, 0.05]],
    ha: 0.3, hs: 0.95, hl: 0.5, hk: [[0, 0.7], [0.35, 0.8], [0.65, 0.7], [0.88, 0.42], [1, 0.06]],
    body: 0.12, abd: 0.78, ant: "club",
    fore: (ρ, ψ, X, Y, n) => {
      const q = ρ + 0.5 * ψ;
      return 0.26 + 0.42 * bump(q, 0.52, 0.05) + 0.5 * bump(q, 0.98, 0.06) - 0.2 * bump(q, 0.76, 0.08) + 0.4 * bump(ρ, 0.95, 0.07) * bump(ψ, 0, 0.25) + 0.25 * (1 - ρ) ** 3 + 0.06 * n.n2(X * 14, Y * 14);
    },
    hind: (ρ) => 0.1 + 0.56 * (1 - smooth(0.5, 0.6, ρ)) + 0.55 * smooth(0.85, 0.92, ρ),
  },
  emperor: {
    fa: -0.36, fs: 0.92, fk: [[0, 0.9], [0.08, 1], [0.4, 0.92], [0.7, 0.78], [0.9, 0.48], [1, 0.05]], fc: [0.52, 0.42],
    ha: 0.16, hs: 1.2, hl: 0.82, hk: [[0, 0.62], [0.3, 0.8], [0.6, 0.84], [0.85, 0.6], [1, 0.06]], hc: [0.5, 0.45],
    body: 0.1, abd: 0.52, ant: "comb",
    fore: (ρ, ψ, X, Y, n, c) => {
      const e = eye(Math.hypot(X - c[0], Y - c[1]) / 0.13);
      if (e >= 0) return e;
      return 0.28 + 0.5 * bump(ρ, 0.72 + 0.03 * Math.sin(ψ * 14), 0.025) + 0.3 * bump(ρ, 0.3 + 0.03 * Math.sin(ψ * 9), 0.03) - 0.16 * smooth(0.74, 0.78, ρ) * (1 - smooth(0.86, 0.9, ρ)) + 0.3 * smooth(0.9, 0.96, ρ) + 0.08 * n.n2(X * 10, Y * 10);
    },
    hind: (ρ, ψ, X, Y, n, c) => {
      const e = eye(Math.hypot(X - c[0], Y - c[1]) / 0.14);
      if (e >= 0) return e;
      return 0.3 + 0.5 * bump(ρ, 0.74 + 0.03 * Math.sin(ψ * 12), 0.025) - 0.16 * smooth(0.76, 0.8, ρ) * (1 - smooth(0.87, 0.9, ρ)) + 0.3 * smooth(0.9, 0.96, ρ) + 0.08 * n.n2(X * 10, Y * 10);
    },
  },
  geometer: {
    fa: -0.3, fs: 0.95, fk: [[0, 0.9], [0.08, 1], [0.42, 0.9], [0.72, 0.76], [0.9, 0.5], [1, 0.05]], fc: [0.44, 0.36],
    ha: 0.2, hs: 1.25, hl: 0.85, hk: [[0, 0.6], [0.3, 0.8], [0.62, 0.84], [0.86, 0.62], [1, 0.06]], hc: [0.4, 0.4],
    body: 0.06, abd: 0.55, ant: "comb",
    fore: (ρ, ψ, X, Y, n, c) => 0.08 + 0.75 * bump(ρ, 0.32 + 0.03 * Math.sin(ψ * 16), 0.024) + 0.8 * bump(ρ, 0.64 + 0.035 * Math.sin(ψ * 18 + 1), 0.024) + 0.8 * bump(Math.hypot(X - c[0], Y - c[1]), 0, 0.035) + 0.3 * bump(ρ, 0.94, 0.03) + 0.06 * n.n2(X * 20, Y * 20),
    hind: (ρ, ψ, X, Y, n, c) => 0.07 + 0.75 * bump(ρ, 0.52 + 0.03 * Math.sin(ψ * 16), 0.024) + 0.7 * bump(Math.hypot(X - c[0], Y - c[1]), 0, 0.03) + 0.25 * bump(ρ, 0.94, 0.03),
  },
};

// A moth s px across, its thorax at the origin, in the slot's wash.
function moth(ctx, f, s, wash, r, n, dpr) {
  const M = MOTHS[f.sp], L = (s * 0.5) / 0.99, sp = spacing(s, dpr);
  const wings = [
    { base: [0.05 * L, 0.05 * L], a: M.ha, spread: M.hs, len: M.hl * L, r: curve(M.hk), tone: M.hind, c: M.hc, wash, alpha: 0.5 },
    { base: [0.04 * L, -0.06 * L], a: M.fa, spread: M.fs, len: L, r: curve(M.fk), tone: M.fore, c: M.fc, wash: kit.mix(wash, "#dccaa4", 0.45), alpha: 0.42 },
  ];
  for (const W of wings) for (const side of [1, -1]) { ctx.save(); ctx.scale(side, 1); wing(ctx, W, sp, n); ctx.restore(); }
  body(ctx, M, L, sp, wash, r);
}

function wing(ctx, W, sp, n) {
  const [bx, by] = W.base, path = new Path2D();
  path.moveTo(bx, by);
  for (let i = 0; i <= 40; i++) { const ψ = i / 40, a = W.a + ψ * W.spread, rr = W.r(ψ) * W.len; path.lineTo(bx + rr * Math.cos(a), by + rr * Math.sin(a)); }
  path.closePath();
  ground(ctx, path, W.wash, W.alpha);
  let c = [0, 0];
  if (W.c) { const [ρ, ψ] = W.c, rr = ρ * W.r(ψ); c = [rr * Math.cos(ψ * W.spread), rr * Math.sin(ψ * W.spread)]; }
  let cρ = 0, cψ = 0, cX = 0, cY = 0;
  const tone = () => W.tone(cρ, cψ, cX, cY, n, c);
  const ni = Math.round((0.8 * W.len * W.spread) / sp) + 1, nj = Math.round(W.len / 1.4);
  ctx.save();
  ctx.clip(path);
  // Radial lines from the base, as the veins run.
  hatch(ctx, ni, nj, (u, v, o) => {
    cψ = 0.01 + 0.98 * u; cρ = v;
    const a = W.a + cψ * W.spread, R = W.r(cψ) * 1.03, rr = v * R * W.len;
    cX = (v * R * Math.cos(cψ * W.spread)); cY = (v * R * Math.sin(cψ * W.spread));
    o[0] = bx + rr * Math.cos(a); o[1] = by + rr * Math.sin(a); o[2] = Math.max(0.4, (rr * W.spread * 0.98) / (ni - 1));
  }, tone, 0.52);
  // Crossed by lines along the margin where the markings are darkest.
  const nk = Math.round(W.len / sp);
  hatch(ctx, nk, Math.round(nj * W.spread * 1.2), (u, v, o) => {
    cρ = 0.04 + 0.96 * u; cψ = v;
    const a = W.a + v * W.spread, R = W.r(v), rr = cρ * R * W.len;
    cX = cρ * R * Math.cos(v * W.spread); cY = cρ * R * Math.sin(v * W.spread);
    o[0] = bx + rr * Math.cos(a); o[1] = by + rr * Math.sin(a); o[2] = (R * W.len * 0.96) / (nk - 1);
  }, () => 1.7 * (tone() - 0.5), 0.5);
  ctx.restore();
  outline(ctx, path, 0.6);
}

// A moth's body: the abdomen in lines across it, the furred thorax and head in stipple, antennae.
function body(ctx, M, L, sp, wash, r) {
  const b = M.body * L, rx = b * 1.15, ry = b * 1.4, y0 = ry * 0.4, ab = M.abd * L;
  const half = (t) => b * 0.95 * Math.sin(Math.PI * (0.18 + 0.82 * t)) ** 0.7;
  const A = new Path2D();
  for (let i = 0; i <= 24; i++) A.lineTo(half(i / 24), y0 + (ab * i) / 24);
  for (let i = 24; i >= 0; i--) A.lineTo(-half(i / 24), y0 + (ab * i) / 24);
  A.closePath();
  ground(ctx, A, wash, 0.35);
  const na = Math.max(6, Math.round(ab / (sp * 0.9)));
  ctx.save(); ctx.clip(A);
  hatch(ctx, na, 14, (u, v, o) => {
    const hw = half(u), x = (2 * v - 1) * hw;
    o[0] = x; o[1] = y0 + u * ab + 0.3 * hw * (1 - (2 * v - 1) ** 2); o[2] = ab / (na - 1);
  }, (x, y, u, v) => dome(2 * v - 1, -0.15, 0.62) + 0.35 * ((u * 7) % 1 < 0.2 ? 1 : 0) + 0.25 * u, 0.5);
  ctx.restore();
  outline(ctx, A, 0.5);
  const hy = -ry - b * 0.35, T = ellipse(0, 0, rx, ry), Hd = ellipse(0, hy, b * 0.62, b * 0.55);
  for (const [path, cx, cy, ex, ey] of [[T, 0, 0, rx, ry], [Hd, 0, hy, b * 0.62, b * 0.55]]) {
    ground(ctx, path, wash, 0.3);
    ctx.save(); ctx.clip(path);
    stipple(ctx, cx - ex, cy - ey, 2 * ex, 2 * ey, sp * 0.62, (x, y) => sp * 0.34 * Math.sqrt(clamp(dome((x - cx) / ex, (y - cy) / ey, 0.72), 0, 1)), r);
    ctx.restore();
    outline(ctx, path, 0.45);
  }
  // Antennae.
  const len = (M.ant === "club" ? 0.36 : 0.46) * L, barbs = new Path2D();
  for (const side of [1, -1]) {
    const pts = [], hw = [];
    let x = side * b * 0.3, y = hy - b * 0.45;
    for (let i = 0; i <= 30; i++) {
      const t = i / 30, a = -Math.PI / 2 + side * (0.35 + 0.65 * t * t + (M.ant === "club" && t > 0.88 ? 2.2 * (t - 0.88) / 0.12 : 0));
      pts.push(x, y);
      hw.push(M.ant === "club" ? 0.32 + 0.55 * smooth(0.3, 0.85, t) * (1 - smooth(0.9, 1, t)) : 0.42 - 0.2 * t);
      if (M.ant === "comb" && i % 2 === 0 && t < 0.92) {
        const bl = len * (0.11 * (1 - t) + 0.02);
        for (const k of [1, -1]) { barbs.moveTo(x, y); barbs.lineTo(x + bl * Math.cos(a + k * 0.75), y + bl * Math.sin(a + k * 0.75)); }
      }
      x += (len / 30) * Math.cos(a); y += (len / 30) * Math.sin(a);
    }
    ctx.beginPath(); ribbon(ctx, pts, hw, pts.length / 2); ctx.fillStyle = INK; ctx.fill();
  }
  ctx.strokeStyle = INK; ctx.lineWidth = 0.4; ctx.stroke(barbs);
}

// A limb or horn: a ribbon from (x, y) through segments [angle, length, half-width at start, at end].
function limb(ctx, x, y, segs) {
  const pts = [x, y], hw = [segs[0][2]];
  for (const [a, l, h0, h1] of segs) {
    for (let i = 1; i <= 6; i++) { x += (l / 6) * Math.cos(a); y += (l / 6) * Math.sin(a); pts.push(x, y); hw.push(h0 + ((h1 - h0) * i) / 6); }
  }
  ribbon(ctx, pts, hw, hw.length);
  return [x, y];
}

// The beetles, in dorsal view: elytra ew wide (each) and el long, pronotum pw by pl, head hw by hl,
// in body lengths; mand the stag's mandibles; leg the legs' reach.
const BEETLES = {
  stag: { ew: 0.29, el: 0.52, pw: 0.27, pl: 0.19, hw: 0.25, hl: 0.12, mand: 0.32, ant: "elbow", leg: 1 },
  longhorn: { ew: 0.18, el: 0.62, pw: 0.15, pl: 0.16, hw: 0.12, hl: 0.1, mand: 0, ant: "long", leg: 1.1 },
  chafer: { ew: 0.3, el: 0.5, pw: 0.25, pl: 0.17, hw: 0.13, hl: 0.09, mand: 0, ant: "club", leg: 0.95 },
};

// A beetle about s px across its legs, its shoulders at the origin, head up.
function beetle(ctx, f, s, wash, r, n, dpr) {
  const K = BEETLES[f.sp], B = s * 0.82, sp = spacing(s, dpr), el = K.el * B, pl = K.pl * B, hl = K.hl * B;
  const ew = K.ew * B, pw = K.pw * B, hw = K.hw * B, hy = -pl - hl * 0.45, j = () => (r() - 0.5) * 0.2;
  // Legs and antennae first, under the body.
  ctx.beginPath();
  for (const side of [1, -1]) {
    ctx.save(); ctx.scale(side, 1);
    const g = K.leg * B, w = 0.03 * B;
    for (const [ax, ay, a1, a2, a3] of [[pw * 0.7, -pl * 0.35, -0.3, -0.8, -1.1], [ew * 0.85, 0.06 * B, 0.25, 0.65, 0.95], [ew * 0.8, 0.2 * B, 0.55, 1.05, 1.35]]) {
      const [tx, ty] = limb(ctx, ax, ay, [[a1 + j(), 0.17 * g, w * 0.75, w * 1.05], [a2 + j(), 0.18 * g, w * 0.55, w * 0.8], [a3, 0.03 * g, w * 0.3, w * 0.4], [a3, 0.03 * g, w * 0.4, w * 0.3], [a3, 0.03 * g, w * 0.4, w * 0.3], [a3, 0.04 * g, w * 0.4, w * 0.25]]);
      limb(ctx, tx, ty, [[a3 - 0.5, 0.03 * g, w * 0.25, 0.05]]); limb(ctx, tx, ty, [[a3 + 0.5, 0.03 * g, w * 0.25, 0.05]]);
    }
    const ax = hw * 0.75, ay = hy - hl * 0.3;
    if (K.ant === "long") {
      const segs = [];
      for (let i = 0; i < 11; i++) segs.push([-1.15 + 0.27 * i, 0.095 * B, w * 0.42 * (1 - i / 14), w * 0.3 * (1 - i / 14)]);
      limb(ctx, ax, ay, segs);
    } else if (K.ant === "elbow") {
      const [ex, ey] = limb(ctx, ax, ay, [[-0.35, 0.16 * B, w * 0.3, w * 0.3], [-1.25, 0.09 * B, w * 0.25, w * 0.25]]);
      for (const a of [-1.4, -0.9, -0.4]) limb(ctx, ex, ey, [[a, 0.05 * B, w * 0.32, w * 0.12]]);
    } else {
      const [ex, ey] = limb(ctx, ax, ay, [[-0.8, 0.1 * B, w * 0.25, w * 0.25]]);
      for (const a of [-1.2, -0.7, -0.2]) limb(ctx, ex, ey, [[a, 0.06 * B, w * 0.42, w * 0.3]]);
    }
    if (K.mand) {
      const [mx, my] = limb(ctx, hw * 0.45, hy - hl * 0.4, [[-1.05, K.mand * B * 0.4, w * 1.1, w * 0.9], [-1.55, K.mand * B * 0.35, w * 0.9, w * 0.6], [-2.15, K.mand * B * 0.3, w * 0.6, 0.06]]);
      limb(ctx, hw * 0.45 + 0.05 * B, hy - hl * 0.4 - K.mand * B * 0.55, [[-2.8, 0.07 * B, w * 0.5, 0.06]]);
      void mx; void my;
    }
    ctx.restore();
  }
  ctx.fillStyle = INK; ctx.fill();

  // Elytra: each its own dome, in lines along it with a stria in every other one, crossed in shadow.
  const prof = (t) => (t < 0.3 ? 0.88 + 0.12 * Math.sin((t / 0.3) * Math.PI / 2) : Math.sqrt(Math.max(0, 1 - ((t - 0.3) / 0.7) ** 2.4)));
  const E = new Path2D();
  for (let i = 0; i <= 30; i++) E.lineTo(ew * prof(i / 30), (el * i) / 30);
  for (let i = 30; i >= 0; i--) E.lineTo(-ew * prof(i / 30), (el * i) / 30);
  E.closePath();
  ground(ctx, E, wash, 0.55);
  ctx.save(); ctx.clip(E);
  const ni = Math.round(ew / sp) + 1, nj = Math.round(el / 1.4);
  for (const side of [1, -1]) {
    hatch(ctx, ni, nj, (u, v, o) => {
      const W = ew * prof(v); o[0] = side * W * (0.04 + 0.93 * u); o[1] = v * el; o[2] = Math.max(0.4, (W * 0.93) / (ni - 1));
    }, (x, y, u, v) => { const W = ew * prof(v); return dome((x - (side * W) / 2) / (W / 2 + 0.01), (v - 0.4) / 0.62, 0.66) + 0.12 * (Math.round(u * (ni - 1)) % 2); }, 0.55);
    const nk = Math.round(el / sp);
    hatch(ctx, nk, Math.round(ew / 1.4), (u, v, o) => {
      const W = ew * prof(u); o[0] = side * W * v; o[1] = u * el + 0.08 * ew * v * v; o[2] = el / (nk - 1);
    }, (x, y, u, v) => { const W = ew * prof(u); return 1.7 * (dome((x - (side * W) / 2) / (W / 2 + 0.01), (u - 0.4) / 0.62, 0.66) - 0.55); }, 0.5);
  }
  ctx.restore();
  outline(ctx, E, 0.6);
  ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(0, el * 0.98); ctx.strokeStyle = INK; ctx.lineWidth = 0.7; ctx.stroke();

  // Pronotum: a rounded shield narrowing to the head, lines along it.
  const Pn = new Path2D();
  for (let i = 0; i <= 48; i++) {
    const t = (i / 48) * TAU, c = Math.cos(t), sn = Math.sin(t), y = -pl / 2 + (pl / 2) * Math.sign(sn) * Math.abs(sn) ** 0.55;
    Pn.lineTo(pw * Math.sign(c) * Math.abs(c) ** 0.55 * (1 - 0.2 * (-y / pl)), y);
  }
  Pn.closePath();
  ground(ctx, Pn, wash, 0.4);
  ctx.save(); ctx.clip(Pn);
  const np = Math.round((2 * pw) / sp) + 1;
  hatch(ctx, np, Math.round(pl / 1.2), (u, v, o) => {
    const x = (2 * u - 1) * pw; o[0] = x * (1 + 0.1 * (1 - (2 * v - 1) ** 2)); o[1] = -v * pl; o[2] = (2 * pw) / (np - 1);
  }, (x, y) => dome(x / pw, (y + pl / 2) / (pl / 2), 0.7), 0.55);
  ctx.restore();
  outline(ctx, Pn, 0.6);

  // Head, stippled, with its eyes.
  const Hd = ellipse(0, hy, hw, hl * 0.62);
  ground(ctx, Hd, wash, 0.3);
  ctx.save(); ctx.clip(Hd);
  stipple(ctx, -hw, hy - hl, 2 * hw, 2 * hl, sp * 0.6, (x, y) => sp * 0.34 * Math.sqrt(clamp(dome(x / hw, (y - hy) / (hl * 0.62), 0.75), 0, 1)), r);
  ctx.restore();
  outline(ctx, Hd, 0.5);
  ctx.fillStyle = INK;
  for (const side of [1, -1]) { ctx.beginPath(); ctx.ellipse(side * hw * 0.86, hy, 0.035 * B, 0.03 * B, 0, 0, TAU); ctx.fill(); }
}

// A stalk from (x, y) down `len`, bending by `bend`, half-width w: lines along it, shaded as a stem.
function stalk(ctx, x, y, len, bend, w, wash, sp) {
  const at = (t) => [x + bend * Math.sin(t * Math.PI * 0.8), y + t * len], hw = (t) => w * (0.85 + 0.3 * t);
  const S = new Path2D();
  for (let i = 0; i <= 20; i++) { const [cx, cy] = at(i / 20); S.lineTo(cx + hw(i / 20), cy); }
  for (let i = 20; i >= 0; i--) { const [cx, cy] = at(i / 20); S.lineTo(cx - hw(i / 20), cy); }
  S.closePath();
  ground(ctx, S, wash, 0.5);
  const ni = Math.max(3, Math.round((2 * w) / sp) + 1);
  ctx.save(); ctx.clip(S);
  hatch(ctx, ni, Math.round(len / 2), (u, v, o) => { const [cx, cy] = at(v); o[0] = cx + (2 * u - 1) * hw(v); o[1] = cy; o[2] = (2 * hw(v)) / (ni - 1); }, (px, py, u) => dome(2 * u - 1, 0, 0.6), 0.55);
  ctx.restore();
  outline(ctx, S, 0.5);
}

// A dandelion clock s px across on a stalk `stem` long: each seed a beak to its pappus, those behind
// fainter, a gap where the wind took some, and a few drifting off.
function clock(ctx, f, s, stem, wash, r, n, dpr, out) {
  const R = s * 0.5, r0 = R * 0.08, sp = spacing(s, dpr);
  stalk(ctx, 0, r0 * 0.6, stem - r0 * 0.6, (r() - 0.5) * R * 0.25, Math.max(1.1, R * 0.045), wash, sp);
  const N = Math.round(clamp(R * 1.2, 40, 96)), tilt = 0.3;
  // The wind took seeds from the side facing out of the window (either side, in a row).
  const gap = (out ? (out > 0 ? 0 : Math.PI) : r() < 0.5 ? 0 : Math.PI) + (out > 0 ? -1 : 1) * (0.35 + r() * 0.35) * (out ? 1 : 0);
  const front = new Path2D(), back = new Path2D(), seeds = new Path2D();
  for (let i = 0; i < N; i++) {
    const z0 = 1 - (2 * (i + 0.5)) / N, rad = Math.sqrt(1 - z0 * z0), ph = i * 2.39996;
    let dx = rad * Math.cos(ph), dy = rad * Math.sin(ph) * Math.cos(tilt) - z0 * Math.sin(tilt), dz = rad * Math.sin(ph) * Math.sin(tilt) + z0 * Math.cos(tilt);
    if (Math.cos(Math.atan2(dy, dx) - gap) > 0.62 && dz < 0.6 && r() < 0.85) continue;
    const into = dz < 0 ? back : front, tx = dx * R * 0.78, ty = dy * R * 0.78;
    seeds.moveTo(dx * r0, dy * r0); seeds.lineTo(dx * (r0 + R * 0.12), dy * (r0 + R * 0.12));
    into.moveTo(dx * (r0 + R * 0.12), dy * (r0 + R * 0.12)); into.lineTo(tx, ty);
    // The pappus: an umbrella of bristles round the seed's direction, foreshortened.
    const ux = -dy, uy = dx, ul = Math.hypot(ux, uy) || 1, e1 = [ux / ul, uy / ul, 0], e2 = [dy * e1[2] - dz * e1[1], dz * e1[0] - dx * e1[2], dx * e1[1] - dy * e1[0]];
    for (let k = 0; k < 12; k++) {
      const b = (k / 12) * TAU + i, ca = Math.cos(1.05), sa = Math.sin(1.05);
      const bx = dx * ca + (e1[0] * Math.cos(b) + e2[0] * Math.sin(b)) * sa, by = dy * ca + (e1[1] * Math.cos(b) + e2[1] * Math.sin(b)) * sa;
      into.moveTo(tx, ty); into.lineTo(tx + bx * R * 0.24, ty + by * R * 0.24);
    }
  }
  // Drifting seeds, off the side the wind came from.
  for (let k = 0; k < (out ? 3 : 1); k++) {
    const a = gap + (r() - 0.5) * 0.6, d = R * (1.15 + 0.25 * k + r() * 0.1), x = d * Math.cos(a), y = d * Math.sin(a) - R * 0.2 * k, up = -Math.PI / 2 + (r() - 0.5) * 0.8;
    const tx = x + Math.cos(up) * R * 0.3, ty = y + Math.sin(up) * R * 0.3;
    seeds.moveTo(x, y); seeds.lineTo(x + Math.cos(up) * R * 0.1, y + Math.sin(up) * R * 0.1);
    front.moveTo(x, y); front.lineTo(tx, ty);
    for (let b = -1; b <= 1.01; b += 0.2) { front.moveTo(tx, ty); front.lineTo(tx + Math.cos(up + b * 1.2) * R * 0.2, ty + Math.sin(up + b * 1.2) * R * 0.2); }
  }
  const hair = dpr > 1 ? 0.3 : 0.45;
  ctx.strokeStyle = kit.alpha(INK, 0.4); ctx.lineWidth = hair; ctx.stroke(back);
  ctx.strokeStyle = INK; ctx.lineWidth = hair; ctx.stroke(front);
  ctx.strokeStyle = kit.mix(INK, wash, 0.3); ctx.lineWidth = Math.max(0.9, R * 0.045); ctx.lineCap = "round"; ctx.stroke(seeds); ctx.lineCap = "butt";
  const Rc = ellipse(0, 0, r0, r0 * 0.8);
  ground(ctx, Rc, wash, 0.6);
  ctx.save(); ctx.clip(Rc); stipple(ctx, -r0, -r0, 2 * r0, 2 * r0, sp * 0.5, (x, y) => sp * 0.3 * Math.sqrt(clamp(dome(x / r0, y / r0, 0.8), 0, 1)), r); ctx.restore();
}

// A poppy's capsule s px across on its stalk: an urn in lines down it, its crown of rays on top.
function poppy(ctx, f, s, stem, wash, r, n, dpr) {
  const cw = s * 0.32, ch = s * 0.8, sp = spacing(s, dpr), top = 0;
  const P = (t) => cw * (0.72 + 0.28 * Math.sin(Math.PI * Math.min(1, t * 1.1))) * (1 - 0.72 * smooth(0.7, 1, t));
  stalk(ctx, 0, ch * 0.95, stem - ch * 0.95, (r() - 0.5) * cw * 0.6, Math.max(1.1, cw * 0.1), wash, sp);
  const C = new Path2D();
  for (let i = 0; i <= 30; i++) C.lineTo(P(i / 30), top + (ch * i) / 30);
  for (let i = 30; i >= 0; i--) C.lineTo(-P(i / 30), top + (ch * i) / 30);
  C.closePath();
  ground(ctx, C, wash, 0.5);
  ctx.save(); ctx.clip(C);
  const ni = Math.round((2 * cw) / sp) + 1, nj = Math.round(ch / 1.4);
  hatch(ctx, ni, nj, (u, v, o) => { const w = P(v); o[0] = (2 * u - 1) * w; o[1] = top + v * ch; o[2] = Math.max(0.4, (2 * w) / (ni - 1)); },
    (x, y, u, v) => dome(2 * u - 1, (v - 0.45) / 0.62, 0.66) + 0.14 * (Math.round(u * (ni - 1)) % 3 === 0 ? 1 : 0), 0.55);
  const nk = Math.round(ch / sp);
  hatch(ctx, nk, Math.round(cw / 0.7), (u, v, o) => { const w = P(u); o[0] = (2 * v - 1) * w; o[1] = top + u * ch + 0.12 * w * (1 - (2 * v - 1) ** 2); o[2] = ch / (nk - 1); },
    (x, y, u, v) => 1.7 * (dome(2 * v - 1, (u - 0.45) / 0.62, 0.66) - 0.55), 0.5);
  ctx.restore();
  outline(ctx, C, 0.6);
  // The crown: a flat disc of rays, scalloped between them.
  const rays = 7 + Math.floor(r() * 4), rx = cw * 0.92, ry = cw * 0.26, Cr = new Path2D();
  for (let i = 0; i <= 72; i++) { const t = (i / 72) * TAU, k = 1 + 0.1 * Math.abs(Math.sin((t * rays) / 2)); Cr.lineTo(rx * k * Math.cos(t), top + ry * k * Math.sin(t)); }
  Cr.closePath();
  ground(ctx, Cr, wash, 0.35);
  ctx.beginPath();
  for (let i = 0; i < rays; i++) { const t = (i / rays) * TAU + 0.3; limb(ctx, 0, top, [[Math.atan2(ry * Math.sin(t), rx * Math.cos(t)), Math.hypot(rx * Math.cos(t), ry * Math.sin(t)) * 0.95, Math.max(0.5, cw * 0.05), 0.08]]); }
  ctx.fillStyle = INK; ctx.fill();
  outline(ctx, Cr, 0.55);
}

// The six plates: each its hand-colouring and its specimens, the first the plate's lead.
const mo = (sp) => ({ kind: "moth", sp }), be = (sp) => ({ kind: "beetle", sp }), se = (sp) => ({ kind: "seed", sp });
const PLATES = [
  { wash: "#b5525a", figs: [mo("tiger"), se("clock"), be("stag"), mo("geometer"), mo("hawk"), be("chafer")] }, // madder
  { wash: "#4f78a6", figs: [be("longhorn"), mo("emperor"), se("poppy"), mo("geometer"), be("chafer"), mo("hawk")] }, // Prussian blue
  { wash: "#6f9a4e", figs: [se("clock"), mo("hawk"), be("chafer"), mo("emperor"), mo("tiger"), be("stag")] }, // sap green
  { wash: "#c0803e", figs: [mo("emperor"), be("stag"), mo("geometer"), se("poppy"), be("longhorn"), mo("tiger")] }, // raw sienna
  { wash: "#8a68a8", figs: [mo("hawk"), be("chafer"), se("clock"), mo("tiger"), mo("emperor"), be("longhorn")] }, // violet
  { wash: "#3f9488", figs: [be("stag"), mo("geometer"), se("poppy"), mo("hawk"), be("longhorn"), mo("emperor")] }, // verdigris
];
// A figure's height over its width, and where its origin sits down that height.
const ASPECT = { moth: [0.66, 0.44], beetle: [1.2, 0.46], seed: [2.2, 0] };
const plateMargin = (w, h) => clamp(Math.min(w, h) * 0.016, 5, 14);
const labelSize = (s) => clamp(s * 0.12, 8, 12);

// Where each figure goes: down both margins on a wide window, along the foot on a narrow one or
// under a thumbnail's quiet box. Each { f, x, y, s, hgt, out } is its centre x, top, width, height,
// and which side of the window it faces (-1, 1, or 0 in a row).
function place(scene, plate) {
  const { w, h, quiet, column } = scene, tb = kit.textBox(scene), m = plateMargin(w, h), out = [];
  if (tb && tb.wide) {
    const sides = [[m, column.x - m, -1], [column.x + column.w, w - m - column.x - column.w, 1]];
    sides.forEach(([gx, gw, side], k) => {
      const gh = h - 2 * m, n = clamp(Math.round(gh / (gw * 1.7)), 1, 3), figs = plate.figs.filter((_, i) => i % 2 === k).slice(0, n);
      const sum = figs.reduce((a, f) => a + ASPECT[f.kind][0], 0);
      const s = Math.min(gw * 0.86, 230, (gh * 0.78) / (sum + n * 0.2)), lab = labelSize(s) * 1.8;
      const gap = (gh - sum * s - n * lab) / (n + 1);
      let y = m + gap;
      for (const f of figs) {
        const hgt = ASPECT[f.kind][0] * s;
        out.push({ f, x: gx + gw * (side < 0 ? 0.49 : 0.51), y, s, hgt, out: side });
        y += hgt + lab + gap;
      }
    });
  } else {
    const top = (tb ? tb.y + tb.h : quiet.y + quiet.h) + 4, fh = h - m - top - 2, fw = w - 2 * m;
    const n = fw / fh > 1.9 ? 3 : 2, figs = n === 3 ? [plate.figs[1], plate.figs[0], plate.figs[2]] : [plate.figs[0], plate.figs[1]];
    figs.forEach((f, i) => {
      const lab = labelSize(fh * 0.6) * 1.8, room = fh - lab;
      const s = Math.min((fw / n) * 0.8, (room * 0.94) / (f.kind === "seed" ? 1.5 : ASPECT[f.kind][0]));
      const hgt = f.kind === "seed" ? room - 2 : ASPECT[f.kind][0] * s;
      out.push({ f, x: m + (fw * (i + 0.5)) / n, y: top + (room - hgt) / 2, s, hgt, out: 0 });
    });
  }
  return out;
}

const roman = (k) => [[10, "X"], [9, "IX"], [5, "V"], [4, "IV"], [1, "I"]].reduce((s, [v, c]) => { while (k >= v) { s += c; k -= v; } return s; }, "");

function paint(ctx, scene) {
  const { w, h, dpr, stream, at, noise } = scene, plate = PLATES[Math.floor(at * PLATES.length + 1e-6) % PLATES.length], m = plateMargin(w, h);
  ctx.fillStyle = MARGIN; ctx.fillRect(0, 0, w, h);
  ctx.fillStyle = PAPER; ctx.fillRect(m, m, w - 2 * m, h - 2 * m);
  place(scene, plate).forEach((F, i) => {
    const r = stream(`fig${i}`), ox = r() * 100, oy = r() * 100, n = { n2: (x, y) => noise.n2(x + ox, y + oy) };
    ctx.save();
    const { f, x, y, s, hgt } = F;
    if (f.kind === "moth") { ctx.translate(x, y + hgt * ASPECT.moth[1]); moth(ctx, f, s, plate.wash, r, n, dpr); }
    else if (f.kind === "beetle") { ctx.translate(x, y + hgt * ASPECT.beetle[1]); ctx.rotate((r() - 0.5) * 0.12); beetle(ctx, f, s, plate.wash, r, n, dpr); }
    else if (f.sp === "clock") { ctx.translate(x, y + s * 0.5); clock(ctx, f, s, hgt - s * 0.5, plate.wash, r, n, dpr, F.out); }
    else { ctx.translate(x, y + s * 0.08); poppy(ctx, f, s, hgt - s * 0.08, plate.wash, r, n, dpr); }
    ctx.restore();
    const ls = labelSize(s);
    ctx.font = `${ls}px "${SERIF}"`; ctx.textAlign = "center"; ctx.fillStyle = INK;
    ctx.fillText(String(i + 1), x, y + hgt + ls * 1.35);
  });
  // The plate's number, top right, as the engraver cut it.
  const ps = clamp(Math.min(w, h) * 0.016, 8, 12);
  ctx.font = `${ps}px "${SERIF}"`; ctx.textAlign = "right"; ctx.fillStyle = INK;
  ctx.fillText(`Pl. ${roman(1 + Math.floor(stream("plate")() * 39))}.`, w - m - ps * 0.8, m + ps * 1.5);
  // The plate mark: the copper's bevel pressed into the paper, its shadow on the top and left walls.
  ctx.lineWidth = 1.2;
  ctx.strokeStyle = kit.alpha(INK, 0.17);
  ctx.beginPath(); ctx.moveTo(m + 0.6, h - m); ctx.lineTo(m + 0.6, m + 0.6); ctx.lineTo(w - m, m + 0.6); ctx.stroke();
  ctx.strokeStyle = "rgba(255,255,255,0.85)";
  ctx.beginPath(); ctx.moveTo(m + 1, h - m - 0.6); ctx.lineTo(w - m - 0.6, h - m - 0.6); ctx.lineTo(w - m - 0.6, m + 1); ctx.stroke();
  ctx.strokeStyle = kit.alpha(INK, 0.07); ctx.lineWidth = 0.8; ctx.strokeRect(m - 0.4, m - 0.4, w - 2 * m + 0.8, h - 2 * m + 0.8);
  kit.grain(ctx, w, h, 0.05, `engraving:${scene.seed}`);
}

// The tile's engraver's ground: wavy lines, N to the square, swelling and tapering in drifting
// patches and breaking into flicks and dots as they fade. Every frequency a whole number of turns
// across the square, so it repeats exactly.
const TILE_FRAG = `#extension GL_OES_standard_derivatives : enable
precision highp float;
uniform vec2 u_res;
uniform float u_k, u_size;
uniform vec3 u_paper, u_ink;
const float N = 40.0, TAU = 6.2831853;
float field(vec2 q) {
  return N * q.y / TAU + 0.9 * sin(2.0 * q.x + 1.3 * sin(q.y + 0.4) + 0.7) + 0.45 * sin(3.0 * q.x - q.y + 2.1) + 0.3 * sin(5.0 * q.x + 2.0 * q.y + 4.0);
}
float hash(float n) { return fract(sin(n * 12.9898) * 43758.5453); }
void main() {
  // Shifted so the square's edges cross the patches where they are thinnest.
  vec2 p = gl_FragCoord.xy / u_k + vec2(352.0, 416.0), q = p / u_size * TAU;
  float phi = field(q), g = max(fwidth(phi), 1e-4);
  float idx = mod(floor(phi + 0.5), N), d = abs(fract(phi + 0.5) - 0.5) / g;
  float e = 0.55 * sin(q.x + 0.9 * sin(q.y + 1.0) + 0.4) + 0.45 * sin(2.0 * q.y - q.x + 2.3) + 0.25 * sin(3.0 * q.x + 2.0 * q.y + 0.8 + 0.5 * hash(idx));
  float env = smoothstep(0.05, 0.8, e);
  float hw = u_k * 0.6 * env;
  float cover = clamp(hw - d + 0.5, 0.0, 1.0) * step(0.02, env);
  float t = fract(p.x / u_size * 72.0 + hash(idx + 7.0)), duty = mix(0.22, 1.02, smoothstep(0.12, 0.55, env));
  cover *= smoothstep(duty, duty - 0.08, t);
  gl_FragColor = vec4(mix(u_paper, u_ink, cover), 1.0);
}`;

function tile(ctx, { size, dpr, paper, kit: k }) {
  const f = (hex) => k.rgb(hex).map((v) => v / 255);
  const img = k.shader(TILE_FRAG, size * dpr, size * dpr, { u_k: dpr, u_size: size, u_paper: f(paper), u_ink: f(k.fromOklch(0.82, 0.02, 245)) });
  // Drawn pixel for pixel: smoothing would shift it a fraction of a pixel and show the repeat.
  ctx.imageSmoothingEnabled = false;
  if (img) ctx.drawImage(img, 0, 0, size, size);
  else { ctx.fillStyle = paper; ctx.fillRect(0, 0, size, size); }
}

export default {
  name: "engraving",
  about: "A copperplate natural-history plate: moths, beetles and seed heads engraved in the margins, hand-coloured.",
  display: { family: SERIF, files: ["font-playfair-display.woff2"], weights: "400 900", bold: 700, axes: null },
  palette: {
    paper: PAPER, tint: "#ebe4d5", line: "#dcd3c2",
    ink: "#1c1610", body: "#4a4036", muted: "#6f6457",
    accent: "#2d4a6b", figure: ["#3d5f86", "#9c3f3c", "#4f6e3c", "#8a5a2c"], cover_ink: "#15100b", cover_body: "#4a4036",
  },
  // Madder, Prussian blue, sap green, raw sienna, violet, verdigris.
  slots: [0, 1 / 6, 2 / 6, 3 / 6, 4 / 6, 5 / 6],
  paint,
  tile,
};
