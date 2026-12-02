// Papercut: layered cut paper, as contemporary paper craft makes it.
//
// What it depicts. Sheets of coloured paper, each cut along one crisp curve and laid over the one
// behind, so the picture is made of nothing but edges and the soft shadows the sheets cast on each
// other. The window is the back sheet of a shadow box: plain off-white paper where the text runs,
// with the cut sheets stacked around it, rising from the foot of a phone's window and climbing the
// gutters of a wide one, each nearer sheet a step deeper in colour, so the forms recede into the page.
//
// Who each agent is: a set of forms and the colours of its sheets, by its place `at`. Nested arches
// in sage and blush; clouds over a scalloped cloud bank in blush and grey-lilac; paper rosettes,
// rings of pointed petals, in grey-lilac and sage; ribbons, long flowing bands, in mist blue and oat;
// rings, a stack of discs each smaller and shifted, in oat and sea-glass; and sprays of leaves with
// their veins cut out, in eucalyptus and dusty rose. Every set has white sheets among its colours, as
// paper craft does. The seed sets where each form stands and how its sheets are cut.
//
// Technique. Each sheet is one Path2D, filled once with its colour while the canvas draws its shadow
// (blurred, and offset down and right from a light up and left), then given a hairline of light along
// the edges that face the light and of shade along those that don't, which is how a cut edge reads.
// One tile of paper fibre (grain, and short pale and dark strands) lies over the whole picture in
// soft-light. Paths, shadows and one pattern: no shader.
//
// Calm: every form stays out of kit.textBox but for the palest sheets' tops, which stay lighter than
// the veil, so text never flattens anything.
//
// The map tile: grey paper, its grain and fibres, and the deckled edge of the sheet laid over it,
// which fades in and out along its length so that, repeated, it never reads as a ruled line.

const TAU = Math.PI * 2;
const lerp = (a, b, t) => a + (b - a) * t;
const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));

// The six sets, in slot order: each next as unlike those before in hue and form as the set allows.
// hue is the main sheets', hue2 the second colour's (OKLCh degrees); edge how its low sheets are cut,
// in a long wave or, for clouds, in scallops.
const SETS = [
  { name: "arches", hue: 138, hue2: 30, form: arches, edge: "wave" },
  { name: "clouds", hue: 16, hue2: 300, form: clouds, edge: "scallop" },
  { name: "rosettes", hue: 302, hue2: 150, form: rosettes, edge: "wave" },
  { name: "ribbons", hue: 240, hue2: 85, form: null, edge: "wave" },
  { name: "rings", hue: 84, hue2: 195, form: rings, edge: "wave" },
  { name: "leaves", hue: 182, hue2: 355, form: leaves, edge: "wave" },
];
function setAt(at) { return SETS[Math.round((((at ?? 0) % 1) + 1) % 1 * SETS.length) % SETS.length]; }

export default {
  name: "papercut",
  about: "Layered cut paper: pastel sheets cut into arches, clouds, petals, ribbons, rings and leaves, stacked with soft shadows around an open page.",
  display: { family: "Bricolage Grotesque", files: ["font-bricolage-grotesque.woff2"], weights: "200 800", bold: 640, axes: '"opsz" 48' },
  palette: {
    paper: "#f6f4f1", tint: "#fbfaf8", line: "#e3dfe2",
    ink: "#1d1b20", body: "#38353d", muted: "#817c85",
    accent: "#4a6656", figure: ["#5f8064", "#86688c", "#a86f66", "#56758f"], cover_ink: "#1d1b20", cover_body: "#38353d",
  },
  slots: [0, 1 / 6, 2 / 6, 3 / 6, 4 / 6, 5 / 6],
  paint,
  tile,
};

// ---- The window --------------------------------------------------------------------------------

