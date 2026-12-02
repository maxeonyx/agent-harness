// Deco: stepped towers against a rising sun, in gold line on polished lacquer, as a Paris lacquer
// screen or a 1930 skyscraper poster has them.
//
// What it depicts. Art Deco, 1925-35: Jean Dunand's lacquer and the skyline poster. A ground of deep
// polished lacquer, lit from within round its sun and crossed by one broad soft reflection, and on it,
// inlaid in metal, a sun whose rays fan out (long hairlines between short wedges, over faceted
// lacquer) and stepped towers with their setbacks, nested piers and crowns: a needle, Chrysler's
// terraced arches, a fan, a stepped finial. Every line is crisp, as metal set in lacquer.
//
// Where it stands. The art keeps to the window's free space, its well, and is sized to it; the text's
// column is bare lacquer. A window with gutters makes each gutter a tall well: a tower rising from the
// foot, its crown against the sun and the rays above it, the two gutters mirrored like the leaves of a
// screen round the panel the text lies on, each tower lit from that panel. A narrow window (a phone)
// makes a frieze at its foot: the sun on a ground rule behind a tower, a ziggurat or twin towers, and
// a skyline stepping down from it to both edges. A thumbnail makes the frieze under the lead, its
// towers beside the lead rising to frame it.
//
// Who each agent is. Its place `at` picks its lacquer and metal (LOOKS): jade with yellow gold (the
// area's own), oxblood with gold, lapis with silver, ebony with champagne gold, aubergine with rose
// gold, tobacco with silver. Its seed picks the arrangement: each tower's tiers, setbacks and crown, the
// sun (gold leaf, crushed eggshell, or rings of gold) and its height, and how its rays fall.
//
// Technique. Canvas 2D paths only: graded fills for the lacquer's depth and the towers' lit and shaded
// faces, split crisply at their corner as the posters' airbrush has them, and one gradient down each
// well's metal, so a line catches the light differently along its length, as gilding does. A fine
// grain over all. The map tile is the same house's endpaper: sparse fans in pale jade and silver line
// on the map's paper, over its grain.
//
// Kept clear of: gold anywhere the text runs (the veil would flatten it into a band as text passes),
// sector rays carved across the whole ground (busy behind text), and blur of any kind.

const TAU = Math.PI * 2;

// Each agent's lacquer and metal, as OKLCH [lightness, chroma, hue], in slot order.
const LOOKS = [
  { lac: [0.215, 0.04, 166], metal: [0.82, 0.12, 88] }, // jade, yellow gold
  { lac: [0.205, 0.075, 24], metal: [0.83, 0.1, 80] }, // oxblood, gold
  { lac: [0.215, 0.07, 264], metal: [0.86, 0.012, 250] }, // lapis, silver
  { lac: [0.17, 0.008, 70], metal: [0.87, 0.065, 94] }, // ebony, champagne gold
  { lac: [0.205, 0.06, 322], metal: [0.8, 0.075, 45] }, // aubergine, rose gold
  { lac: [0.215, 0.035, 58], metal: [0.87, 0.01, 230] }, // tobacco, silver
];

const CROWNS = ["needle", "arches", "fan", "steps"];

// An agent's colours, from its place.
function coloursOf(kit, at) {
  const { lac: [L, C, h], metal: [mL, mC, mh] } = LOOKS[Math.round(at * LOOKS.length) % LOOKS.length], f = kit.fromOklch;
  return {
    lac: f(L, C, h), deep: f(L - 0.08, C * 0.8, h), glow: f(L + 0.09, C * 1.15, h), facet: f(L + 0.035, C * 1.05, h),
    face: f(L + 0.08, C, h), side: f(L + 0.03, C, h), shade: f(L - 0.04, C * 0.9, h), sheen: f(L + 0.13, C * 0.5, h),
    metal: f(mL, mC, mh), bright: f(Math.min(0.96, mL + 0.1), mC * 0.55, mh), leaf: f(mL - 0.1, mC, mh), dull: f(mL - 0.26, mC * 0.9, mh),
    ivory: f(0.9, 0.02 + mC * 0.1, mh), crack: f(L + 0.02, C, h),
  };
}

