// Illumination: a page of a Gothic psalter or book of hours, 1250-1450. Each agent's window is one
// page of the book: a plain vellum column for the text, and in the margins a gilded initial and a
// bar or vine border with sprays of ivy and a small bird or two, painted in what the illuminators
// had: burnished gold leaf on raised gesso, lapis, vermilion, verdigris, rose and lead white, all
// drawn round in iron-gall ink. The six pages open the psalter's divisions and differ at a glance:
//   0 B, ivy: a lapis letter traced in white on a gold field in a rose frame, a lapis-and-gold bar
//     round the top and down both sides, gold and blue ivy, a goldfinch.
//   1 D, penwork: a Lombardic letter split vermilion and blue, echoed round in red and blue pen
//     lines, frogspawn in its bowl, a red-and-blue penwork tail with spirals, a robin.
//   2 Q, vine: a verdigris letter on gold in a lapis frame, a waving green stem down both sides
//     scrolling into lobed leaves, vermilion flowers and gold bezants, a bullfinch.
//   3 E, vine: a gold letter on a violet diapered field, a violet stem with violet and rose leaves
//     and blue flowers, a jay.
//   4 S, ivy in grisaille: a grey letter on gold, a grey-and-gold bar, gold and grey ivy, a magpie.
//   5 C, ivy: a rose letter on a lapis diapered field, a rose-and-gold bar, gold, rose and blue ivy,
//     a kingfisher.
// Agents past the sixth get the same page with another letter and their own sprays.
//
// Composition. The text column stays bare vellum (a slow mottle, a little grain). The initial
// stands at the top of the left margin, straddling the strip above the first text; on a wide
// window the border runs down the margins and along that strip, on a narrow one (a phone) the
// initial and a single bar with two birds facing each other sit at the foot. Every stroke of the
// border is clipped to the free space, so nothing lies under the text.
//
// Gold is one banded gradient across the whole page, so every leaf and bezant catches a different
// part of the light and the initial sits in a glint; shapes are built under a transform and filled
// after it is restored, which keeps the gradient in page space.
//
// The display face is Grenze Gotisch (Omnibus-Type, OFL), a textura with a variable weight axis.
//
// The tile is bare vellum: the flesh side's slow mottle, a few faint grey-lilac veins, hair
// follicles in small clusters, a column of prickings and an old stitched repair. No ruling.

const TAU = Math.PI * 2;
const lerp = (a, b, t) => a + (b - a) * t;
const clamp = (x, lo, hi) => Math.max(lo, Math.min(hi, x));
const rgbOf = (hex) => { const n = parseInt(hex.slice(1), 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255]; };
const alpha = (hex, a) => `rgba(${rgbOf(hex).join(",")},${a})`;

const VELLUM = "#f5efe0";
const INK = "#2a2019"; // iron-gall, browned with age
const WHITE = "#fdfaf0"; // lead white
const LAPIS = "#2f4c94", VERMILION = "#b23b1f", VERDIGRIS = "#2e7556", ROSE = "#b65a72", VIOLET = "#6b4a8d", GRISAILLE = "#8b8885";
const GOLD = ["#86632a", "#c29a46", "#e8c878", "#fff3c6"]; // deep, mid, light, the burnish's shine

const PAGES = [
  { letter: "B", kind: "ivy", ink: LAPIS, field: "gold", frame: ROSE, counter: ROSE, bar: [LAPIS, "gold"], leaves: ["gold", LAPIS, "gold"], bird: "goldfinch", top: 1, right: 1 },
  { letter: "D", kind: "pen", pen: [VERMILION, LAPIS], bird: "robin", top: 0.5, right: 0 },
  { letter: "Q", kind: "vine", ink: VERDIGRIS, field: "gold", frame: LAPIS, counter: LAPIS, stem: VERDIGRIS, leaves: [VERDIGRIS, LAPIS], flower: VERMILION, bird: "bullfinch", top: 0, right: 1 },
  { letter: "E", kind: "vine", ink: "gold", field: VIOLET, frame: "gold", counter: ROSE, stem: VIOLET, leaves: [VIOLET, ROSE], flower: LAPIS, bird: "jay", top: 0, right: 1 },
  { letter: "S", kind: "ivy", ink: GRISAILLE, field: "gold", frame: LAPIS, counter: LAPIS, bar: [GRISAILLE, "gold"], leaves: ["gold", GRISAILLE], bird: "magpie", top: 1, right: 0.55 },
  { letter: "C", kind: "ivy", ink: ROSE, field: LAPIS, frame: "gold", counter: VERDIGRIS, bar: [ROSE, "gold"], leaves: ["gold", ROSE, LAPIS], bird: "kingfisher", top: 0.5, right: 1 },
];
const POOL = "ADGHMNPRT";

// The birds of the margins, each a few patches of colour on one small perching body.
const PATCH = {
  belly: [0.0, -0.22, 0.3, 0.11, -0.15], breast: [0.24, -0.4, 0.2, 0.2, 0], throat: [0.38, -0.52, 0.09, 0.08, 0],
  face: [0.41, -0.66, 0.08, 0.09, 0], cap: [0.28, -0.79, 0.17, 0.08, 0.15], cheek: [0.3, -0.62, 0.08, 0.06, 0],
  back: [-0.12, -0.5, 0.32, 0.1, -0.3], stripe: [0.36, -0.57, 0.07, 0.025, 0.5],
};
const BIRDS = {
  goldfinch: { body: "#cfa883", patches: [["back", "#b48a63"], ["belly", "#f1e8d6"], ["cheek", "#f6f1e6"], ["cap", "#26211d"], ["face", "#c63b2b"]], wing: "#2b2622", bar: "#e7c23c", tail: "#2b2622", beak: "#e8dcc6" },
  robin: { body: "#8c7052", patches: [["breast", "#d4642c"], ["throat", "#d4642c"], ["face", "#d4642c"], ["belly", "#f1e9dc"]], wing: "#7b6046", tail: "#6f5641", beak: INK },
  bullfinch: { body: "#80848b", patches: [["breast", "#cf5b6d"], ["throat", "#cf5b6d"], ["belly", "#d46a7a"], ["cap", "#1f1c1e"], ["face", "#1f1c1e"]], wing: "#28252b", bar: "#f1eee6", tail: "#1f1c1e", beak: "#26211c" },
  jay: { body: "#c6a294", patches: [["back", "#b8918a"], ["belly", "#ecdcd2"], ["cap", "#e9e2d8"], ["stripe", "#1f1c1e"]], wing: "#2a2520", bar: "#3c72c8", barred: true, tail: "#1f1c1e", beak: INK },
  magpie: { body: "#211f25", patches: [["belly", "#f5f1e9"]], wing: "#211f25", bar: "#f5f1e9", tail: "#2b4a5c", tl: 1.7, beak: "#1a1818" },
  kingfisher: { body: "#2b8fb7", patches: [["back", "#3aa3c8"], ["breast", "#d67b31"], ["belly", "#d67b31"], ["cheek", "#d67b31"], ["throat", "#f5efe3"]], wing: "#22789e", bar: "#67c3dd", tail: "#1e6289", tl: 0.55, beak: "#1f1c1c", bl: 0.32 },
};

export default {
  name: "illumination",
  about: "A page of a Gothic manuscript: a gilded initial and a border of ivy or vine with a small bird, in lapis, vermilion and verdigris on vellum.",
  display: { family: "Grenze Gotisch", files: ["font-grenze-gotisch.woff2"], weights: "100 900", bold: 640, axes: null },
  palette: {
    paper: VELLUM, tint: "#ede5d3", line: "#ddd2bd",
    ink: "#1d1813", body: "#4f443a", muted: "#6e6458",
    accent: LAPIS, figure: [LAPIS, "#a8371f", "#2f7656", "#7a4a8c"], cover_ink: "#15110d", cover_body: "#4f443a",
  },
  // The six pages, in the book's order.
  slots: [0, 1 / 6, 2 / 6, 3 / 6, 4 / 6, 5 / 6],
  paint,
  tile,
};