function paint(ctx, { w, h, dpr, at, stream, quiet, column, kit }) {
  const set = setAt(at), P = sheetsOf(set, kit);
  const S = clamp(Math.sqrt(w * Math.min(h, 2.2 * w)) / 1000, 0.3, 1.6);
  const q = quiet || { x: w * 0.25, y: h * 0.2, w: w * 0.5, h: h * 0.3 };
  const tb = kit.textBox({ w, h, quiet: q, column }), m = 6 + 8 * S;
  const lay = tb && tb.wide
    ? { wide: true, gl: column.x - m, gr: w - column.x - column.w - m }
    : { wide: false, y0: tb ? tb.y + tb.h : q.y + q.h + 0.05 * h };
  if (!lay.wide) lay.F = h - lay.y0;

  // The back sheet, lit a little more at the top left.
  const g = ctx.createLinearGradient(0, 0, w * 0.35, h);
  g.addColorStop(0, P.light); g.addColorStop(1, P.ground);
  ctx.fillStyle = g; ctx.fillRect(0, 0, w, h);

  const sh = { blur: (4 + 8 * S) * dpr, dx: (0.8 + 1.4 * S) * dpr, dy: (1.6 + 2.6 * S) * dpr, col: kit.alpha(P.shade, 0.3) };
  const lw = Math.max(0.75, 1.5 / dpr);
  for (const s of compose(set, P, lay, w, h, S, stream)) laySheet(ctx, s, sh, lw, P, kit);
  fibre(ctx, w, h, dpr, stream("fibre"), kit);
}

// A set's sheets: the back sheet (ground, and lighter where the light falls), white, four of its main
// colour from palest (the farthest) to deepest (the nearest), three of its second, and its shade.
function sheetsOf({ hue: a, hue2: b }, kit) {
  return {
    ground: kit.fromOklch(0.962, 0.007, a), light: kit.fromOklch(0.976, 0.005, a), white: kit.fromOklch(0.982, 0.006, a),
    main: [0.915, 0.86, 0.805, 0.75].map((L, i) => kit.fromOklch(L, 0.026 + 0.009 * i, a)),
    acc: [0.9, 0.845, 0.79].map((L, i) => kit.fromOklch(L, 0.03 + 0.01 * i, b)),
    shade: kit.fromOklch(0.3, 0.03, a),
  };
}

// One sheet laid on the picture: its shadow and fill, then its cut edge's light and shade.
function laySheet(ctx, { path, col }, sh, lw, P, kit) {
  ctx.save();
  ctx.shadowColor = sh.col; ctx.shadowBlur = sh.blur; ctx.shadowOffsetX = sh.dx; ctx.shadowOffsetY = sh.dy;
  ctx.fillStyle = col; ctx.fill(path);
  ctx.restore();
  ctx.save();
  ctx.clip(path);
  ctx.lineWidth = lw;
  ctx.translate(0.6 * lw, 0.8 * lw); ctx.strokeStyle = "rgba(255,255,255,0.6)"; ctx.stroke(path);
  ctx.translate(-1.2 * lw, -1.6 * lw); ctx.strokeStyle = kit.alpha(P.shade, 0.12); ctx.stroke(path);
  ctx.restore();
}