// The window's free space as one well: its box (x0..x1, top..foot) and over(l, r), the highest the
// art may reach between l and r. With gutters, the left one, short of the column by a margin, drawn
// again mirrored; on a narrow window, the foot under the text; in a thumbnail, below the lead, with
// the room beside it.
function wellOf({ w, h, quiet: q }, tb) {
  let well;
  if (tb?.wide) {
    const g = Math.min(tb.x, w - tb.x - tb.w);
    well = { x0: 0, x1: g - Math.max(6, 0.1 * g), top: 0.02 * h, foot: h, tall: true, mirror: true };
  } else if (tb) well = { x0: 0, x1: w, top: tb.y + tb.h + 0.015 * h, foot: h, open: true };
  else {
    const m = 0.03 * Math.max(w, h);
    well = { x0: 0, x1: w, top: q.y + q.h + m, foot: h, open: true, high: 0.08 * h, qx0: q.x - m, qx1: q.x + q.w + m };
  }
  well.over = (l, r) => (well.high != null && (r < well.qx0 || l > well.qx1) ? well.high : well.top);
  return well;
}

// A stepped tower standing on `foot`, its axis at x: tiers of setbacks, the lowest tallest, then its
// crown. lit is the side its lit face is on (+1 right, -1 left).
function tower(F, x, foot, bw, H, lit) {
  const crown = F.pick(CROWNS), n = F.int(3, 5), sb = Math.min(F.range(0.1, 0.17), 0.55 / (n - 1)), q = F.range(0.5, 0.7);
  const wt = bw * (1 - sb * (n - 1));
  const want = { needle: Math.max(wt * 1.6, H * 0.16), arches: wt * 1.9, fan: wt * 0.95, steps: wt * 0.95 }[crown];
  const ch = Math.min(0.38 * H, want), Hb = H - ch;
  let sum = 0;
  for (let i = 0; i < n; i++) sum += q ** i;
  const tiers = [];
  let y = foot;
  for (let i = 0; i < n; i++) {
    const th = (Hb * q ** i) / sum;
    tiers.push({ w: bw * (1 - sb * i), y0: y - th, y1: y });
    y -= th;
  }
  return { x, foot, bw, H, lit, tiers, crown, wt, bodyTop: y, top: foot - H, centre: F.chance(0.6), ledges: F.chance(0.5) };
}

// A ziggurat: equal steps narrowing to a flat top, a stair up its face.
function ziggurat(x, foot, zb, zh, n, lit) {
  const tiers = [];
  for (let i = 0; i < n; i++) tiers.push({ w: zb * (1 - (0.7 * i) / (n - 1)), y0: foot - (zh * (i + 1)) / n, y1: foot - (zh * i) / n });
  return { x, foot, bw: zb, H: zh, lit, tiers, crown: null, wt: tiers[n - 1].w, bodyTop: foot - zh, top: foot - zh, stair: true };
}