// ---- The page --------------------------------------------------------------------------------

function paint(ctx, scene) {
  const { w, h, slot, stream, kit } = scene;
  const pg = PAGES[Math.min(5, Math.floor(scene.at * 6 + 1e-6))];
  const letter = slot < 6 ? pg.letter : stream("letter").pick([...POOL]);
  const L = layout(scene, pg);
  vellum(ctx, scene);
  const runs = makeRuns(L, pg, stream("border"));
  const birds = placeBirds(L, pg, runs);
  const gold = goldLeaf(ctx, L.gold);
  ctx.save();
  const t = L.tb;
  ctx.beginPath(); ctx.rect(0, 0, w, h); ctx.rect(t.x - 3, t.y - 3, t.w + 6, t.h + 6); ctx.clip("evenodd");
  ctx.lineCap = "round"; ctx.lineJoin = "round";
  const r = stream("sprays");
  for (const run of runs) KINDS[pg.kind](ctx, run, L, pg, gold, r, birds);
  if (L.corner) knot(ctx, L.xR, L.yT, L, pg, gold);
  initial(ctx, scene, L, pg, letter, stream("initial"));
  for (const b of birds) perch(ctx, b, L, pg, gold);
  ctx.restore();
  kit.grain(ctx, w, h, 0.035, "illumination", 192);
}

// Where the initial and the border go: the margins and the strip above the first text on a wide
// window (a thumbnail's quiet box counts as its column), the foot on a narrow one.
function layout(scene, pg) {
  const { w, h, quiet } = scene;
  const tb = scene.kit.textBox(scene) ?? { x: quiet.x, y: quiet.y, w: quiet.w, h: h - quiet.y, wide: true };
  let L;
  if (tb.wide) {
    const GL = tb.x, GR = w - tb.x - tb.w, G = Math.min(GL, GR);
    const U = clamp(G / 80, 0.75, 1.9), P = clamp(0.72 * G, 34, Math.min(150, 0.22 * h));
    const px = Math.max(4, (GL - P) * 0.35), py = Math.max(6 * U, tb.y - 0.45 * P);
    L = { tb, wide: true, G, U, P, px, py, yT: clamp(py + 0.32 * P, 8, tb.y - 8), xL: px + 0.45 * P, xR: w - 0.42 * GR, foot: h - 12 * U, colL: tb.x - 3, colR: tb.x + tb.w + 3, colT: tb.y - 3 };
    L.corner = pg.top >= 1 && pg.right > 0;
  } else {
    const F = tb.y + tb.h + 3, fh = h - F;
    const U = clamp(Math.min(fh / 150, w / 376), 0.75, 1.6), P = clamp(Math.min(0.68 * fh, 0.3 * w), 30, 170);
    const px = Math.max(6, 0.045 * w), py = F + (fh - P) * 0.42;
    L = { tb, wide: false, G: px, U, P, px, py, yB: py + 0.6 * P, F, corner: false };
  }
  L.w = w; L.h = h;
  L.bw = pg.kind === "ivy" ? Math.max(3, 0.085 * L.P) : pg.kind === "vine" ? Math.max(2.4, 0.065 * L.P) : 2.2 * L.U;
  L.gold = { x: L.px - 0.3 * L.P, y: L.py - 0.3 * L.P, span: Math.hypot(w, h) + L.P, band: clamp(2.2 * L.P, 90, 280) };
  return L;
}

// A straight run of border from (x0, y0) to (x1, y1); room is how far its ornament may reach on the
// side its normal (-uy, ux) points to and on the other; start and end say what each end meets.
function makeRun(id, x0, y0, x1, y1, room, start, end) {
  const len = Math.max(1, Math.hypot(x1 - x0, y1 - y0)), ux = (x1 - x0) / len, uy = (y1 - y0) / len;
  return { id, x0, y0, x1, y1, len, ux, uy, nx: -uy, ny: ux, ang: Math.atan2(uy, ux), room, start, end, off: () => 0 };
}
const pt = (run, s, o = 0) => [run.x0 + run.ux * s + run.nx * o, run.y0 + run.uy * s + run.ny * o];

function makeRuns(L, pg, r) {
  const { U, P } = L, out = [], lead = pg.kind === "pen" ? 0.2 * P : 0;
  if (L.wide) {
    const { px, py, yT, xL, xR, foot, colL, colR, colT, w } = L;
    out.push(makeRun("L", xL, py + P - lead, xL, foot, [xL - 2, colL - xL], "panel", "end"));
    if (pg.top > 0) out.push(makeRun("T", px + P - lead, yT, pg.top >= 1 ? xR : lerp(px + P, xR, pg.top), yT, [colT - yT, yT - 2], "panel", L.corner ? "corner" : "end"));
    if (pg.right > 0) out.push(makeRun("R", xR, yT, xR, lerp(yT, foot, pg.right), [xR - colR, w - 2 - xR], L.corner ? "corner" : "end", "end"));
  } else {
    out.push(makeRun("B", L.px + P - lead, L.yB, L.w - 10 * U, L.yB, [L.h - 2 - L.yB, L.yB - L.F], "panel", "end"));
  }
  if (pg.kind === "vine") for (const run of out) {
    const A = 0.07 * P, lam = 1.6 * P, phi = r.range(0, TAU), ramp = 0.5 * P;
    Object.assign(run, { A, lam, phi, off: (s) => A * Math.sin((TAU * s) / lam + phi) * clamp(s / ramp, 0, 1) * clamp((run.len - s) / ramp, 0, 1) });
  }
  return out;
}

// The birds: on a wide window one on the top bar facing the initial and one on a twig across a
// side run; on a narrow one two on the foot's bar, facing each other.
function placeBirds(L, pg, runs) {
  const { P, U, bw } = L, by = (id) => runs.find((x) => x.id === id), out = [];
  const lift = pg.kind === "pen" ? 1.4 * U : bw / 2;
  const on = (run, f, face) => {
    const s = f * run.len, [x, y] = pt(run, s, run.off(s)), fy = y - lift;
    const size = Math.min(0.42 * P, (fy - (run.y0 - run.room[1]) - 2) / 0.86);
    if (size > 10) out.push({ run, s, x, y: fy, size, face, on: true });
  };
  const twig = (run, f, face) => {
    const s = f * run.len, [x, y] = pt(run, s, run.off(s));
    out.push({ run, s, x, y, size: Math.min(0.42 * P, 0.5 * L.G), face, on: false });
  };
  if (L.wide) {
    const T = by("T"), R = by("R"), Lr = by("L");
    if (T) on(T, 0.72, -1);
    if (R) twig(R, T ? 0.45 : 0.62, -1);
    if (!T || !R) twig(Lr, T ? 0.55 : 0.36, 1);
  } else {
    const B = runs[0];
    on(B, 0.36, 1); on(B, 0.8, -1);
  }
  return out;
}

// Whether a bird stands where ornament would go at s on this side of a run (side -1 is above a
// horizontal run, where a bird on the bar stands).
const crowded = (birds, run, s, side) => birds.some((b) => b.run === run && Math.abs(s - b.s) < b.size * 0.95 && (!b.on || side < 0));

// ---- Vellum and gold --------------------------------------------------------------------------