// Every sheet, back to front. On a narrow window (and a thumbnail) low sheets lie along the foot below
// the text's box and three forms of different sizes stand among them, the largest farthest back. On a
// wide one, low sheets fill each gutter's foot and the forms keep to the gutters: a large one in one
// bottom corner, and one higher on each side, each cut by the window's edge as a crop of a larger
// sheet. Ribbons, which have no forms, run as streamers across the foot or down the gutters.
function compose(set, P, lay, w, h, S, stream) {
  const rs = stream("banks"), rp = stream("place"), rf = stream("forms");
  const seq = [P.main[0], P.acc[0], P.white, P.main[1], P.acc[1], P.main[2], P.white, P.acc[2], P.main[3]];
  const unit = 7 + 9 * S, cloudy = set.edge === "scallop";
  if (!lay.wide) {
    const { y0, F } = lay, tilt = rs.range(-0.12, 0.12) * F, u = Math.min(unit, F * 0.13);
    const tops = cloudy ? [0.56, 0.34, 0.14] : [0.34, 0.14], cols = cloudy ? [P.main[0], P.acc[1], P.main[3]] : [P.main[1], P.main[3]];
    const banks = tops.map((top, k) => {
      const prof = cloudy ? profile(rs, w, u) : wave(rs, w, F * 0.05), slow = wave(rs, w, F * 0.04), lean = 1 - k / tops.length;
      return { path: footSheet(w, h, (x) => h - top * F - tilt * (x / w - 0.5) * lean - slow(x) - prof(x)), col: cols[k] };
    });
    let groups;
    if (set.form) {
      const R = [F * rp.range(0.88, 1.0), F * rp.range(0.56, 0.66), F * rp.range(0.4, 0.5)], x1 = w * rp.range(0.3, 0.7), s = rp() < 0.5 ? -1 : 1;
      const xs = [x1, x1 + s * (R[0] + R[1]) * rp.range(0.62, 0.8), x1 - s * (R[0] + R[2]) * rp.range(0.68, 0.9)];
      groups = R.map((Ri, i) => set.form({ kind: "foot", main: i === 0, x: clamp(xs[i], -0.3 * Ri, w + 0.3 * Ri), y: h, R: Ri, nx: 0, ny: -1, w, h, F, S, seq, P, r: rf }));
    } else {
      const lev = [0.66, 0.5, 0.34, 0.2], cs = [P.main[0], P.acc[0], P.white, P.acc[1]];
      const bands = lev.map((l, k) => ({ path: ribbon(w, wave(rs, w, F * 0.16), (y) => h - l * F + y, wave(rs, w, F * 0.03), F * 0.13, (t, v) => [t, v]), col: cs[k] }));
      groups = [bands.slice(0, 2), bands.slice(2, 3), bands.slice(3)];
    }
    return [...banks.slice(0, -1), ...groups[0], ...groups[1], banks.at(-1), ...groups[2]];
  }
  const G = (s) => (s < 0 ? lay.gl : lay.gr), x = (s) => (s < 0 ? 0 : w);
  const wing = (s, k) => {
    const g = G(s), y1 = h * (k ? rs.range(0.74, 0.84) : rs.range(0.5, 0.64)), D = g * (k ? 0.36 : 0.62);
    const prof = cloudy ? profile(rs, h, Math.min(unit, g * 0.14)) : wave(rs, h, g * 0.05);
    const depth = (y) => { const t = clamp((y - y1) / (h - y1), 0, 1), e = 1 - (1 - t) ** 2.2; return (D + prof(y)) * e - 40 * (1 - e); };
    return { path: sideSheet(w, h, s, depth), col: k ? P.main[3] : cloudy ? P.main[0] : P.main[1] };
  };
  const back = [wing(-1, 0), wing(1, 0)], front = [wing(-1, 1), wing(1, 1)];
  if (!set.form) {
    const streamers = [-1, 1].flatMap((s) => [0.62, 0.38, 0.2].map((l, k) => ({
      path: ribbon(h, wave(rs, h, G(s) * 0.22), (v) => x(s) - s * (l * G(s) + v), wave(rs, h, G(s) * 0.04), G(s) * 0.2, (t, v) => [v, t]),
      col: [P.main[0], P.acc[0], P.white][(k + (s > 0 ? 1 : 0)) % 3],
    })));
    return [...back, ...streamers, ...front];
  }
  const dom = lay.gl === lay.gr ? (rp() < 0.5 ? -1 : 1) : lay.gl > lay.gr ? -1 : 1;
  const site = (s, kind, y, R) => ({ kind, main: kind === "corner" && s === dom, x: x(s), y, R, nx: -s, ny: 0, G: G(s), w, h, S, seq, P, r: rf });
  const yMid = h * rp.range(0.36, 0.56), yTop = h * rp.range(0.07, 0.17), high = rp() < 0.5, other = rp();
  const low = [set.form(site(dom, "corner", h, Math.min(G(dom), 0.3 * h)))];
  const up = [set.form(high ? site(dom, "top", yTop, Math.min(G(dom), 0.2 * h)) : site(dom, "mid", yMid, Math.min(G(dom), 0.24 * h)))];
  if (other < 0.3) low.push(set.form(site(-dom, "corner", h, Math.min(G(-dom) * 0.8, 0.22 * h))));
  else up.push(set.form(high ? site(-dom, "mid", yMid + h * rp.range(-0.06, 0.12), Math.min(G(-dom), 0.24 * h)) : site(-dom, "top", yTop, Math.min(G(-dom), 0.2 * h))));
  return [...back, ...low.flat(), ...front, ...up.flat()];
}