// The well's picture: its sun, the rays fanning from it, and the towers before it, each part from its
// own stream.
function compose(well, stream) {
  const { x0, x1, top, foot } = well, ww = x1 - x0, wh = foot - top, cx = (x0 + x1) / 2;
  const S = stream("sun"), T = stream("towers"), Ry = stream("rays");
  const sun = { x: cx, kind: S.pick(["leaf", "shell", "rings"]), rings: S.int(4, 7), place: S() };
  const towers = [];
  let gy = null, half, centreH, flankW;
  if (well.tall) {
    // A tower in the gutter, its crown against the sun, the rays rising above to the window's top.
    const bw = Math.min(0.72 * ww, 0.12 * wh);
    sun.R = 0.6 * bw;
    sun.y = top + Math.max(3.4 * sun.R, wh * (0.26 + 0.24 * sun.place));
    const H = foot - (sun.y - sun.R * T.range(-0.15, 0.65));
    towers.push(tower(T, cx, foot, bw, H, 1));
    half = bw / 2; centreH = H; flankW = 0.6 * bw;
  } else {
    // A frieze: the sun on the ground rule, behind a tower, a ziggurat or twin towers.
    const R = Math.min(0.3 * wh, 0.16 * ww), kind = T.pick(["tower", "ziggurat", "twin"]);
    gy = foot - 0.08 * wh;
    sun.R = R;
    if (kind === "tower") {
      sun.y = foot - (0.34 + 0.08 * sun.place) * wh;
      const bw = R * T.range(0.8, 0.95);
      centreH = Math.min(wh * 0.94, foot - sun.y + R * T.range(0.4, 1.5));
      towers.push(tower(T, cx, foot, bw, centreH, T.chance(0.5) ? 1 : -1));
      half = bw / 2;
    } else if (kind === "ziggurat") {
      sun.y = foot - (0.34 + 0.06 * sun.place) * wh;
      const zh = foot - (sun.y + 0.12 * R), zb = R * T.range(2.4, 2.9);
      towers.push(ziggurat(cx, foot, zb, zh, T.int(4, 6), T.chance(0.5) ? 1 : -1));
      half = zb / 2; centreH = zh * 1.35;
    } else {
      sun.y = foot - (0.26 + 0.06 * sun.place) * wh;
      const tw = R * 0.6, off = R * 1.1 + tw / 2;
      const left = tower(T, cx - off, foot, tw, Math.min(wh * 0.94, foot - sun.y + R * T.range(0.8, 1.25)), 1);
      towers.push(left, { ...left, x: cx + off, lit: -1 });
      half = off + tw / 2; centreH = left.H;
    }
    flankW = 0.62 * R;
  }
  // Towers stepping out from the centre piece, the same each side, while they fit the well (past an
  // open side, the window's edge, by up to half their width), each lower than the last, but rising
  // where the well leaves room beside the lead.
  let off = half, prevH = centreH;
  for (let k = 0; k < 7; k++) {
    const tw = flankW * (1 - 0.05 * k), gap = Math.max(2, 0.2 * tw);
    off += gap + tw / 2;
    if (cx + off + tw / 2 > x1 + (well.open ? 0.45 * tw : 0)) break;
    const l = cx - off - tw / 2, over = well.over(l, l + tw), room = foot - over;
    const H = over === well.high && over !== top ? room * T.range(0.55, 0.78) : Math.min(room * 0.9, prevH * T.range(0.7, 0.86));
    if (H < tw * 1.5) break;
    const t = tower(T, cx - off, foot, tw, H, 1);
    towers.push(t, { ...t, x: cx + off, lit: well.tall ? 1 : -1 });
    prevH = H; off += tw / 2;
  }
  // The rays: a fan over the sun's upper half, alternately long hairlines and short wedges (or short
  // hairlines), reaching the well's edge, or graduated as an arch, or in steps.
  const n = Ry.pick(well.tall ? [13, 17, 21] : [17, 21, 25]);
  const rays = { n, span: ((well.tall ? 80 : 74) * Math.PI) / 180, kind: Ry.pick(["alt", "alt", "hair"]), profile: Ry.pick(["even", "arch", "steps"]), far: sun.y - top };
  // The eggshell's crazing: a jittered grid, the same in both leaves of a mirrored pair.
  sun.jit = Array.from({ length: 144 }, () => [S() - 0.5, S() - 0.5, S()]);
  sun.leafOff = S();
  return { well, sun, towers, rays, gy };
}

// The metal of one well: a gradient down it, brightest at the sun's height.
function metalOf(ctx, { well, sun }, C) {
  const g = ctx.createLinearGradient(0, well.top, 0, well.foot), t = Math.min(0.9, Math.max(0.05, (sun.y - well.top) / (well.foot - well.top)));
  g.addColorStop(0, C.metal); g.addColorStop(t, C.bright); g.addColorStop(Math.min(1, t + 0.3), C.metal); g.addColorStop(1, C.leaf);
  return g;
}