function vellum(ctx, { w, h, noise, kit }) {
  ctx.fillStyle = VELLUM; ctx.fillRect(0, 0, w, h);
  const k = 10, cw = Math.ceil(w / k) + 3, ch = Math.ceil(h / k) + 3;
  const c = kit.canvas(cw, ch), g = c.getContext("2d"), img = g.createImageData(cw, ch), d = img.data;
  const lo = rgbOf("#faf5e9"), hi = rgbOf("#e6dbc2");
  for (let j = 0; j < ch; j++) for (let i = 0; i < cw; i++) {
    const x = (i - 1) * k, y = (j - 1) * k, o = (j * cw + i) * 4;
    const t = clamp(0.45 + 0.6 * noise.fbm(x / 340, y / 340, 3) + 0.22 * noise.fbm(x / 60 + 40, y / 60, 2), 0, 1);
    for (let q = 0; q < 3; q++) d[o + q] = lerp(lo[q], hi[q], t);
    d[o + 3] = 255;
  }
  g.putImageData(img, 0, 0);
  ctx.save();
  ctx.imageSmoothingEnabled = true;
  ctx.globalAlpha = 0.75;
  ctx.drawImage(c, -1.5 * k, -1.5 * k, cw * k, ch * k);
  ctx.globalAlpha = 1;
  // The leaf's edges, a little darker where hands turned it.
  const e = 0.02 * Math.min(w, h) + 4, edge = alpha("#9c8260", 0.12), none = alpha("#9c8260", 0);
  for (const [x0, y0, x1, y1, rx, ry, rw, rh] of [[0, 0, e, 0, 0, 0, e, h], [w, 0, w - e, 0, w - e, 0, e, h], [0, 0, 0, e, 0, 0, w, e], [0, h, 0, h - e, 0, h - e, w, e]]) {
    const gr = ctx.createLinearGradient(x0, y0, x1, y1); gr.addColorStop(0, edge); gr.addColorStop(1, none);
    ctx.fillStyle = gr; ctx.fillRect(rx, ry, rw, rh);
  }
  ctx.restore();
}

// Burnished gold: bands of shine across the page along one direction, so each gilded shape
// catches its own part of the light. `g` is any context drawing in page coordinates.
function goldLeaf(g, { x, y, span, band }) {
  const gr = g.createLinearGradient(x, y, x + 0.8 * span, y + 0.6 * span);
  const n = Math.max(1, Math.floor(span / band)), f = band / span;
  for (let k = 0; k < n; k++) {
    const a = k * f;
    gr.addColorStop(a, GOLD[0]); gr.addColorStop(a + 0.3 * f, GOLD[1]); gr.addColorStop(a + 0.44 * f, GOLD[2]);
    gr.addColorStop(a + 0.5 * f, GOLD[3]); gr.addColorStop(a + 0.58 * f, GOLD[2]); gr.addColorStop(a + 0.8 * f, GOLD[1]);
  }
  gr.addColorStop(Math.min(1, n * f), GOLD[0]);
  return gr;
}

// ---- Drawing helpers --------------------------------------------------------------------------

// A curling stem: its curvature grows toward the end, so it hooks the way a pen-drawn tendril does.
function tendril(x, y, a, len, curl, n = 20) {
  const pts = [[x, y, a]], ds = len / n;
  for (let i = 1; i <= n; i++) {
    const t = i / n;
    a += (curl * (0.2 + 2.6 * t * t)) / n;
    x += Math.cos(a) * ds; y += Math.sin(a) * ds;
    pts.push([x, y, a]);
  }
  return pts;
}

function line(ctx, pts, lw, col) {
  ctx.beginPath(); ctx.moveTo(pts[0][0], pts[0][1]);
  for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i][0], pts[i][1]);
  ctx.lineWidth = lw; ctx.strokeStyle = col; ctx.stroke();
}

// Builds `shape` (drawn in a unit frame pointing along +x) at (x, y), turned to `a` and `s` long,
// and leaves it as the current path in page coordinates, so gold fills it in page space.
function place(ctx, x, y, a, s, shape) {
  ctx.save(); ctx.translate(x, y); ctx.rotate(a); ctx.scale(s, s);
  ctx.beginPath(); shape(ctx);
  ctx.restore();
}

const IVY = (c) => {
  c.moveTo(0, 0);
  c.bezierCurveTo(-0.05, -0.3, 0.15, -0.5, 0.33, -0.42);
  c.quadraticCurveTo(0.45, -0.36, 0.5, -0.2);
  c.quadraticCurveTo(0.75, -0.12, 1, 0);
  c.quadraticCurveTo(0.75, 0.12, 0.5, 0.2);
  c.quadraticCurveTo(0.45, 0.36, 0.33, 0.42);
  c.bezierCurveTo(0.15, 0.5, -0.05, 0.3, 0, 0);
  c.closePath();
};
const VINE = (c) => {
  c.moveTo(0, 0);
  c.quadraticCurveTo(0.05, -0.28, 0.26, -0.3);
  c.quadraticCurveTo(0.3, -0.46, 0.5, -0.38);
  c.quadraticCurveTo(0.6, -0.5, 0.78, -0.3);
  c.quadraticCurveTo(0.98, -0.22, 1.0, 0.02);
  c.quadraticCurveTo(0.8, 0.02, 0.7, 0.12);
  c.quadraticCurveTo(0.52, 0.28, 0.36, 0.16);
  c.quadraticCurveTo(0.16, 0.2, 0, 0);
  c.closePath();
};
const RIB = (c) => { c.moveTo(0.1, 0); c.quadraticCurveTo(0.45, 0.04, 0.74, 0); };

function leaf(ctx, x, y, a, s, col, gold, U, shape = IVY) {
  place(ctx, x, y, a, s, shape);
  ctx.fillStyle = col === "gold" ? gold : col; ctx.fill();
  ctx.lineWidth = 0.55 * U; ctx.strokeStyle = INK; ctx.stroke();
  place(ctx, x, y, a, s, RIB);
  ctx.lineWidth = 0.42 * U; ctx.strokeStyle = col === "gold" ? alpha(GOLD[0], 0.85) : alpha(WHITE, 0.8); ctx.stroke();
}

function bezant(ctx, x, y, r, gold, U) {
  ctx.beginPath(); ctx.arc(x, y, r, 0, TAU);
  ctx.fillStyle = gold; ctx.fill(); ctx.lineWidth = 0.5 * U; ctx.strokeStyle = INK; ctx.stroke();
}

function flower(ctx, x, y, r, a, col, gold, U) {
  ctx.beginPath();
  for (let k = 0; k < 5; k++) { const q = a + (k * TAU) / 5, cx = x + Math.cos(q) * 0.55 * r, cy = y + Math.sin(q) * 0.55 * r; ctx.moveTo(cx + 0.48 * r, cy); ctx.arc(cx, cy, 0.48 * r, 0, TAU); }
  ctx.fillStyle = col; ctx.fill(); ctx.lineWidth = 0.5 * U; ctx.strokeStyle = INK; ctx.stroke();
  ctx.beginPath();
  for (let k = 0; k < 5; k++) { const q = a + (k * TAU) / 5, cx = x + Math.cos(q) * 0.7 * r, cy = y + Math.sin(q) * 0.7 * r; ctx.moveTo(cx + 0.09 * r, cy); ctx.arc(cx, cy, 0.09 * r, 0, TAU); }
  ctx.fillStyle = alpha(WHITE, 0.9); ctx.fill();
  bezant(ctx, x, y, 0.32 * r, gold, U);
}

// A trefoil bud of gold where a bar ends, pointing along (ux, uy).
function bud(ctx, x, y, ux, uy, bw, gold, U) {
  const nx = -uy, ny = ux, r0 = bw * 0.55;
  ctx.beginPath();
  for (const [f, o] of [[1.15, 0], [0.4, 0.75], [0.4, -0.75]]) { const cx = x + (ux * f + nx * o) * bw, cy = y + (uy * f + ny * o) * bw; ctx.moveTo(cx + r0, cy); ctx.arc(cx, cy, r0, 0, TAU); }
  ctx.fillStyle = gold; ctx.fill(); ctx.lineWidth = 0.5 * U; ctx.strokeStyle = INK; ctx.stroke();
}