// A ribbon of paper along t (0 to len): its middle at at(along(t)), its width b(t) about B, laid into
// the window by orient(t, v).
function ribbon(len, along, at, twist, B, orient) {
  const p = new Path2D(), ts = [];
  for (let t = -6; t <= len + 6; t += 2) ts.push(t);
  const edge = (t, side) => orient(t, at(along(t)) + side * (B / 2 + twist(t)));
  p.moveTo(...edge(ts[0], -1));
  for (const t of ts) p.lineTo(...edge(t, -1));
  for (const t of ts.reverse()) p.lineTo(...edge(t, 1));
  p.closePath();
  return p;
}

// A sheet rising from the window's foot, its cut edge at edge(x).
function footSheet(w, h, edge) {
  const p = new Path2D();
  p.moveTo(-4, h + 40);
  for (let x = -4; x <= w + 4; x += 1.5) p.lineTo(x, edge(x));
  p.lineTo(w + 4, h + 40);
  p.closePath();
  return p;
}
// A sheet coming in from the left (s = -1) or right edge, depth(y) in from it.
function sideSheet(w, h, s, depth) {
  const p = new Path2D(), X = (d) => (s < 0 ? d : w - d);
  p.moveTo(X(-40), -4);
  for (let y = -4; y <= h + 4; y += 1.5) p.lineTo(X(depth(y)), y);
  p.lineTo(X(-40), h + 4);
  p.closePath();
  return p;
}

// A cloud bank's cut edge, as its height above its line at t along it: scallops of mixed sizes, each
// about u, overlapping.
function profile(r, len, u) {
  const cs = [];
  for (let c = -2 * u, rad = u * r.range(0.55, 1.4); c < len + 2 * u; ) {
    cs.push([c, rad]);
    const next = u * r.range(0.55, 1.4);
    c += (rad + next) * r.range(0.62, 0.8); rad = next;
  }
  return (t) => {
    let m = 0;
    for (const [c, rad] of cs) { const d = t - c; if (d * d < rad * rad) m = Math.max(m, Math.sqrt(rad * rad - d * d)); }
    return m;
  };
}
// A slow rise and fall along a bank, so no edge runs level.
function wave(r, len, A) {
  const l = (len * r.range(0.3, 0.55)) / TAU, p = r() * TAU;
  return (t) => A * Math.sin(t / l + p);
}

// ---- The forms ---------------------------------------------------------------------------------
// Each takes a site, { kind: foot | corner | mid | top, x, y on the window's edge, R its size, (nx,
// ny) into the window, ... }, and returns its sheets, back to front.

const disc = (x, y, R) => { const p = new Path2D(); p.arc(x, y, Math.max(0.5, R), 0, TAU); return p; };

// Nested arches: discs each smaller, alternating colour and white, centred on the foot, or off the
// window's side so a gutter shows a tall crop of their curve.
function arches({ x, y, R, kind, nx, h, seq, r }) {
  let cx = x, cy = y + 0.04 * R;
  if (kind === "corner") { R *= 1.4; cx = x - nx * 0.3 * R; cy = h + 0.1 * R; }
  else if (kind !== "foot") { R *= 1.45; cx = x - nx * 0.45 * R; cy = y; }
  const n = r.int(4, 6), band = R / (n + 0.4), o = kind === "foot" || kind === "corner" ? 0 : r.int(0, 1);
  return Array.from({ length: n }, (_, i) => ({ path: disc(cx, cy, R - i * band), col: seq[(o + i) % seq.length] }));
}