function ground(ctx, w, h, C, suns, reach, kit) {
  ctx.fillStyle = C.lac;
  ctx.fillRect(0, 0, w, h);
  // Depth: the lacquer deepens toward the window's top and foot.
  const v = ctx.createLinearGradient(0, 0, 0, h);
  v.addColorStop(0, kit.alpha(C.deep, 0.8)); v.addColorStop(0.35, kit.alpha(C.deep, 0)); v.addColorStop(0.7, kit.alpha(C.deep, 0)); v.addColorStop(1, kit.alpha(C.deep, 0.55));
  ctx.fillStyle = v;
  ctx.fillRect(0, 0, w, h);
  // Lit from within round each sun.
  for (const s of suns) {
    const g = ctx.createRadialGradient(s.x, s.y, s.R * 0.9, s.x, s.y, s.R * reach);
    g.addColorStop(0, kit.alpha(C.glow, 0.9)); g.addColorStop(0.35, kit.alpha(C.glow, 0.3)); g.addColorStop(1, kit.alpha(C.glow, 0));
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, w, h);
  }
  // The polish: one broad soft reflection lying across the panel on a diagonal.
  const p = ctx.createLinearGradient(0, 0, w * 0.7, h);
  p.addColorStop(0.3, kit.alpha(C.sheen, 0)); p.addColorStop(0.46, kit.alpha(C.sheen, 0.09)); p.addColorStop(0.52, kit.alpha(C.sheen, 0.05)); p.addColorStop(0.7, kit.alpha(C.sheen, 0));
  ctx.fillStyle = p;
  ctx.fillRect(0, 0, w, h);
}

function drawRays(ctx, { well, sun: s, rays: r, gy }, C, M, lw, kit) {
  ctx.save();
  ctx.beginPath();
  ctx.rect(well.x0, well.top, well.x1 - well.x0, (gy ?? well.foot) - well.top);
  ctx.clip();
  const r0 = s.R * 1.16, big = 3 * Math.max(well.x1 - well.x0, well.foot - well.top), step = (2 * r.span) / (r.n - 1);
  const ray = [];
  for (let i = 0; i < r.n; i++) {
    const a = -r.span + step * i, t = Math.abs(a) / r.span;
    const L = r.profile === "even" ? big : r0 + (r.far - r0) * (r.profile === "arch" ? 0.3 + 0.7 * Math.cos((t * Math.PI) / 2) : 1 - 0.2 * Math.floor(t * 3.999));
    ray.push({ a, L, dx: Math.sin(a), dy: -Math.cos(a) });
  }
  const at = (q, d) => [s.x + q.dx * d, s.y + q.dy * d];
  // The lacquer between alternate pairs of long rays, a shade lighter near the sun: the burst
  // faceted, fading out before it meets the well's edge.
  const fade = ctx.createRadialGradient(s.x, s.y, r0, s.x, s.y, Math.max(r0 * 1.5, Math.min(r.far, s.R * 3.6)));
  fade.addColorStop(0, C.facet); fade.addColorStop(1, kit.alpha(C.facet, 0));
  ctx.fillStyle = fade;
  for (let i = 0; i + 2 < r.n; i += 4) {
    const A = ray[i], B = ray[i + 2], L = Math.min(A.L, B.L);
    ctx.beginPath();
    ctx.moveTo(...at(A, r0)); ctx.lineTo(...at(A, L)); ctx.lineTo(...at(B, L)); ctx.lineTo(...at(B, r0));
    ctx.fill();
  }
  ctx.strokeStyle = M; ctx.fillStyle = M;
  ctx.lineWidth = lw * 0.8;
  ctx.beginPath();
  for (let i = 0; i < r.n; i += 2) { ctx.moveTo(...at(ray[i], r0)); ctx.lineTo(...at(ray[i], ray[i].L)); }
  ctx.stroke();
  for (let i = 1; i < r.n; i += 2) {
    const q = ray[i], tip = r0 + (Math.min(q.L, r.far) - r0) * (r.kind === "alt" ? 0.42 : 0.6);
    if (r.kind === "alt") {
      const ha = step * 0.22, a = { dx: Math.sin(q.a - ha), dy: -Math.cos(q.a - ha) }, b = { dx: Math.sin(q.a + ha), dy: -Math.cos(q.a + ha) };
      ctx.beginPath();
      ctx.moveTo(...at(a, r0)); ctx.lineTo(...at(q, tip)); ctx.lineTo(...at(b, r0));
      ctx.fill();
    } else {
      ctx.lineWidth = lw * 0.55;
      ctx.beginPath(); ctx.moveTo(...at(q, r0)); ctx.lineTo(...at(q, tip)); ctx.stroke();
    }
  }
  ctx.restore();
}