// Where ornament along a run may go: from past the panel or knot to short of the terminal.
function span(run, P) { return [run.start === "panel" ? 0.3 * P : 0.45 * P, run.len - (run.end === "end" ? 0.5 * P : 0.35 * P)]; }

// ---- Ivy: a bar of colour and gold with sprays of hairline and ivy leaves -----------------------

function ivyRun(ctx, run, L, pg, gold, r, birds) {
  const { P, U, bw } = L, [s0, s1] = span(run, P);
  let side = r.chance(0.5) ? 1 : -1, i = 0;
  for (let s = s0; s < s1; s += 0.42 * P * r.range(0.8, 1.25), side = -side) {
    for (const sd of [side, -side]) {
      if (crowded(birds, run, s, sd)) continue;
      const room = run.room[sd > 0 ? 0 : 1] - bw / 2;
      const leafS = Math.min(clamp(0.24 * P, 5, 28), room * 0.45), len = Math.min((room - leafS - 2 * U) / 0.85, 0.6 * P);
      if (len < 0.15 * P) continue;
      const [x, y] = pt(run, s, (sd * bw) / 2);
      ivySpray(ctx, x, y, run.ang + sd * r.range(0.65, 1.15), len * r.range(0.8, 1), sd * r.range(0.5, 1.5) * (r.chance(0.75) ? 1 : -1), leafS, pg.leaves[i++ % pg.leaves.length], pg, gold, U, r);
      break;
    }
  }
  bar(ctx, run, L, pg, gold, r);
  for (const [cap, s, dir] of [[run.start, 0, -1], [run.end, run.len, 1]]) {
    if (cap !== "end") continue;
    const [x, y] = pt(run, s), ux = run.ux * dir, uy = run.uy * dir, a = Math.atan2(uy, ux);
    ivySpray(ctx, x + ux * bw, y + uy * bw, a + r.range(-0.3, 0.3), 0.4 * P, r.range(0.6, 1.2) * (r.chance(0.5) ? 1 : -1), clamp(0.22 * P, 5, 26), "gold", pg, gold, U, r);
    bud(ctx, x, y, ux, uy, bw, gold, U);
  }
}

function ivySpray(ctx, x, y, a, len, curl, leafS, col, pg, gold, U, r) {
  const pts = tendril(x, y, a, len, curl), dir = -Math.sign(curl) || 1;
  line(ctx, pts, 0.65 * U, INK);
  const [sx, sy, sa] = pts[Math.floor(pts.length * r.range(0.35, 0.55))];
  const side = tendril(sx, sy, sa + dir * r.range(0.6, 1.0), len * r.range(0.3, 0.45), dir * r.range(0.8, 2), 12);
  line(ctx, side, 0.55 * U, INK);
  const [qx, qy, qa] = side[side.length - 1];
  if (r.chance(0.55)) leaf(ctx, qx, qy, qa, leafS * 0.62, col === "gold" ? pg.leaves.find((c) => c !== "gold") ?? "gold" : "gold", gold, U);
  else bezant(ctx, qx, qy, Math.max(1.3 * U, leafS * 0.13), gold, U);
  if (r.chance(0.6)) {
    const [hx, hy, ha] = pts[Math.floor(pts.length * r.range(0.6, 0.8))];
    line(ctx, tendril(hx, hy, ha - dir * 0.7, len * 0.24, -dir * 5, 12), 0.45 * U, INK);
  }
  const [ex, ey, ea] = pts[pts.length - 1];
  leaf(ctx, ex, ey, ea, leafS, col, gold, U);
}

// The bar: lengths of colour and gold, each colour length traced along its middle in white.
function bar(ctx, run, L, pg, gold, r) {
  const { P, U, bw } = L;
  for (let s = 0, i = 0; s < run.len - 0.5; i++) {
    const seg = Math.min(run.len - s, (i === 0 ? 1.1 : r.range(0.6, 1.4)) * 1.2 * P), col = pg.bar[i % 2];
    const a = pt(run, s, -bw / 2), b = pt(run, s + seg, -bw / 2), c = pt(run, s + seg, bw / 2), d = pt(run, s, bw / 2);
    ctx.beginPath(); ctx.moveTo(...a); ctx.lineTo(...b); ctx.lineTo(...c); ctx.lineTo(...d); ctx.closePath();
    ctx.fillStyle = col === "gold" ? gold : col; ctx.fill();
    if (col !== "gold" && seg > 3 * bw) {
      ctx.beginPath(); ctx.moveTo(...pt(run, s + bw, -bw * 0.18)); ctx.lineTo(...pt(run, s + seg - bw, -bw * 0.18));
      ctx.setLineDash([2.4 * U, 1.5 * U]); ctx.lineWidth = 0.45 * U; ctx.strokeStyle = alpha(WHITE, 0.9); ctx.stroke(); ctx.setLineDash([]);
      ctx.beginPath(); ctx.moveTo(...pt(run, s, bw * 0.3)); ctx.lineTo(...pt(run, s + seg, bw * 0.3));
      ctx.lineWidth = 0.3 * bw; ctx.strokeStyle = alpha("#000000", 0.12); ctx.stroke();
    }
    s += seg;
    if (s < run.len - 0.5) { ctx.beginPath(); ctx.moveTo(...pt(run, s, -bw / 2)); ctx.lineTo(...pt(run, s, bw / 2)); ctx.lineWidth = 0.5 * U; ctx.strokeStyle = INK; ctx.stroke(); }
  }
  ctx.beginPath();
  ctx.moveTo(...pt(run, 0, -bw / 2)); ctx.lineTo(...pt(run, run.len, -bw / 2));
  ctx.moveTo(...pt(run, 0, bw / 2)); ctx.lineTo(...pt(run, run.len, bw / 2));
  ctx.lineWidth = 0.6 * U; ctx.strokeStyle = INK; ctx.stroke();
}

// Where the top bar turns down the right margin: a gold quatrefoil round a square of colour.
function knot(ctx, x, y, L, pg, gold) {
  const { U, bw } = L, r0 = bw * 0.95, d = bw * 0.9;
  ctx.beginPath();
  for (const [dx, dy] of [[d, 0], [-d, 0], [0, d], [0, -d]]) { ctx.moveTo(x + dx + r0, y + dy); ctx.arc(x + dx, y + dy, r0, 0, TAU); }
  ctx.fillStyle = gold; ctx.fill(); ctx.lineWidth = 0.55 * U; ctx.strokeStyle = INK; ctx.stroke();
  const q = bw * 0.75;
  ctx.beginPath(); ctx.moveTo(x, y - q); ctx.lineTo(x + q, y); ctx.lineTo(x, y + q); ctx.lineTo(x - q, y); ctx.closePath();
  ctx.fillStyle = (pg.bar ?? [pg.frame])[0]; ctx.fill(); ctx.stroke();
  ctx.beginPath(); ctx.arc(x, y, 0.22 * q, 0, TAU); ctx.fillStyle = WHITE; ctx.fill();
}

// ---- Vine: a waving stem that scrolls at each crest into a leaf, a flower or gold --------------