// Clouds: two or three cut clouds overlapping, the back one in the second colour, the front white.
function clouds({ kind, main, x, y, R, nx, G, F, h, seq, P, r }) {
  let cx, base, W;
  if (kind === "foot") { cx = x; W = 1.3 * R; base = h - F * (main ? 0.4 : R > 0.52 * F ? 0.3 : 0.16); }
  else { W = 1.3 * R; cx = x + nx * G * 0.46; base = clamp(kind === "corner" ? h - 0.3 * R : y + 0.25 * W, 0.45 * W + 0.04 * h, h); }
  const back = r() < 0.5 ? 1 : -1, out = [];
  out.push({ path: cloud(cx + back * 0.16 * W, base - 0.12 * W, 0.86 * W, r), col: main ? P.acc[0] : seq[1] });
  out.push({ path: cloud(cx, base, W, r), col: main ? P.main[1] : P.main[0] });
  if (main || r() < 0.5) out.push({ path: cloud(cx - back * 0.2 * W, base + 0.06 * W, 0.58 * W, r), col: P.white });
  return out;
}
// One cloud: a flat foot and three to five round tops, the tallest near the middle.
function cloud(cx, base, W, r) {
  const k = r.int(3, 5), cs = [];
  for (let i = 0; i < k; i++) {
    const u = i / (k - 1), rad = W * (0.15 + 0.15 * Math.sin(Math.PI * u)) * r.range(0.85, 1.12);
    cs.push([cx + (u - 0.5) * W * 0.6, base - rad * 0.55 - W * 0.03 * Math.sin(Math.PI * u), rad]);
  }
  const top = (x) => { let y = Infinity; for (const [c, cy, rad] of cs) { const d = x - c; if (d * d < rad * rad) y = Math.min(y, cy - Math.sqrt(rad * rad - d * d)); } return y; };
  const p = new Path2D(), x0 = cs[0][0] - cs[0][2], x1 = cs[k - 1][0] + cs[k - 1][2];
  let started = false, last = x0;
  for (let x = x0; x <= x1; x += 1) {
    const y = top(x);
    if (y >= base) continue;
    if (!started) { p.moveTo(x, base); started = true; }
    p.lineTo(x, y); last = x;
  }
  p.lineTo(last, base); p.closePath();
  return p;
}

// A paper rosette: rings of pointed petals, each ring smaller and turned half a petal, on a white
// centre with a small disc on it. On the foot, the main one often sits in a corner.
function rosettes({ kind, main, x, y, R, nx, w, h, seq, P, r }) {
  if (kind === "foot" && main && r() < 0.55) { x = x < w / 2 ? 0 : w; R *= 1.12; }
  else if (kind === "corner") { R *= 1.2; x -= nx * 0.2 * R; y = h + 0.05 * R; }
  else if (kind !== "foot") { R *= 1.3; x -= nx * 0.3 * R; }
  const rings = r.int(3, 4), N = r.int(9, 13), rot = r() * TAU, fat = r.range(1.45, 1.75), o = r.int(0, 1);
  const out = [];
  for (let i = 0; i < rings; i++) {
    const p = new Path2D(), Ri = R * (1 - i * (0.62 / rings)), hw = Math.PI / N;
    for (let j = 0; j < N; j++) {
      const a = rot + (i + 2 * j) * hw, P2 = (rr, aa) => [x + Math.cos(aa) * rr, y + Math.sin(aa) * rr];
      p.moveTo(x, y);
      p.quadraticCurveTo(...P2(Ri * 0.62, a - hw * fat), ...P2(Ri, a));
      p.quadraticCurveTo(...P2(Ri * 0.62, a + hw * fat), x, y);
      p.closePath();
    }
    out.push({ path: p, col: seq[(o + 2 * i) % seq.length] });
  }
  out.push({ path: disc(x, y, R * 0.2), col: P.white });
  out.push({ path: disc(x, y, R * 0.09), col: P.acc[2] });
  return out;
}

// Rings: a stack of discs, each smaller and shifted up and in, so the stack reads as a tunnel.
function rings({ kind, x, y, R, nx, h, seq, P, r }) {
  let cx, cy, Rr, dx, dy;
  if (kind === "foot") { Rr = R * 0.74; cx = x; cy = h - 0.35 * R; dx = r.range(-0.35, 0.35); dy = -1; }
  else { Rr = R * 0.78; cx = x + nx * Rr * 0.3; cy = kind === "corner" ? h - Rr * 0.35 : y; dx = nx * 0.55; dy = -0.8; }
  const n = r.int(4, 6), step = Rr * 0.09, o = r.int(0, 2), l = Math.hypot(dx, dy);
  return Array.from({ length: n }, (_, i) => ({ path: disc(cx + (dx / l) * step * i, cy + (dy / l) * step * i, Rr * (1 - i * 0.16)), col: i === n - 1 ? P.white : seq[(o + i) % seq.length] }));
}