function drawSun(ctx, { well, sun: s, gy }, C, M, lw, kit) {
  const { x, y, R } = s;
  ctx.save();
  if (gy != null) { ctx.beginPath(); ctx.rect(well.x0, well.top - R, well.x1 - well.x0, gy - well.top + R); ctx.clip(); }
  const disc = new Path2D();
  disc.arc(x, y, R, 0, TAU);
  ctx.save();
  ctx.clip(disc);
  if (s.kind === "leaf") {
    // Gold leaf, laid in squares edge to edge, catching the light across it.
    const g = ctx.createLinearGradient(x - R, y - R, x + R, y + R);
    g.addColorStop(0, C.bright); g.addColorStop(0.55, C.metal); g.addColorStop(1, C.leaf);
    ctx.fillStyle = g;
    ctx.fill(disc);
    const c = R / 2.2, o = s.leafOff * c;
    ctx.strokeStyle = kit.alpha(C.dull, 0.35);
    ctx.lineWidth = lw * 0.5;
    ctx.beginPath();
    for (let u = x - R - o; u < x + R; u += c) { ctx.moveTo(u, y - R); ctx.lineTo(u, y + R); }
    for (let v = y - R - o * 0.6; v < y + R; v += c) { ctx.moveTo(x - R, v); ctx.lineTo(x + R, v); }
    ctx.stroke();
  } else if (s.kind === "shell") {
    // Crushed eggshell set in the lacquer (coquille d'oeuf): ivory fragments with lacquer between.
    const n = 11, c = (2 * R) / (n - 1), P = [];
    for (let j = 0; j <= n; j++) for (let i = 0; i <= n; i++) {
      const J = s.jit[(j * (n + 1) + i) % s.jit.length];
      P.push([x - R - c / 2 + i * c + J[0] * c * 0.7, y - R - c / 2 + j * c + J[1] * c * 0.7, J[2]]);
    }
    ctx.fillStyle = C.crack;
    ctx.fill(disc);
    ctx.strokeStyle = C.crack;
    ctx.lineWidth = lw * 0.8;
    for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) {
      const a = P[j * (n + 1) + i], b = P[j * (n + 1) + i + 1], d = P[(j + 1) * (n + 1) + i + 1], e = P[(j + 1) * (n + 1) + i];
      ctx.fillStyle = kit.mix(C.ivory, C.metal, a[2] * 0.35);
      ctx.beginPath(); ctx.moveTo(a[0], a[1]); ctx.lineTo(b[0], b[1]); ctx.lineTo(d[0], d[1]); ctx.lineTo(e[0], e[1]); ctx.closePath();
      ctx.fill(); ctx.stroke();
    }
  } else {
    // Rings of metal round a gold core, on lacquer lit from within.
    ctx.fillStyle = C.glow;
    ctx.fill(disc);
    ctx.strokeStyle = M;
    ctx.lineWidth = lw * 0.8;
    for (let i = 2; i <= s.rings; i++) { ctx.beginPath(); ctx.arc(x, y, (R * i) / s.rings, 0, TAU); ctx.stroke(); }
    ctx.fillStyle = M;
    ctx.beginPath(); ctx.arc(x, y, R / s.rings, 0, TAU); ctx.fill();
  }
  ctx.restore();
  ctx.strokeStyle = M;
  ctx.lineWidth = lw;
  ctx.stroke(disc);
  ctx.lineWidth = lw * 0.6;
  ctx.beginPath(); ctx.arc(x, y, R * 1.08, 0, TAU); ctx.stroke();
  ctx.restore();
}