function vineRun(ctx, run, L, pg, gold, r, birds) {
  const { P, U, bw } = L, [s0, s1] = span(run, P), { A, lam, phi } = run;
  const scroll = (x, y, a, len, curl, end, k) => {
    const pts = tendril(x, y, a, len, curl, 24), sw = 0.5 * bw;
    line(ctx, pts, sw + 1.1 * U, INK); line(ctx, pts, sw, pg.stem);
    const [mx, my, ma] = pts[Math.floor(pts.length * 0.4)], side = Math.sign(curl);
    leaf(ctx, mx, my, ma - side * 1.1, 0.5 * end, pg.leaves[(k + 1) % pg.leaves.length], gold, U, VINE);
    const [ex, ey, ea] = pts[pts.length - 1];
    if (k % 3 === 1) flower(ctx, ex, ey, 0.3 * end, ea, pg.flower, gold, U);
    else leaf(ctx, ex, ey, ea + side * 0.4, end, pg.leaves[k % pg.leaves.length], gold, U, VINE);
    if (k % 2 === 0) {
      const [bx, by, ba] = pts[Math.floor(pts.length * 0.7)], ox = Math.cos(ba - side * 1.6), oy = Math.sin(ba - side * 1.6);
      for (let j = 0; j < 3; j++) {
        const d = (0.16 + 0.1 * j) * end, x2 = bx + ox * d + Math.cos(ba) * (j - 1) * 0.12 * end, y2 = by + oy * d + Math.sin(ba) * (j - 1) * 0.12 * end;
        line(ctx, [[bx, by], [x2, y2]], 0.4 * U, INK); bezant(ctx, x2, y2, Math.max(1.1 * U, 0.07 * end), gold, U);
      }
    }
  };
  let k = r.int(0, 5);
  const first = Math.ceil(((s0 * TAU) / lam + phi - Math.PI / 2) / Math.PI);
  for (let c = first; ; c++) {
    const s = ((c * Math.PI + Math.PI / 2 - phi) * lam) / TAU;
    if (s > s1) break;
    if (s < s0) continue;
    const side = Math.sin((TAU * s) / lam + phi) > 0 ? 1 : -1;
    if (crowded(birds, run, s, side)) continue;
    const room = run.room[side > 0 ? 0 : 1] - A - bw / 2, end = Math.min(clamp(0.28 * P, 6, 34), room * 0.5);
    const len = Math.min((room - 0.6 * end) / 0.6, 0.85 * P);
    if (len < 0.25 * P) continue;
    const [x, y] = pt(run, s, run.off(s));
    scroll(x, y, run.ang + side * 0.75, len * r.range(0.85, 1), side * r.range(3, 3.8), end, k++);
  }
  for (const [cap, s, dir] of [[run.start, 0, -1], [run.end, run.len, 1]]) {
    if (cap !== "end") continue;
    const [x, y] = pt(run, s), a = Math.atan2(run.uy * dir, run.ux * dir), sd = r.chance(0.5) ? 1 : -1;
    scroll(x, y, a, 0.55 * P, sd * 3.4, clamp(0.26 * P, 6, 30), 1);
  }
  const pts = [];
  for (let s = 0; s <= run.len; s += 2) pts.push(pt(run, s, run.off(s)));
  pts.push(pt(run, run.len, run.off(run.len)));
  line(ctx, pts, bw + 1.2 * U, INK); line(ctx, pts, bw, pg.stem);
  ctx.save(); ctx.translate(-run.nx * bw * 0.2, -run.ny * bw * 0.2); line(ctx, pts, 0.28 * bw, alpha(WHITE, 0.45)); ctx.restore();
}

// ---- Penwork: red and blue hairlines with beads and feathered spirals --------------------------

function penRun(ctx, run, L, pg, gold, r, birds) {
  const { P, U } = L, [ca, cb] = pg.pen, o = 1.1 * U, [s0, s1] = span(run, P);
  const spiral = (x, y, a, len, curl, col) => {
    const pts = tendril(x, y, a, len, curl, 30), sd = Math.sign(curl);
    line(ctx, pts, 0.7 * U, col);
    ctx.beginPath();
    for (let j = 2; j < pts.length * 0.6; j += 2) {
      const [fx, fy, fa] = pts[j], nx = Math.cos(fa - sd * Math.PI / 2), ny = Math.sin(fa - sd * Math.PI / 2), f = 1.9 * U * (1 - j / pts.length);
      ctx.moveTo(fx, fy); ctx.lineTo(fx + nx * f + Math.cos(fa) * 0.6 * f, fy + ny * f + Math.sin(fa) * 0.6 * f);
    }
    ctx.lineWidth = 0.35 * U; ctx.strokeStyle = col; ctx.stroke();
    const [ex, ey] = pts[pts.length - 1];
    ctx.beginPath(); ctx.arc(ex, ey, 0.9 * U, 0, TAU); ctx.fillStyle = col === ca ? cb : ca; ctx.fill();
  };
  let side = r.chance(0.5) ? 1 : -1, i = 0;
  for (let s = s0; s < s1; s += 0.38 * P * r.range(0.85, 1.2), side = -side) {
    for (const sd of [side, -side]) {
      if (crowded(birds, run, s, sd)) continue;
      const room = run.room[sd > 0 ? 0 : 1] - o, len = Math.min(room * 1.5, 0.8 * P);
      if (len < 0.25 * P) continue;
      const [x, y] = pt(run, s, sd * o);
      spiral(x, y, run.ang + sd * r.range(1.0, 1.4), len * r.range(0.8, 1), sd * r.range(5.8, 7), i++ % 2 ? ca : cb);
      break;
    }
  }
  for (const [cap, s, dir] of [[run.start, 0, -1], [run.end, run.len, 1]]) {
    if (cap !== "end") continue;
    const [x, y] = pt(run, s);
    spiral(x, y, Math.atan2(run.uy * dir, run.ux * dir), 0.7 * P, (r.chance(0.5) ? 1 : -1) * 7, ca);
  }
  line(ctx, [pt(run, 0, o), pt(run, run.len, o)], 0.8 * U, ca);
  line(ctx, [pt(run, 0, -o), pt(run, run.len, -o)], 0.8 * U, cb);
  const wave = [];
  for (let s = 0; s <= run.len; s += 1.5) wave.push(pt(run, s, o * Math.sin((TAU * s) / (0.2 * P))));
  line(ctx, wave, 0.5 * U, ca);
  for (let s = 0.15 * P, j = 0; s < run.len; s += 0.26 * P, j++) {
    const [x, y] = pt(run, s, j % 2 ? o : -o);
    ctx.beginPath(); ctx.arc(x, y, 1.15 * U, 0, TAU); ctx.fillStyle = j % 2 ? cb : ca; ctx.fill();
  }
}

const KINDS = { ivy: ivyRun, vine: vineRun, pen: penRun };

// ---- The initial ------------------------------------------------------------------------------