// Leaves: sprays of slender leaves along a curved stem, each leaf's vein cut out.
function leaves({ kind, main, x, y, R, nx, G, h, S, seq, P, r }) {
  const out = [], up = -Math.PI / 2;
  const spray = (x0, y0, ang, L, ll, col) => out.push({ path: sprayPath(x0, y0, ang, L, ll, r.range(-0.1, 0.1), r, S), col });
  if (kind === "foot") {
    const a = up + r.range(-0.4, 0.4), L = R * (main ? 1.08 : 1.2), ll = R * 0.37;
    spray(x, h + 6, a + (r() < 0.5 ? 0.32 : -0.32), L * 0.9, ll * 0.9, main ? P.acc[1] : seq[1]);
    spray(x, h + 6, a, L, ll, main ? P.main[2] : P.main[1]);
  } else if (kind === "corner") {
    const L = Math.min(0.62 * h, G * 3.6), ll = Math.min(G * 0.6, L * 0.3), x0 = x + nx * G * 0.32;
    spray(x0 + nx * G * 0.12, h + 6, up + nx * 0.2, L * 0.72, ll * 0.85, P.acc[1]);
    spray(x0, h + 6, up + nx * 0.07, L, ll, P.main[2]);
  } else if (kind === "mid") {
    spray(x, y + R * 0.4, nx > 0 ? -1.05 : Math.PI + 1.05, R * 1.7, Math.min(G * 0.5, R * 0.55), seq[(r.int(0, 1) * 3) % seq.length]);
  } else {
    spray(x + nx * G * 0.3, -6, Math.PI / 2 - nx * 0.12, Math.min(0.42 * h, G * 2.6), Math.min(G * 0.55, 0.12 * h), r() < 0.5 ? P.acc[0] : P.main[1]);
  }
  return out;
}
function sprayPath(x0, y0, ang, L, ll, bend, r, S) {
  const p = new Path2D(), ex = x0 + Math.cos(ang) * L, ey = y0 + Math.sin(ang) * L;
  const cx = (x0 + ex) / 2 - Math.sin(ang) * L * bend, cy = (y0 + ey) / 2 + Math.cos(ang) * L * bend;
  const at = (t) => [(1 - t) ** 2 * x0 + 2 * (1 - t) * t * cx + t * t * ex, (1 - t) ** 2 * y0 + 2 * (1 - t) * t * cy + t * t * ey];
  const tan = (t) => Math.atan2(2 * (1 - t) * (cy - y0) + 2 * t * (ey - cy), 2 * (1 - t) * (cx - x0) + 2 * t * (ex - cx));
  const sw = 0.9 + 1.1 * S, left = [], right = [];
  for (let i = 0; i <= 24; i++) {
    const t = i / 24, [px, py] = at(t), a = tan(t), ww = sw * (1 - 0.65 * t);
    left.push([px - Math.sin(a) * ww, py + Math.cos(a) * ww]); right.push([px + Math.sin(a) * ww, py - Math.cos(a) * ww]);
  }
  p.moveTo(...left[0]);
  for (const pt of left.slice(1)) p.lineTo(...pt);
  for (const pt of right.reverse()) p.lineTo(...pt);
  p.closePath();
  const k = r.int(5, 7), side0 = r() < 0.5 ? 1 : -1;
  for (let i = 0; i < k; i++) {
    const t = 0.16 + (0.74 * i) / (k - 1), s = i % 2 ? side0 : -side0, [px, py] = at(t);
    leaf(p, px, py, tan(t) + s * r.range(0.6, 0.85), ll * (1 - 0.35 * t) * r.range(0.9, 1.08));
  }
  leaf(p, ex, ey, tan(1), ll * 0.72);
  return p;
}
// A slender leaf from its base at (x, y) along angle a, its vein a slit wound the other way, so the
// sheet's fill leaves it open.
function leaf(p, x, y, a, len) {
  const c = Math.cos(a), s = Math.sin(a), W = len * 0.4, pt = (u, v) => [x + c * u - s * v, y + s * u + c * v];
  p.moveTo(...pt(0, 0));
  p.quadraticCurveTo(...pt(len * 0.45, W), ...pt(len, 0));
  p.quadraticCurveTo(...pt(len * 0.45, -W), ...pt(0, 0));
  p.closePath();
  const v = W * 0.09;
  p.moveTo(...pt(len * 0.18, 0));
  p.quadraticCurveTo(...pt(len * 0.5, -v), ...pt(len * 0.82, 0));
  p.quadraticCurveTo(...pt(len * 0.5, v), ...pt(len * 0.18, 0));
  p.closePath();
}