function drawTower(ctx, T, C, M, lw) {
  const { x, foot, tiers, lit, bw } = T;
  // The lit face and the shaded side, split crisply at the corner.
  const face = ctx.createLinearGradient(x - bw / 2, 0, x + bw / 2, 0), [a, b, c, d] = lit > 0 ? [C.deep, C.shade, C.side, C.face] : [C.face, C.side, C.shade, C.deep];
  face.addColorStop(0, a); face.addColorStop(0.5, b); face.addColorStop(0.5, c); face.addColorStop(1, d);
  const pts = [[-tiers[0].w / 2, foot + 2]];
  tiers.forEach((t, i) => { pts.push([-t.w / 2, t.y0]); if (tiers[i + 1]) pts.push([-tiers[i + 1].w / 2, t.y0]); });
  const sil = new Path2D();
  pts.forEach(([dx, y], i) => (i ? sil.lineTo(x + dx, y) : sil.moveTo(x + dx, y)));
  for (let i = pts.length - 1; i >= 0; i--) sil.lineTo(x - pts[i][0], pts[i][1]);
  sil.closePath();
  ctx.fillStyle = face;
  ctx.fill(sil);
  ctx.strokeStyle = M;
  ctx.lineWidth = lw;
  ctx.stroke(sil);
  ctx.lineWidth = lw * 0.65;
  ctx.beginPath();
  if (T.stair) {
    // The stair up the ziggurat's face.
    const sw = bw * 0.07, rung = Math.max(3 * lw, T.H / 16);
    for (const s of [-1, 1]) { ctx.moveTo(x + s * sw, foot); ctx.lineTo(x + s * sw, T.top); }
    for (let y = foot - rung; y > T.top + rung * 0.5; y -= rung) { ctx.moveTo(x - sw, y); ctx.lineTo(x + sw, y); }
  } else {
    // Nested piers: each tier's own pair, rising from the foot to its ledge, where they have room.
    const room = bw * (tiers.length > 1 ? (tiers[0].w - tiers[1].w) / bw / 2 : 1);
    tiers.forEach((t, i) => {
      if (i && i < tiers.length - 1 && room < 4.5 * lw) return;
      const inset = Math.max(2 * lw, t.w * 0.13);
      for (const s of [-1, 1]) { ctx.moveTo(x + s * (t.w / 2 - inset), foot); ctx.lineTo(x + s * (t.w / 2 - inset), t.y0 + inset * 0.7); }
    });
    if (T.centre) { ctx.moveTo(x, foot); ctx.lineTo(x, T.bodyTop + 2 * lw); }
    if (T.ledges) tiers.slice(0, -1).forEach((t) => { ctx.moveTo(x - t.w / 2, t.y0 + 2.5 * lw); ctx.lineTo(x + t.w / 2, t.y0 + 2.5 * lw); });
  }
  ctx.stroke();
  if (T.crown) drawCrown(ctx, T, face, M, lw);
}