function initial(ctx, scene, L, pg, letter, r) {
  const { dpr, kit } = scene, { P, U, px: x0, py: y0 } = L, pen = pg.kind === "pen";
  const N = Math.max(16, Math.round(P * dpr)), k = N / P;
  const sheet = () => {
    const c = kit.canvas(N, N), g = c.getContext("2d");
    g.setTransform(k, 0, 0, k, -x0 * k, -y0 * k); g.lineJoin = "round"; g.lineCap = "round";
    return [c, g];
  };
  const fw = pen ? 0 : Math.max(2.5 * U, 0.075 * P), fx = x0 + fw, fy = y0 + fw, fs = P - 2 * fw;
  const model = (g) => {
    const gr = g.createLinearGradient(x0, y0, x0 + P, y0 + P);
    gr.addColorStop(0, "rgba(255,255,255,0.26)"); gr.addColorStop(0.5, "rgba(255,255,255,0)"); gr.addColorStop(1, "rgba(20,10,5,0.22)");
    g.fillStyle = gr; g.fillRect(x0, y0, P, P);
  };

  if (!pen) {
    const g = goldLeaf(ctx, L.gold);
    ctx.fillStyle = "rgba(70,48,28,0.2)"; ctx.fillRect(x0 + 1.2 * U, y0 + 1.6 * U, P, P); // the gesso's edge
    ctx.fillStyle = pg.frame === "gold" ? g : pg.frame; ctx.fillRect(x0, y0, P, P);
    if (pg.frame !== "gold") { ctx.lineWidth = 0.45 * U; ctx.strokeStyle = alpha(WHITE, 0.85); ctx.strokeRect(x0 + fw / 2, y0 + fw / 2, P - fw, P - fw); }
    ctx.fillStyle = pg.field === "gold" ? g : pg.field; ctx.fillRect(fx, fy, fs, fs);
    if (pg.field === "gold") punch(ctx, fx, fy, fs, U, P); else diaper(ctx, fx, fy, fs, pg.field, U, P);
    ctx.strokeStyle = INK; ctx.lineWidth = 0.8 * U; ctx.strokeRect(x0, y0, P, P);
    ctx.lineWidth = 0.5 * U; ctx.strokeRect(fx, fy, fs, fs);
  }

  // The letter, fitted to the field.
  const [mc, mg] = sheet();
  mg.font = `800 100px "Grenze Gotisch", serif`;
  const m = mg.measureText(letter);
  const sc = (fs * (pen ? 0.62 : 0.78)) / Math.max(1, m.actualBoundingBoxLeft + m.actualBoundingBoxRight, m.actualBoundingBoxAscent + m.actualBoundingBoxDescent);
  const size = 100 * sc, font = `800 ${size}px "Grenze Gotisch", serif`;
  const gx = x0 + P / 2 - ((m.actualBoundingBoxRight - m.actualBoundingBoxLeft) * sc) / 2;
  const gy = y0 + P / 2 + ((m.actualBoundingBoxAscent - m.actualBoundingBoxDescent) * sc) / 2;
  const glyph = (g, how) => { g.font = font; g[how](letter, gx, gy); };
  mg.fillStyle = "#ffffff"; glyph(mg, "fillText");

  // Its counters: what the outside can't reach without crossing the letter.
  const a = mg.getImageData(0, 0, N, N).data, out = new Uint8Array(N * N), q = new Int32Array(N * N);
  let qh = 0, qt = 0;
  const push = (i) => { if (!out[i] && a[i * 4 + 3] < 100) { out[i] = 1; q[qt++] = i; } };
  for (let i = 0; i < N; i++) { push(i); push((N - 1) * N + i); push(i * N); push(i * N + N - 1); }
  while (qh < qt) {
    const i = q[qh++], x = i % N, y = (i / N) | 0;
    if (x > 0) push(i - 1); if (x < N - 1) push(i + 1); if (y > 0) push(i - N); if (y < N - 1) push(i + N);
  }
  const [cc, cg] = sheet(), ci = cg.createImageData(N, N);
  for (let i = 0; i < N * N; i++) {
    if (out[i]) continue;
    const x = i % N, y = (i / N) | 0;
    if ((x > 0 && out[i - 1]) || (x < N - 1 && out[i + 1]) || (y > 0 && out[i - N]) || (y < N - 1 && out[i + N])) continue;
    ci.data[i * 4] = ci.data[i * 4 + 1] = ci.data[i * 4 + 2] = 255; ci.data[i * 4 + 3] = 255 - a[i * 4 + 3];
  }
  cg.putImageData(ci, 0, 0);
  const [dc, dg] = sheet();
  if (pen) {
    // Frogspawn: little rings with a dot in each.
    const sp = 3.4 * U, rings = new Path2D(), dots = new Path2D();
    for (let j = 0, y = y0; y < y0 + P; y += sp * 0.87, j++) for (let x = x0 + (j % 2) * sp * 0.5; x < x0 + P; x += sp) {
      const X = x + r.range(-0.3, 0.3) * U, Y = y + r.range(-0.3, 0.3) * U;
      rings.moveTo(X + 1.15 * U, Y); rings.arc(X, Y, 1.15 * U, 0, TAU); dots.moveTo(X + 0.4 * U, Y); dots.arc(X, Y, 0.4 * U, 0, TAU);
    }
    dg.lineWidth = 0.4 * U; dg.strokeStyle = pg.pen[1]; dg.stroke(rings); dg.fillStyle = pg.pen[0]; dg.fill(dots);
  } else {
    dg.fillStyle = pg.counter; dg.fillRect(x0, y0, P, P); model(dg);
    const sp = Math.max(4.5 * U, 0.12 * P), dots = new Path2D();
    for (let j = 0, y = y0 + sp / 2; y < y0 + P; y += sp, j++) for (let x = x0 + sp / 2 + (j % 2) * sp / 2; x < x0 + P; x += sp) for (let t = 0; t < 3; t++) {
      const an = -Math.PI / 2 + (t * TAU) / 3, cx = x + Math.cos(an) * 0.55 * U, cy = y + Math.sin(an) * 0.55 * U;
      dots.moveTo(cx + 0.42 * U, cy); dots.arc(cx, cy, 0.42 * U, 0, TAU);
    }
    dg.fillStyle = alpha(WHITE, 0.9); dg.fill(dots);
  }
  dg.setTransform(1, 0, 0, 1, 0, 0); dg.globalCompositeOperation = "destination-in"; dg.drawImage(cc, 0, 0);

  const [lc, lg] = sheet();
  if (pen) {
    // Penwork echoing the letter's outline, outermost first so the inner ring keeps the outer.
    const [ec, eg] = sheet(), lw = 0.8 * U;
    for (const [o, col] of [[5.4 * U, pg.pen[0]], [2.8 * U, pg.pen[1]]]) {
      eg.globalCompositeOperation = "source-over"; eg.strokeStyle = col; eg.lineWidth = 2 * o + lw; glyph(eg, "strokeText");
      eg.globalCompositeOperation = "destination-out"; eg.lineWidth = 2 * o - lw; glyph(eg, "strokeText");
    }
    eg.fillStyle = "#000000"; glyph(eg, "fillText");
    ctx.drawImage(ec, x0, y0, P, P);
    // The letter split down its middle, vermilion and blue, with a waved line of bare vellum between.
    const [ca, cb] = pg.pen, sx = x0 + P / 2;
    lg.fillStyle = ca; glyph(lg, "fillText");
    lg.globalCompositeOperation = "source-atop"; lg.fillStyle = cb; lg.fillRect(sx, y0, P, P);
    lg.beginPath();
    for (let y = y0; y <= y0 + P; y += 1) { const x = sx + 0.8 * U * Math.sin((y - y0) / (1.5 * U)); y === y0 ? lg.moveTo(x, y) : lg.lineTo(x, y); }
    lg.lineWidth = 0.9 * U; lg.strokeStyle = VELLUM; lg.stroke();
  } else {
    // Colour drawn round inside its edge with a white line; gold with a line tooled darker.
    const goldL = pg.ink === "gold", ink = goldL ? goldLeaf(lg, L.gold) : pg.ink;
    const d1 = Math.max(0.75 * U, 0.03 * size), t = Math.max(0.55 * U, 0.016 * size);
    lg.fillStyle = ink; glyph(lg, "fillText");
    lg.globalCompositeOperation = "source-atop";
    lg.strokeStyle = goldL ? GOLD[0] : WHITE; lg.lineWidth = 2 * (d1 + t); glyph(lg, "strokeText");
    lg.strokeStyle = ink; lg.lineWidth = 2 * d1; glyph(lg, "strokeText");
    if (!goldL) model(lg);
  }
  lg.globalCompositeOperation = "source-over"; lg.strokeStyle = INK; lg.lineWidth = 0.75 * U; glyph(lg, "strokeText");
  ctx.drawImage(dc, x0, y0, P, P);
  ctx.drawImage(lc, x0, y0, P, P);
}

// Punched gold: a ring of tool marks inside the field's edge.
function punch(ctx, x, y, s, U, P) {
  const i = Math.max(2.2 * U, 0.08 * P), side = s - 2 * i, n = Math.max(1, Math.round(side / (2.4 * U))), rr = 0.42 * U;
  ctx.beginPath();
  for (let k = 0; k < n; k++) {
    const t = (k / n) * side;
    for (const [px, py] of [[x + i + t, y + i], [x + s - i, y + i + t], [x + s - i - t, y + s - i], [x + i, y + s - i - t]]) { ctx.moveTo(px + rr, py); ctx.arc(px, py, rr, 0, TAU); }
  }
  ctx.fillStyle = alpha(GOLD[0], 0.7); ctx.fill();
}