// The paper's fibre over the whole picture: a seamless tile of grain with short pale and dark
// strands, laid on in soft-light, so every sheet and the back sheet read as paper.
function fibre(ctx, w, h, dpr, r, kit) {
  const T = 256, n = Math.round(T * dpr), c = kit.canvas(n, n), x = c.getContext("2d");
  const img = x.createImageData(n, n), d = img.data;
  for (let i = 0; i < d.length; i += 4) { const v = 128 + (r() + r() - 1) * 16; d[i] = d[i + 1] = d[i + 2] = v; d[i + 3] = 255; }
  x.putImageData(img, 0, 0);
  x.scale(dpr, dpr);
  for (let i = 0; i < 300; i++) {
    const fx = r() * T, fy = r() * T, a = r() * TAU, len = r.range(3, 15), b = r.range(-0.5, 0.5), light = r() < 0.72;
    x.strokeStyle = light ? `rgba(255,255,255,${r.range(0.3, 0.7).toFixed(2)})` : `rgba(0,0,0,${r.range(0.12, 0.26).toFixed(2)})`;
    x.lineWidth = r.range(0.35, 0.8);
    const ex = Math.cos(a) * len, ey = Math.sin(a) * len, mx = ex / 2 - ey * b, my = ey / 2 + ex * b;
    kit.around(T, (dx, dy) => {
      if (Math.abs(fx + dx - T / 2) > T / 2 + 16 || Math.abs(fy + dy - T / 2) > T / 2 + 16) return;
      x.beginPath(); x.moveTo(fx + dx, fy + dy); x.quadraticCurveTo(fx + dx + mx, fy + dy + my, fx + dx + ex, fy + dy + ey); x.stroke();
    });
  }
  const pat = ctx.createPattern(c, "repeat");
  pat.setTransform(new DOMMatrix([1 / dpr, 0, 0, 1 / dpr, 0, 0]));
  ctx.save();
  ctx.globalCompositeOperation = "soft-light"; ctx.globalAlpha = 0.6;
  ctx.fillStyle = pat; ctx.fillRect(0, 0, w, h);
  ctx.restore();
}

// ---- The map tile ------------------------------------------------------------------------------