// The crown on the tower's top tier, from bodyTop up to top.
function drawCrown(ctx, T, face, M, lw) {
  const { x, wt, bodyTop: b, top } = T, ch = b - top;
  const shape = (p) => { ctx.fillStyle = face; ctx.fill(p); ctx.lineWidth = lw; ctx.stroke(p); };
  const needle = (y, half) => {
    const p = new Path2D();
    p.moveTo(x - half, y); p.lineTo(x, top); p.lineTo(x + half, y); p.closePath();
    ctx.fillStyle = M; ctx.fill(p); ctx.lineWidth = lw * 0.6; ctx.stroke(p);
  };
  ctx.strokeStyle = M;
  if (T.crown === "needle") {
    // Three short setbacks, then the spire.
    let y = b;
    const sh = Math.min(ch * 0.1, wt * 0.4);
    for (const f of [0.74, 0.52, 0.32]) { const p = new Path2D(); p.rect(x - (wt * f) / 2, y - sh, wt * f, sh); shape(p); y -= sh; }
    needle(y, wt * 0.09);
  } else if (T.crown === "arches") {
    // Terraced arches, each narrower and higher, sunburst windows in each, and a spire.
    const m = 4, needleH = ch * 0.3, rx = (j) => (wt / 2) * (1 - 0.21 * j), ry = (j) => rx(j) * 0.9;
    const rise = (ch - needleH - ry(m - 1)) / (m - 1);
    let y = b;
    for (let j = 0; j < m; j++) {
      y = b - j * rise;
      const p = new Path2D();
      p.moveTo(x - rx(j), b); p.lineTo(x - rx(j), y); p.ellipse(x, y, rx(j), ry(j), 0, Math.PI, TAU); p.lineTo(x + rx(j), b); p.closePath();
      shape(p);
      ctx.lineWidth = lw * 0.5;
      ctx.beginPath();
      for (let t = 0; t < 7; t++) {
        const a = Math.PI + (Math.PI * (t + 0.5)) / 7;
        ctx.moveTo(x + Math.cos(a) * rx(j) * 0.55, y + Math.sin(a) * ry(j) * 0.55); ctx.lineTo(x + Math.cos(a) * rx(j) * 0.86, y + Math.sin(a) * ry(j) * 0.86);
      }
      ctx.stroke();
    }
    needle(y - ry(m - 1) + lw, wt * 0.06);
  } else if (T.crown === "fan") {
    // A fan of ribs on the top tier, a gold boss at its pivot, and a finial.
    const r = Math.min(wt / 2, ch * 0.7), p = new Path2D();
    p.moveTo(x - r, b); p.arc(x, b, r, Math.PI, TAU); p.closePath();
    shape(p);
    ctx.lineWidth = lw * 0.6;
    ctx.beginPath();
    for (let t = 1; t < 8; t++) { const a = Math.PI + (Math.PI * t) / 8; ctx.moveTo(x + Math.cos(a) * r * 0.3, b + Math.sin(a) * r * 0.3); ctx.lineTo(x + Math.cos(a) * r, b + Math.sin(a) * r); }
    ctx.stroke();
    ctx.fillStyle = M;
    ctx.beginPath(); ctx.arc(x, b, r * 0.3, Math.PI, TAU); ctx.fill();
    ctx.lineWidth = lw * 0.8;
    ctx.beginPath(); ctx.moveTo(x, b - r); ctx.lineTo(x, top); ctx.stroke();
  } else {
    // Stepped to a finial.
    const sh = (ch * 0.78) / 4;
    let y = b;
    for (const f of [0.8, 0.58, 0.38, 0.2]) { const p = new Path2D(); p.rect(x - (wt * f) / 2, y - sh, wt * f, sh); shape(p); y -= sh; }
    ctx.lineWidth = lw * 0.8;
    ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x, top + wt * 0.05); ctx.stroke();
    ctx.fillStyle = M;
    ctx.beginPath(); ctx.arc(x, top + wt * 0.05, Math.max(lw, wt * 0.05), 0, TAU); ctx.fill();
  }
}

// One sparse fan of the endpaper: ribs from a pivot to a scalloped rim, a band across them.
function fan(ctx, x, y, r, colour) {
  ctx.save();
  ctx.translate(x, y + r * 0.4);
  ctx.strokeStyle = colour;
  ctx.lineWidth = 0.85;
  ctx.lineJoin = ctx.lineCap = "round";
  const k = 7, p = new Path2D(), pt = (a, d) => [Math.cos(a) * d, Math.sin(a) * d];
  for (let s = 0; s <= k; s++) { const a = Math.PI + (Math.PI * s) / k; p.moveTo(...pt(a, r * 0.24)); p.lineTo(...pt(a, r)); }
  p.moveTo(...pt(Math.PI, r));
  for (let s = 0; s < k; s++) {
    const a0 = Math.PI + (Math.PI * s) / k, a1 = a0 + Math.PI / k;
    p.quadraticCurveTo(...pt((a0 + a1) / 2, r * 1.16), ...pt(a1, r));
  }
  p.moveTo(-r * 0.62, 0); p.arc(0, 0, r * 0.62, Math.PI, TAU);
  p.moveTo(-r * 0.24, 0); p.arc(0, 0, r * 0.24, Math.PI, TAU);
  p.moveTo(-r * 0.32, 0); p.lineTo(r * 0.32, 0);
  ctx.stroke(p);
  ctx.restore();
}