// A coloured field diapered: a lozenge lattice in a lighter tone with a white trefoil in each.
function diaper(ctx, x, y, s, col, U, P) {
  const sp = Math.max(6 * U, 0.17 * P);
  ctx.save();
  ctx.beginPath(); ctx.rect(x, y, s, s); ctx.clip();
  const gr = ctx.createLinearGradient(x, y, x + s, y + s);
  gr.addColorStop(0, "rgba(255,255,255,0.14)"); gr.addColorStop(1, "rgba(10,5,20,0.18)");
  ctx.fillStyle = gr; ctx.fillRect(x, y, s, s);
  ctx.beginPath();
  for (let c = -s; c <= 2 * s; c += sp) { ctx.moveTo(x + c, y); ctx.lineTo(x + c - s, y + s); ctx.moveTo(x + c - s, y); ctx.lineTo(x + c, y + s); }
  ctx.lineWidth = 0.5 * U; ctx.strokeStyle = alpha(WHITE, 0.32); ctx.stroke();
  ctx.beginPath();
  const n = Math.ceil(s / sp) + 2;
  for (let a = -n; a <= 2 * n; a++) for (let b = -n; b <= n; b++) {
    const X = x + ((a + b + 1) * sp) / 2, Y = y + ((a - b) * sp) / 2;
    if (X < x - 2 || X > x + s + 2 || Y < y - 2 || Y > y + s + 2) continue;
    for (let t = 0; t < 3; t++) { const an = -Math.PI / 2 + (t * TAU) / 3, cx = X + Math.cos(an) * 0.6 * U, cy = Y + Math.sin(an) * 0.6 * U; ctx.moveTo(cx + 0.45 * U, cy); ctx.arc(cx, cy, 0.45 * U, 0, TAU); }
  }
  ctx.fillStyle = alpha(WHITE, 0.85); ctx.fill();
  ctx.restore();
}

// ---- Birds ------------------------------------------------------------------------------------

function perch(ctx, b, L, pg, gold) {
  const { U } = L, sz = b.size;
  if (!b.on) {
    // A twig across the run, a leaf at each end, for the bird to stand on.
    const x0 = b.x - 0.62 * sz, x1 = b.x + 0.62 * sz;
    ctx.beginPath(); ctx.moveTo(x0, b.y + 0.03 * sz); ctx.quadraticCurveTo(b.x, b.y + 0.06 * sz, x1, b.y - 0.02 * sz);
    if (pg.kind === "vine") { ctx.lineWidth = 0.35 * L.bw + 1.1 * U; ctx.strokeStyle = INK; ctx.stroke(); ctx.lineWidth = 0.35 * L.bw; ctx.strokeStyle = pg.stem; ctx.stroke(); }
    else { ctx.lineWidth = 0.8 * U; ctx.strokeStyle = pg.kind === "pen" ? pg.pen[0] : INK; ctx.stroke(); }
    const s = Math.max(5, 0.3 * sz), shape = pg.kind === "vine" ? VINE : IVY;
    const col = pg.kind === "pen" ? pg.pen[1] : pg.leaves[pg.leaves.length - 1];
    leaf(ctx, x0, b.y + 0.03 * sz, Math.PI + 0.25, s, col, gold, U, shape);
    leaf(ctx, x1, b.y - 0.02 * sz, -0.25, s, pg.kind === "pen" ? pg.pen[0] : "gold", gold, U, shape);
  }
  bird(ctx, b.x + b.face * 0.05 * sz, b.y, sz, b.face, BIRDS[pg.bird]);
}

// A small bird perched with its feet at (x, y), facing right (face 1) or left (-1), s across.
function bird(ctx, x, y, s, face, sp) {
  const tl = sp.tl ?? 1, bl = sp.bl ?? 0.15, lw = 0.6 / s;
  ctx.save();
  ctx.translate(x, y); ctx.scale(face * s, s);
  ctx.lineJoin = "round"; ctx.lineCap = "round"; ctx.strokeStyle = INK; ctx.lineWidth = lw;
  ctx.beginPath();
  ctx.moveTo(0.02, -0.16); ctx.lineTo(-0.01, 0); ctx.moveTo(0.12, -0.16); ctx.lineTo(0.1, 0);
  ctx.moveTo(-0.08, 0); ctx.lineTo(0.06, 0); ctx.moveTo(0.03, 0); ctx.lineTo(0.17, 0);
  ctx.stroke();
  const ex = -0.38 - 0.49 * tl, ey = -0.32 + 0.18 * tl, hw = 0.05 + 0.02 * tl;
  ctx.beginPath(); ctx.moveTo(-0.28, -0.44); ctx.lineTo(ex - 0.34 * hw, ey - 0.94 * hw); ctx.lineTo(ex + 0.34 * hw, ey + 0.94 * hw); ctx.lineTo(-0.34, -0.24); ctx.closePath();
  ctx.fillStyle = sp.tail; ctx.fill(); ctx.stroke();
  const B = new Path2D();
  B.moveTo(-0.42, -0.36);
  B.bezierCurveTo(-0.2, -0.58, 0.05, -0.62, 0.16, -0.66);
  B.bezierCurveTo(0.2, -0.84, 0.44, -0.86, 0.47, -0.68);
  B.bezierCurveTo(0.48, -0.6, 0.44, -0.55, 0.37, -0.5);
  B.bezierCurveTo(0.35, -0.3, 0.2, -0.15, 0.0, -0.14);
  B.bezierCurveTo(-0.2, -0.13, -0.36, -0.2, -0.42, -0.36);
  B.closePath();
  ctx.fillStyle = sp.body; ctx.fill(B);
  ctx.save(); ctx.clip(B);
  for (const [name, col] of sp.patches) { const [cx, cy, rx, ry, rot] = PATCH[name]; ctx.beginPath(); ctx.ellipse(cx, cy, rx, ry, rot, 0, TAU); ctx.fillStyle = col; ctx.fill(); }
  const gr = ctx.createLinearGradient(0, -0.84, 0, -0.14);
  gr.addColorStop(0, "rgba(255,255,255,0.12)"); gr.addColorStop(1, "rgba(40,25,15,0.14)");
  ctx.fillStyle = gr; ctx.fillRect(-1, -1, 2, 1);
  ctx.restore();
  ctx.stroke(B);
  const W = new Path2D();
  W.moveTo(0.22, -0.5); W.bezierCurveTo(0.02, -0.64, -0.3, -0.56, -0.64, -0.3); W.bezierCurveTo(-0.32, -0.27, 0.02, -0.28, 0.22, -0.5); W.closePath();
  ctx.fillStyle = sp.wing; ctx.fill(W);
  if (sp.bar) {
    ctx.save(); ctx.clip(W);
    ctx.beginPath(); ctx.ellipse(-0.06, -0.44, 0.09, 0.16, 0.5, 0, TAU); ctx.fillStyle = sp.bar; ctx.fill();
    if (sp.barred) { ctx.beginPath(); for (const o of [-0.1, -0.04, 0.02]) { ctx.moveTo(o, -0.56); ctx.lineTo(o - 0.06, -0.32); } ctx.lineWidth = lw * 0.9; ctx.stroke(); ctx.lineWidth = lw; }
    ctx.restore();
  }
  ctx.stroke(W);
  ctx.beginPath(); ctx.moveTo(-0.2, -0.36); ctx.lineTo(-0.5, -0.31); ctx.moveTo(-0.22, -0.42); ctx.lineTo(-0.46, -0.35);
  ctx.lineWidth = lw * 0.7; ctx.strokeStyle = alpha(WHITE, 0.5); ctx.stroke();
  ctx.lineWidth = lw; ctx.strokeStyle = INK;
  ctx.beginPath(); ctx.moveTo(0.45, -0.71); ctx.lineTo(0.46 + bl, -0.655); ctx.lineTo(0.44, -0.6); ctx.closePath();
  ctx.fillStyle = sp.beak; ctx.fill(); ctx.stroke();
  ctx.beginPath(); ctx.arc(0.37, -0.7, 0.032, 0, TAU); ctx.fillStyle = INK; ctx.fill();
  ctx.beginPath(); ctx.arc(0.378, -0.708, 0.011, 0, TAU); ctx.fillStyle = WHITE; ctx.fill();
  ctx.restore();
}