// Grey paper: a faint mottle and grain, pale and grey fibres, and the deckled edge of the sheet laid
// over it, a hairline of light on its lip and of shade under it, frayed by short fibres, fading in
// and out along its length.
function tile(ctx, { size, dpr, stream, noise, paper, kit }) {
  const N = Math.round(size * dpr), [Lp] = kit.oklch(paper), base = kit.rgb(kit.fromOklch(Lp - 0.004, 0.006, 285));
  const M = 64, mot = new Float32Array(M * M), f = kit.periodic((x, y) => noise.fbm(x / 120, y / 120, 3), size);
  for (let j = 0; j < M; j++) for (let i = 0; i < M; i++) mot[j * M + i] = f((i * size) / M, (j * size) / M);
  const c = kit.canvas(N, N), x = c.getContext("2d"), img = x.createImageData(N, N), d = img.data, r = stream("grain");
  for (let py = 0; py < N; py++) {
    const v = (py / N) * M, j0 = Math.floor(v), fy = v - j0, j1 = (j0 + 1) % M;
    for (let px = 0; px < N; px++) {
      const u = (px / N) * M, i0 = Math.floor(u), fx = u - i0, i1 = (i0 + 1) % M;
      const m = (mot[j0 * M + i0] * (1 - fx) + mot[j0 * M + i1] * fx) * (1 - fy) + (mot[j1 * M + i0] * (1 - fx) + mot[j1 * M + i1] * fx) * fy;
      const g = (r() + r() - 1) * 3 + m * 6, o = (py * N + px) * 4;
      d[o] = base[0] + g; d[o + 1] = base[1] + g; d[o + 2] = base[2] + g; d[o + 3] = 255;
    }
  }
  x.putImageData(img, 0, 0);
  ctx.drawImage(c, 0, 0, size, size);

  // Fibres, each drawn again wherever the repeat shows it.
  const rf = stream("fibres"), near = (v) => v < 24 || v > size - 24;
  const strands = [[], []];
  for (let i = 0; i < 900; i++) {
    const fx = rf() * size, fy = rf() * size, a = rf() * TAU, len = rf.range(3, 14) * (rf() < 0.08 ? 2.2 : 1), b = rf.range(-0.5, 0.5);
    const ex = Math.cos(a) * len, ey = Math.sin(a) * len, mx = ex / 2 - ey * b, my = ey / 2 + ex * b;
    strands[rf() < 0.75 ? 0 : 1].push([fx, fy, mx, my, ex, ey]);
  }
  const strandPath = (list) => {
    const p = new Path2D();
    for (const [fx, fy, mx, my, ex, ey] of list) kit.around(size, (dx, dy) => {
      if ((dx && !near(fx)) || (dy && !near(fy))) return;
      p.moveTo(fx + dx, fy + dy); p.quadraticCurveTo(fx + dx + mx, fy + dy + my, fx + dx + ex, fy + dy + ey);
    });
    return p;
  };
  ctx.lineCap = "round";
  ctx.lineWidth = 0.7; ctx.strokeStyle = "rgba(255,255,255,0.55)"; ctx.stroke(strandPath(strands[0]));
  ctx.lineWidth = 0.55; ctx.strokeStyle = "rgba(92,88,104,0.16)"; ctx.stroke(strandPath(strands[1]));

  // The deckled edge: a periodic line across the tile, rough at every scale, shown in stretches.
  const rd = stream("deckle"), y0 = size * rd.range(0.3, 0.7);
  const H = [];
  for (let k = 1; k <= 64; k++) H.push([k, (k === 1 ? 46 : k === 2 ? 20 : k <= 4 ? 9 : 16 / k ** 1.5) * rd.range(0.6, 1.2), rd() * TAU]);
  const yAt = (px) => { let y = y0; for (const [k, a, p] of H) y += a * Math.sin((TAU * k * px) / size + p); return y; };
  const q1 = rd() * TAU, q2 = rd() * TAU;
  const vis = (px) => clamp(0.15 + 0.75 * Math.sin((TAU * px) / size + q1) + 0.35 * Math.sin((TAU * 3 * px) / size + q2), 0, 1);
  const LEVELS = 5, lip = [], under = [], frays = [];
  for (let l = 0; l < LEVELS; l++) { lip.push(new Path2D()); under.push(new Path2D()); frays.push(new Path2D()); }
  const level = (px) => Math.min(LEVELS - 1, Math.floor(vis(px) * LEVELS));
  const wraps = (px, y) => (near(px) ? [-size, 0, size] : [0]).flatMap((dx) => (y < 24 ? [0, size] : y > size - 24 ? [0, -size] : [0]).map((dy) => [dx, dy]));
  for (let px = 0; px < size; px += 2) {
    const l = level(px + 1);
    if (!l) continue;
    const ya = yAt(px), yb = yAt(px + 2);
    for (const [dx, dy] of wraps(px, ya)) {
      lip[l].moveTo(px + dx, ya + dy - 0.6); lip[l].lineTo(px + dx + 2, yb + dy - 0.6);
      under[l].moveTo(px + dx, ya + dy + 1.3); under[l].lineTo(px + dx + 2, yb + dy + 1.3);
    }
  }
  for (let i = 0; i < 220; i++) {
    const px = rd() * size, l = level(px);
    if (!l) continue;
    const a = Math.PI / 2 + rd.range(-0.7, 0.7), len = rd.range(1.5, 6), y = yAt(px);
    for (const [dx, dy] of wraps(px, y)) { frays[l].moveTo(px + dx, y + dy); frays[l].lineTo(px + dx + Math.cos(a) * len, y + dy + Math.sin(a) * len); }
  }
  for (let l = 1; l < LEVELS; l++) {
    const k = l / (LEVELS - 1);
    ctx.lineWidth = 2.2; ctx.strokeStyle = `rgba(70,66,84,${(0.07 * k).toFixed(3)})`; ctx.stroke(under[l]);
    ctx.lineWidth = 1.1; ctx.strokeStyle = `rgba(255,255,255,${(0.7 * k).toFixed(3)})`; ctx.stroke(lip[l]);
    ctx.lineWidth = 0.55; ctx.strokeStyle = `rgba(255,255,255,${(0.6 * k).toFixed(3)})`; ctx.stroke(frays[l]);
  }
}