export default {
  name: "deco",
  about: "Stepped towers against a rising sun, in gold line on polished lacquer.",
  display: { family: "Josefin Sans", files: ["font-josefin-sans.woff2"], weights: "100 700", bold: 600 },
  palette: {
    paper: "#0e1a16", tint: "#14231e", ink: "#f4efe2", body: "#c0b597", muted: "#8e8873", line: "#283a33",
    accent: "#d8bd72", figure: ["#d8bd72", "#7cc4a6", "#e3917f", "#94a9e2"], cover_ink: "#f4efe2", cover_body: "#c0b597",
  },
  // The lacquers and metals in LOOKS's order: jade, oxblood, lapis, ebony, aubergine, tobacco.
  slots: [0, 1 / 6, 2 / 6, 3 / 6, 4 / 6, 5 / 6],
  paint(ctx, { w, h, at, stream, quiet, column, kit }) {
    const C = coloursOf(kit, at), q = quiet ?? { x: w * 0.25, y: h * 0.2, w: w * 0.5, h: h * 0.3 };
    const well = wellOf({ w, h, quiet: q }, kit.textBox({ w, h, quiet: q, column }));
    const P = compose(well, stream), lw = Math.min(1.1, Math.max(0.55, Math.min(w, h) / 560));
    const suns = well.mirror ? [P.sun, { ...P.sun, x: w - P.sun.x }] : [P.sun];
    ground(ctx, w, h, C, suns, well.tall ? 4.5 : 3.2, kit);
    const draw = () => {
      const M = metalOf(ctx, P, C);
      drawRays(ctx, P, C, M, lw, kit);
      drawSun(ctx, P, C, M, lw, kit);
      if (P.gy != null) {
        // The ground rule the sun stands on, doubled.
        ctx.strokeStyle = M;
        ctx.lineWidth = lw; ctx.beginPath(); ctx.moveTo(well.x0, P.gy); ctx.lineTo(well.x1, P.gy); ctx.stroke();
        ctx.lineWidth = lw * 0.6; ctx.beginPath(); ctx.moveTo(well.x0, P.gy + 3 * lw); ctx.lineTo(well.x1, P.gy + 3 * lw); ctx.stroke();
      }
      for (const T of P.towers) drawTower(ctx, T, C, M, lw);
    };
    draw();
    if (well.mirror) {
      ctx.save();
      ctx.translate(w, 0);
      ctx.scale(-1, 1);
      draw();
      ctx.restore();
    }
    kit.grain(ctx, w, h, 0.03, "deco-grain");
  },
  tile(ctx, { size: S, stream, paper, kit }) {
    const [L] = kit.oklch(paper), f = kit.fromOklch;
    ctx.fillStyle = f(L + 0.004, 0.006, 166);
    ctx.fillRect(0, 0, S, S);
    // The paper's fine grain, on a 128 px tile that repeats four times across.
    const gr = stream("grain"), n = 128, g = kit.canvas(n, n), gx = g.getContext("2d"), img = gx.createImageData(n, n);
    for (let i = 0; i < img.data.length; i += 4) { img.data[i] = img.data[i + 1] = img.data[i + 2] = 128 + gr.gauss() * 40; img.data[i + 3] = 255; }
    gx.putImageData(img, 0, 0);
    ctx.save();
    ctx.globalCompositeOperation = "overlay";
    ctx.globalAlpha = 0.05;
    ctx.fillStyle = ctx.createPattern(g, "repeat");
    ctx.fillRect(0, 0, S, S);
    ctx.restore();
    // Fans on a half-drop, some left out so the sheet stays sparse, in pale jade and silver by turns.
    const fr = stream("fans"), jade = f(L - 0.12, 0.032, 168), silver = f(L - 0.11, 0.006, 250), k = 4, step = S / k;
    for (let j = 0; j < k; j++) for (let i = 0; i < k; i++) {
      const keep = fr(), size = fr.range(0.8, 1.1);
      if (keep < 0.45) continue;
      const x = (i + 0.5 + (j % 2) * 0.5) * step, y = (j + 0.5) * step, r = step * 0.19 * size;
      kit.around(S, (dx, dy) => { if (Math.abs(x + dx - S / 2) < S / 2 + r * 1.3 && Math.abs(y + dy - S / 2) < S / 2 + r * 1.3) fan(ctx, x + dx, y + dy, r, (i + j) % 2 ? jade : silver); });
    }
  },
};