// ---- The tile: bare vellum --------------------------------------------------------------------

function tile(ctx, { size: S, paper, noise, stream, kit }) {
  ctx.fillStyle = paper; ctx.fillRect(0, 0, S, S);
  // The flesh side's slow mottle: a small field that wraps, each pixel j standing for (j - 0.5) s,
  // drawn large and smooth so its copies meet at the edges.
  const n = 64, s = S / n;
  const f = kit.periodic((x, y) => noise.fbm(x / 150, y / 150, 3) + 0.45 * noise.fbm(x / 45 + 20, y / 45 - 7, 2), S);
  const c = kit.canvas(n + 2, n + 2), g = c.getContext("2d"), img = g.createImageData(n + 2, n + 2);
  const lo = rgbOf(kit.mix(paper, "#fbfaf6", 0.5)), hi = rgbOf(kit.mix(paper, "#d6d4ca", 0.3));
  for (let j = 0; j < n + 2; j++) for (let i = 0; i < n + 2; i++) {
    const t = clamp(0.5 + 0.9 * f((i - 0.5) * s, (j - 0.5) * s), 0, 1), o = (j * (n + 2) + i) * 4;
    for (let q = 0; q < 3; q++) img.data[o + q] = lo[q] + (hi[q] - lo[q]) * t;
    img.data[o + 3] = 255;
  }
  g.putImageData(img, 0, 0);
  ctx.save();
  ctx.imageSmoothingEnabled = true;
  ctx.drawImage(c, -s, -s, (n + 2) * s, (n + 2) * s);
  ctx.restore();
  ctx.lineCap = "round"; ctx.lineJoin = "round";

  // Veins, faint and grey-lilac, each with a soft edge and a fine core.
  const vr = stream("veins"), lilac = "#8e86a2";
  for (let v = 0; v < 3; v++) {
    let x = vr.range(0, S), y = vr.range(0, S), a = vr.range(0, TAU);
    const pts = [[x, y]];
    for (let i = 0; i < 40; i++) { a += noise.n2(x / 90 + v * 7, y / 90) * 0.35 + vr.range(-0.15, 0.15); x += Math.cos(a) * 6; y += Math.sin(a) * 6; pts.push([x, y]); }
    const k0 = vr.int(10, 26), branch = [pts[k0]];
    let bx = pts[k0][0], by = pts[k0][1], ba = a + vr.range(0.6, 1.2) * (vr.chance(0.5) ? 1 : -1);
    for (let i = 0; i < 12; i++) { ba += vr.range(-0.25, 0.25); bx += Math.cos(ba) * 5; by += Math.sin(ba) * 5; branch.push([bx, by]); }
    kit.around(S, (dx, dy) => {
      for (const [p, wide, thin] of [[pts, 3.2, 0.7], [branch, 2.4, 0.5]]) {
        ctx.beginPath(); ctx.moveTo(p[0][0] + dx, p[0][1] + dy);
        for (const [px, py] of p) ctx.lineTo(px + dx, py + dy);
        ctx.lineWidth = wide; ctx.strokeStyle = alpha(lilac, 0.05); ctx.stroke();
        ctx.lineWidth = thin; ctx.strokeStyle = alpha(lilac, 0.17); ctx.stroke();
      }
    });
  }

  // Hair follicles, in twos and threes, thick in some patches and absent in others.
  const fr = stream("hair"), dens = kit.periodic((x, y) => noise.fbm(x / 70 + 50, y / 70 + 50, 2), S);
  const buckets = [new Path2D(), new Path2D(), new Path2D()];
  const dot = (p, x, y, r0) => kit.around(S, (dx, dy) => {
    const X = x + dx, Y = y + dy;
    if (X > -2 && X < S + 2 && Y > -2 && Y < S + 2) { p.moveTo(X + r0, Y); p.arc(X, Y, r0, 0, TAU); }
  });
  for (let i = 0; i < 2600; i++) {
    const x = fr.range(0, S), y = fr.range(0, S);
    if (dens(x, y) < fr.range(-0.05, 0.6)) continue;
    const m = fr.int(2, 3), a = fr.range(0, TAU);
    for (let q = 0; q < m; q++) dot(buckets[fr.int(0, 2)], x + Math.cos(a + q * 2.1) * 1.1, y + Math.sin(a + q * 2.1) * 1.1, fr.range(0.3, 0.5));
  }
  buckets.forEach((p, k) => { ctx.fillStyle = alpha("#7a7670", [0.13, 0.21, 0.31][k]); ctx.fill(p); });

  // A column of prickings, the scribe's guide holes, as small wedges with a pale lip.
  const pr = stream("prick"), cx = pr.range(0.1, 0.9) * S, cy = pr.range(0, S), gap = S / 14, hole = "#5f5870";
  for (let i = 0; i < 7; i++) {
    const x = cx + pr.range(-1.2, 1.2), y = cy + i * gap + pr.range(-1.5, 1.5);
    kit.around(S, (dx, dy) => {
      const X = x + dx, Y = y + dy;
      ctx.beginPath(); ctx.moveTo(X - 0.9, Y - 1.4); ctx.lineTo(X + 0.9, Y - 1.4); ctx.lineTo(X, Y + 1.6); ctx.closePath();
      ctx.fillStyle = alpha(hole, 0.5); ctx.fill();
      ctx.beginPath(); ctx.moveTo(X - 1, Y - 1.8); ctx.lineTo(X + 1, Y - 1.8);
      ctx.lineWidth = 0.6; ctx.strokeStyle = alpha("#ffffff", 0.6); ctx.stroke();
    });
  }

  // An old repair: a slit in the skin sewn shut with a faded thread.
  const rr = stream("repair"), rx = rr.range(0, S), ry = rr.range(0, S), ra = rr.range(-0.6, 0.6) + Math.PI / 2, half = 17;
  const ux = Math.cos(ra), uy = Math.sin(ra), nx = -uy, ny = ux, bend = rr.range(-3, 3);
  kit.around(S, (dx, dy) => {
    const X = rx + dx, Y = ry + dy, on = (t, o) => [X + ux * t * half + nx * (o + bend * (1 - t * t)), Y + uy * t * half + ny * (o + bend * (1 - t * t))];
    ctx.beginPath(); ctx.moveTo(...on(-1, 0)); for (let t = -0.9; t <= 1.001; t += 0.1) ctx.lineTo(...on(t, 0));
    ctx.lineWidth = 0.7; ctx.strokeStyle = alpha(hole, 0.32); ctx.stroke();
    ctx.beginPath(); ctx.moveTo(...on(-1, 0.8)); for (let t = -0.9; t <= 1.001; t += 0.1) ctx.lineTo(...on(t, 0.8));
    ctx.lineWidth = 0.6; ctx.strokeStyle = alpha("#ffffff", 0.5); ctx.stroke();
    ctx.beginPath();
    for (let k = 0; k < 6; k++) { const t = -0.85 + (k + 0.5) * (1.7 / 6), [ax, ay] = on(t - 0.06, -3), [bx, by] = on(t + 0.06, 3); ctx.moveTo(ax, ay); ctx.lineTo(bx, by); }
    ctx.lineWidth = 0.9; ctx.strokeStyle = alpha("#71857a", 0.42); ctx.stroke();
  });

  kit.grain(ctx, S, S, 0.03, "illumination:tile", 128);
}
