// Blueprint: a sheet of engineering drawings, c.1900, printed as a blueprint: a machine's views in
// white line on the Prussian blue of a cyanotype.
//
// Technique: one shader pass paints the print's ground, the sensitised paper's blue with its blotchy
// coating, cloudy formation and fibres, and grain goes over it. The drawing is canvas line work in a
// layer of its own, drawn as a draughtsman would: a sheet border with its zone marks and centring
// arrows, then each view along a strip, in its local frame (rotated a quarter turn in a gutter, so its
// lettering reads from the right, as aligned dimensions do), with the period's conventions: three line
// weights, chain centre lines, hidden lines dashed, alternate positions in phantom, parts in section
// hatched at 45°, neighbouring parts hatched the other way, shafts and arms never hatched, dimensions
// with slender arrowheads and their values in imperial feet, inches and quarters, numbered balloons,
// a caption before each view, and a title block. The layer is printed onto the ground with a little
// bleed (the light spreading through the tracing), so the white sits in the blue rather than on it.
//
// Calm: the text's box (kit.textBox) shows the drawing only as faint ghost lines, recoloured to lie
// between the ground and the veil's colour, so the veil never touches them; the white starts a
// little outside the box, easing in. The ground itself sits under the veil in every channel (printOf),
// so a block of text never dims or greys the blue under it. On a desktop card the views run down the
// gutters, the title block at the foot of one; on a phone they lie across the foot, under the text,
// with the title block in the corner.
//
// Who the agent is: its slot picks the machine (spur gearing, a horizontal steam engine, line
// shafting) and its place `at` the print (Prussian blue, an aged teal, violet, a Vandyke brownprint,
// a toned green, a faded slate), so agents side by side differ in both. Its seed sets the rest: tooth counts,
// which parts ride the shaft, the crank's angle, the scale, the drawing number, who drew it and when.
//
// The tile is the tracing before it was printed: faint pale-blue construction on white paper, centre
// marks, compass arcs, a bisector's crossed arcs, short dimensions, scattered and never ruled.
//
// What it keeps clear of: a ruled grid (graph paper, which Max found busy), white near the text (the
// veil would pull it to grey as text slides over), and a ground brighter in blue than the veil, which
// would grey every block of text into a band.
import { pageVeil, fromOklch, rgb, mix, hash } from "./theme.js";

const TAU = Math.PI * 2;

const PALETTE = {
  paper: "#0c1d38", tint: "#11264a", ink: "#f6f9fc", body: "#b4c4da", muted: "#8597b2", line: "#24406a",
  accent: "#8fd3f0", figure: ["#8fd3f0", "#e6d48c", "#f0a395", "#a3dcb2"], cover_ink: "#f6f9fc", cover_body: "#c2cfe2",
};

// The prints, in slot order: the ground's hue and the most chroma it may have, and the fine lines' tint.
const PRINTS = [
  { h: 258, C: 0.095, fine: [0.86, 0.06, 228] },  // Prussian blue
  { h: 205, C: 0.06, fine: [0.88, 0.05, 195] },   // a cyanotype aged toward teal
  { h: 298, C: 0.1, fine: [0.87, 0.05, 285] },    // violet
  { h: 55, C: 0.05, fine: [0.9, 0.035, 85] },     // a Vandyke brownprint
  { h: 155, C: 0.06, fine: [0.88, 0.05, 175] },   // green, as a toned print goes
  { h: 250, C: 0.025, fine: [0.87, 0.03, 235] },  // slate, a print faded grey
];
const GROUND_L = 0.33;

// The print for a place: its ground at the most chroma that keeps every channel under the veil's,
// whatever the veil's own chroma (the mean of the column, lines and all, may be greyer than the
// ground), so a veil leaves the blue as it is; and the inks drawn on it.
function printOf(at) {
  const P = PRINTS[Math.round(at * PRINTS.length) % PRINTS.length];
  let ground = fromOklch(GROUND_L, 0, P.h), cap = [255, 255, 255];
  for (let C = P.C; C >= 0; C -= 0.005) {
    const g = fromOklch(GROUND_L, C, P.h), G = rgb(g);
    const caps = [g, fromOklch(GROUND_L, Math.min(C, 0.025), P.h)].map((t) => rgb(pageVeil(PALETTE, t).colour));
    cap = [0, 1, 2].map((i) => Math.min(caps[0][i], caps[1][i]));
    ground = g;
    if (G.every((x, i) => x <= cap[i] * 0.94)) break;
  }
  const veil = "#" + cap.map((x) => x.toString(16).padStart(2, "0")).join("");
  return { ground, veil, white: fromOklch(0.97, 0.012, P.h), fine: fromOklch(...P.fine), phantom: mix(ground, veil, 0.5) };
}

const GROUND = `precision highp float;
uniform vec2 u_res;
uniform vec3 u_g;
uniform float u_seed, u_px;
float hash(vec2 p){ p = fract(p * vec2(123.34, 456.21) + u_seed); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float vn(vec2 p){ vec2 i = floor(p), f = fract(p); vec2 u = f * f * (3. - 2. * f);
  return mix(mix(hash(i), hash(i + vec2(1., 0.)), u.x), mix(hash(i + vec2(0., 1.)), hash(i + vec2(1., 1.)), u.x), u.y); }
float fbm(vec2 p){ float s = 0., a = .5; for (int i = 0; i < 4; i++) { s += a * vn(p); p = p * 2.03 + vec2(17.1, 9.2); a *= .5; } return s / .9375; }
void main(){
  vec2 q = vec2(gl_FragCoord.x, u_res.y - gl_FragCoord.y) * u_px;
  // The coating's blotches, the paper's cloudy formation, and its fibres, never lighter than the ground.
  float blot = fbm(q / 230.);
  float cloud = fbm(q / 44. + 7.);
  float fibre = vn(vec2(q.x * .8 + q.y * .3, q.y * .16 - q.x * .09));
  float f = .955 + .06 * smoothstep(.3, .75, blot) - .04 * smoothstep(.45, .8, cloud) + .022 * (fibre - .5);
  gl_FragColor = vec4(u_g * min(f, 1.012), 1.);
}`;

// ---- The draughtsman's kit, in a view's local frame: x along its axis, y across, `S.o` the side away
// from the text, where dimensions and balloons go.

function pen(d, S, kind) {
  const k = S.k;
  d.setLineDash(kind === "centre" ? [8 * k, 2 * k, 1.4 * k, 2 * k] : kind === "hidden" ? [2.6 * k, 1.6 * k] : kind === "phantom" ? [9 * k, 1.8 * k, 1.3 * k, 1.8 * k, 1.3 * k, 1.8 * k] : []);
  d.lineWidth = { heavy: 1.25, medium: 0.8, thin: 0.55, centre: 0.55, hidden: 0.7, phantom: 0.6 }[kind] * k;
  d.strokeStyle = kind === "heavy" || kind === "medium" || kind === "hidden" ? S.white : S.fine;
  d.globalAlpha = kind === "heavy" ? 1 : kind === "medium" ? 0.92 : 0.82;
}
function seg(d, x1, y1, x2, y2) { d.beginPath(); d.moveTo(x1, y1); d.lineTo(x2, y2); d.stroke(); }
function ring(d, x, y, r) { d.beginPath(); d.arc(x, y, Math.max(0.1, r), 0, TAU); d.stroke(); }
function box(d, x, y, w, h) { d.beginPath(); d.rect(x, y, w, h); d.stroke(); }
function erase(d, path) { d.save(); d.setLineDash([]); d.globalAlpha = 1; d.globalCompositeOperation = "destination-out"; d.fill(path); d.restore(); }
function disc(x, y, r) { const p = new Path2D(); p.arc(x, y, r, 0, TAU); return p; }
function centreMark(d, S, x, y, r) { pen(d, S, "centre"); const e = r + 3.5 * S.k; seg(d, x - e, y, x + e, y); seg(d, x, y - e, x, y + e); }
function arrow(d, S, x, y, ang) {
  d.save(); d.translate(x, y); d.rotate(ang); d.setLineDash([]); d.fillStyle = S.fine; d.globalAlpha = 0.9;
  d.beginPath(); d.moveTo(0, 0); d.lineTo(-4 * S.k, 1.05 * S.k); d.lineTo(-4 * S.k, -1.05 * S.k); d.closePath(); d.fill(); d.restore();
}
function font(d, px, weight) { d.font = `${weight} ${px.toFixed(1)}px "Archivo", sans-serif`; }
// Lettering at `px` CSS px, shrunk to `fit` wide if given; none so small it would read as dirt.
function letter(d, S, text, x, y, px, { weight = 500, align = "center", fit = 0 } = {}) {
  font(d, px, weight);
  if (fit) { const tw = d.measureText(text).width; if (tw > fit) { px *= fit / tw; font(d, px, weight); } }
  if (px < 4.2) return;
  d.setLineDash([]); d.textAlign = align; d.textBaseline = "middle"; d.fillStyle = S.white; d.globalAlpha = 0.9;
  d.fillText(text, x, y);
}
function write(d, S, text, x, y, size = 1, opts) { letter(d, S, text, x, y, S.text * size, opts); }
function widthOf(d, S, text, size = 1, weight = 500) { font(d, S.text * size, weight); return d.measureText(text).width; }
// A dimension along x between x1 and x2 at height y, its extension lines from y1 and y2, its value set
// in a break of the line, or past its end when the break would not fit.
function dimX(d, S, x1, y1, x2, y2, y, text) {
  const k = S.k, s = (from) => Math.sign(y - from) || 1;
  pen(d, S, "thin");
  if (y1 !== null) seg(d, x1, y1 + s(y1) * 1.5 * k, x1, y + s(y1) * 2.5 * k);
  if (y2 !== null) seg(d, x2, y2 + s(y2) * 1.5 * k, x2, y + s(y2) * 2.5 * k);
  const tw = text ? widthOf(d, S, text) : 0, mid = (x1 + x2) / 2, room = x2 - x1 - 10 * k;
  if (text && tw + 4 * k < room) {
    seg(d, x1, y, mid - tw / 2 - 2 * k, y); seg(d, mid + tw / 2 + 2 * k, y, x2, y);
    write(d, S, text, mid, y);
  } else {
    seg(d, x1, y, x2, y);
    if (text) write(d, S, text, x2 + 3 * k, y, 1, { align: "left" });
  }
  arrow(d, S, x1, y, Math.PI); arrow(d, S, x2, y, 0);
}
// A numbered balloon at (bx, by), its leader to a dot on the part at (x, y).
function balloon(d, S, n, x, y, bx, by) {
  const k = S.k, r = 3.8 * k, a = Math.atan2(y - by, x - bx);
  pen(d, S, "thin"); seg(d, bx + r * Math.cos(a), by + r * Math.sin(a), x, y); ring(d, bx, by, r);
  d.setLineDash([]); d.fillStyle = S.fine; d.beginPath(); d.arc(x, y, 0.8 * k, 0, TAU); d.fill();
  write(d, S, String(n), bx, by + 0.2 * k, 0.85, { weight: 600 });
}
// Section lining: 45° lines (the other way when flip is -1) across `bb` ([x0, y0, x1, y1]), clipped to
// `path`, on a lattice shared by every part, so one part's lining runs on unbroken.
function hatch(d, S, path, bb, flip = 1, gap = 1, rule = "nonzero") {
  const [x0, y0, x1, y1] = bb, g = 3 * S.k * gap;
  d.save(); d.clip(path, rule); pen(d, S, "thin"); d.globalAlpha = 0.72; d.beginPath();
  const lo = flip > 0 ? x0 - y1 : x0 + y0, hi = flip > 0 ? x1 - y0 : x1 + y1;
  for (let c = Math.floor(lo / g) * g; c <= hi; c += g) { d.moveTo(c + flip * y0, y0); d.lineTo(c + flip * y1, y1); }
  d.stroke(); d.restore();
}
// A part in section: its region lined, then outlined.
function section(d, S, path, bb, flip, gap = 1, rule = "nonzero") { hatch(d, S, path, bb, flip, gap, rule); pen(d, S, "heavy"); d.stroke(path); }
function rectPath(...rects) { const p = new Path2D(); for (const [x, y, w, h] of rects) p.rect(x, Math.min(y, y + h), w, Math.abs(h)); return p; }
// A length in imperial feet, inches and quarters.
function inches(v) {
  const q = Math.round(v * 4) / 4, ft = Math.floor(q / 12), i = q - ft * 12, whole = Math.floor(i), fr = ["", "¼", "½", "¾"][Math.round((i - whole) * 4)];
  const ins = `${whole || (fr ? "" : 0)}${fr}"`;
  return ft ? `${ft}' ${ins}` : ins;
}

// A wheel seen face on: a spur wheel of z teeth (pitch radius r), or a pulley or flywheel rim (z = 0),
// with arms (a revolved section on one), or a plain web with lightening holes, its hub, bore and
// keyway, and centre lines. It hides whatever was drawn behind it.
function wheel(d, S, x, y, r, z, phase, arms) {
  const k = S.k, m = z ? (2 * r) / z : 0, ra = r + m, rf = z ? r - 1.25 * m : r;
  erase(d, disc(x, y, ra + 0.8 * k));
  pen(d, S, "heavy");
  d.beginPath();
  if (z) {
    const p = TAU / z, at = (a, rr) => [x + rr * Math.cos(a), y + rr * Math.sin(a)];
    for (let i = 0; i < z; i++) {
      const a = phase + i * p;
      d.arc(x, y, rf, a - 0.5 * p, a - 0.26 * p);
      d.lineTo(...at(a - 0.14 * p, ra));
      d.arc(x, y, ra, a - 0.14 * p, a + 0.14 * p);
      d.lineTo(...at(a + 0.26 * p, rf));
      d.arc(x, y, rf, a + 0.26 * p, a + 0.5 * p);
    }
    d.closePath(); d.stroke();
    pen(d, S, "centre"); ring(d, x, y, r);
  } else {
    d.arc(x, y, r, 0, TAU); d.stroke();
    pen(d, S, "medium"); ring(d, x, y, r - Math.max(1.3 * k, 0.04 * r));
  }
  const rim = rf - Math.max(1.6 * k, 0.09 * r), rh = Math.max(2.6 * k, 0.24 * r), rb = Math.max(1.2 * k, 0.1 * r);
  if (rim - rh > 3 * k) { pen(d, S, "medium"); ring(d, x, y, rim); }
  pen(d, S, "heavy"); ring(d, x, y, rh); ring(d, x, y, rb);
  if (rb > 2 * k) { pen(d, S, "medium"); box(d, x - rb * 0.25, y - rb - rb * 0.3, rb * 0.5, rb * 0.42); }
  if (arms && rim - rh > 5 * k) {
    const wh = 0.42 * rh, wr = 0.27 * rh, b0 = phase * 0.37;
    pen(d, S, "medium");
    for (let i = 0; i < arms; i++) {
      const b = b0 + (i * TAU) / arms, ux = Math.cos(b), uy = Math.sin(b), nx = -uy, ny = ux;
      const a0 = Math.sqrt(rh * rh - wh * wh), a1 = Math.sqrt(rim * rim - wr * wr);
      for (const s of [-1, 1]) seg(d, x + ux * a0 + nx * s * wh, y + uy * a0 + ny * s * wh, x + ux * a1 + nx * s * wr, y + uy * a1 + ny * s * wr);
      if (i === 0 && rim - rh > 16 * k) {
        const rm = (rh + rim) / 2, p = new Path2D();
        p.ellipse(x + ux * rm, y + uy * rm, (wh + wr) * 0.28, (wh + wr) * 0.5, b, 0, TAU);
        erase(d, p); section(d, S, p, [x + ux * rm - rh, y + uy * rm - rh, x + ux * rm + rh, y + uy * rm + rh], 1, 0.7);
        pen(d, S, "medium");
      }
    }
  } else if (rim - rh > 8 * k) {
    const n = rim - rh > 20 * k ? 6 : 4, rm = (rh + rim) / 2;
    pen(d, S, "medium");
    for (let i = 0; i < n; i++) ring(d, x + rm * Math.cos(phase + (i * TAU) / n), y + rm * Math.sin(phase + (i * TAU) / n), (rim - rh) * 0.27);
  }
  centreMark(d, S, x, y, ra);
}

// ---- The views. Each is made for a radius budget S.R (most of it within ±R of the axis) and returns
// { len, caption, draw(d) }, drawing from x = 0 to len.

// Spur gearing, face on: a large wheel driving a pinion, which carries a wheel on its shaft (behind it,
// in the plane of the last), driving a third pinion; the teeth truly mesh.
function gearTrain(S, rng, want = 0) {
  const R = S.R, o = S.o, k = S.k, m = R / 10, lim = 1.22 * R;
  const fit = (y, ra) => { const l = Math.max(0, lim - ra); return Math.max(-l, Math.min(l, y)); };
  const make = (z, x, y, phase, arms) => ({ z, r: (m * z) / 2, ra: (m * z) / 2 + m, x, y, phase, arms });
  const mesh = (a, z, yWish, arms) => {
    const r = (m * z) / 2, D = a.r + r;
    let dy = fit(yWish, r + m) - a.y;
    dy = Math.max(-0.8 * D, Math.min(0.8 * D, dy));
    const x = a.x + Math.sqrt(D * D - dy * dy), th = Math.atan2(dy, x - a.x), p1 = TAU / a.z, p2 = TAU / z;
    const off = ((((th - a.phase) / p1) % 1) + 1) % 1;
    return make(z, x, a.y + dy, th + Math.PI + (off + 0.5) * p2, arms);
  };
  const z0 = rng.int(18, 22), g0 = make(z0, 0, 0, rng() * TAU, rng.pick([5, 6]));
  g0.y = fit(o * rng.range(0, 0.25) * R, g0.ra); g0.x = g0.ra + 2 * k;
  // Stage by stage, each a pinion driven by the last wheel, carrying a wheel of its own on its shaft
  // (behind the front plane) or driving the next large wheel, until the train is `want` long.
  const front = [g0], back = [], centres = [g0.x];
  let drive = g0;
  for (let stage = 0; ; stage++) {
    const pin = mesh(drive, rng.int(9, 12), -drive.y * 0.6 + o * rng.range(-0.35, 0.35) * R, 0);
    front.push(pin); centres.push(pin.x);
    if (rng.chance(0.6)) { const w = make(rng.int(16, 20), pin.x, pin.y, rng() * TAU, rng.pick([4, 5])); back.push(w); drive = w; }
    else drive = pin;
    const end = Math.max(...[...front, ...back].map((g) => g.x + g.ra));
    if (stage >= 1 && end >= want) break;
    if (drive === pin) { const big = mesh(pin, rng.int(16, 21), -pin.y * 0.6 + o * rng.range(-0.3, 0.3) * R, rng.pick([4, 5, 6])); front.push(big); centres.push(big.x); drive = big; }
  }
  const all = [...back, ...front], len = Math.max(...all.map((g) => g.x + g.ra)) + 3 * k;
  const inch = (v) => inches((v / R) * S.perR);
  return {
    len, caption: "ELEVATION OF GEARING",
    draw(d) {
      for (const g of all) wheel(d, S, g.x, g.y, g.r, g.z, g.phase, g.arms);
      const yd = -o * (lim + 5 * k);
      for (let i = 1; i < centres.length; i++) {
        const a = all.find((g) => g.x === centres[i - 1]), b = all.find((g) => g.x === centres[i]);
        dimX(d, S, a.x, a.y, b.x, b.y, yd, inch(b.x - a.x));
      }
      [...front].sort((a, b) => a.x - b.x).concat(back).forEach((g, i) => {
        const behind = back.includes(g), a = Math.atan2(o, behind ? 0.5 : -0.3), bx = g.x + (behind ? 0.45 * R : 0);
        balloon(d, S, i + 1, g.x + g.r * 0.92 * Math.cos(a), g.y + g.r * 0.92 * Math.sin(a), bx, o * (lim + 3 * k));
      });
      if (R > 40) write(d, S, `${z0} T.  ${inch(Math.PI * m)} C.P.`, g0.x, -o * (lim + 14 * k), 0.9);
    },
  };
}

// A horizontal steam engine in elevation: the cylinder, its covers, valve chest, piston and gland in
// section, the rod, the crosshead between its guides (its dead centres in phantom), the connecting
// rod, and the crank disc on the flywheel.
function engine(S, rng) {
  const R = S.R, o = S.o, k = S.k;
  const Lc = 2 * R, rb = 0.46 * R, t = 0.09 * R, cv = 0.1 * R, rf = 0.64 * R, gl = 0.3 * R, rr = 0.06 * R, fl = 0.1 * R;
  const c = 0.42 * R, l = 2.1 * R, th = rng.range(0, TAU), fr = 1.2 * R;
  const X0 = Lc + gl + 0.3 * R + c + l + 0.3 * R;
  const cross = (a) => X0 + c * Math.cos(a) - Math.sqrt(l * l - (c * Math.sin(a)) ** 2);
  const xc = cross(th), xMin = cross(Math.PI), xMax = cross(0);
  const pw = 0.32 * R, px = xc - (xMax - (Lc - cv - 0.05 * R - pw / 2));
  const pin = [X0 + c * Math.cos(th), c * Math.sin(th)];
  const inch = (v) => inches((v / R) * S.perR), arms = rng.pick([5, 6, 8]), spin = rng() * TAU;
  return {
    len: X0 + fr + 3 * k, caption: "SIDE ELEVATION",
    draw(d) {
      wheel(d, S, X0, 0, fr, 0, spin, arms);
      // The crank disc, its counterweight opposite the pin.
      const cd = 0.56 * R;
      erase(d, disc(X0, 0, cd));
      const cw = new Path2D(), opp = th + Math.PI;
      cw.arc(X0, 0, cd - 1.5 * k, opp - 1.1, opp + 1.1); cw.arc(X0, 0, 0.3 * R, opp + 1.1, opp - 1.1, true); cw.closePath();
      hatch(d, S, cw, [X0 - cd, -cd, X0 + cd, cd], -1, 0.8);
      pen(d, S, "heavy"); ring(d, X0, 0, cd); ring(d, X0, 0, 0.15 * R);
      pen(d, S, "medium"); d.stroke(cw);
      // The guides, the crosshead's dead centres, the crosshead.
      const g0 = xMin - 0.3 * R, g1 = xMax + 0.3 * R;
      pen(d, S, "medium"); box(d, g0, 0.27 * R, g1 - g0, 0.06 * R); box(d, g0, -0.33 * R, g1 - g0, 0.06 * R);
      pen(d, S, "phantom"); box(d, xMin - 0.22 * R, -0.25 * R, 0.44 * R, 0.5 * R); box(d, xMax - 0.22 * R, -0.25 * R, 0.44 * R, 0.5 * R);
      erase(d, rectPath([xc - 0.22 * R, -0.25 * R, 0.44 * R, 0.5 * R]));
      pen(d, S, "heavy"); box(d, xc - 0.22 * R, -0.25 * R, 0.44 * R, 0.5 * R);
      // The connecting rod, tapering from its big end to its small end, in front of all.
      const ux = (pin[0] - xc) / l, uy = pin[1] / l, nx = -uy, ny = ux, rod = new Path2D();
      rod.moveTo(xc + nx * 0.06 * R, ny * 0.06 * R); rod.lineTo(pin[0] + nx * 0.09 * R, pin[1] + ny * 0.09 * R);
      rod.lineTo(pin[0] - nx * 0.09 * R, pin[1] - ny * 0.09 * R); rod.lineTo(xc - nx * 0.06 * R, -ny * 0.06 * R); rod.closePath();
      erase(d, rod); erase(d, disc(pin[0], pin[1], 0.15 * R)); erase(d, disc(xc, 0, 0.11 * R));
      pen(d, S, "heavy"); d.stroke(rod); ring(d, pin[0], pin[1], 0.15 * R); ring(d, xc, 0, 0.11 * R);
      pen(d, S, "medium"); ring(d, pin[0], pin[1], 0.07 * R); ring(d, xc, 0, 0.05 * R);
      // The cylinder: its barrel and flanges one casting, its covers and the gland other parts.
      const barrel = new Path2D();
      for (const s of [1, -1]) {
        const v = (q) => s * q;
        barrel.moveTo(cv, v(rb)); barrel.lineTo(Lc - cv, v(rb)); barrel.lineTo(Lc - cv, v(rf)); barrel.lineTo(Lc - cv - fl, v(rf));
        barrel.lineTo(Lc - cv - fl, v(rb + t)); barrel.lineTo(cv + fl, v(rb + t)); barrel.lineTo(cv + fl, v(rf)); barrel.lineTo(cv, v(rf)); barrel.closePath();
      }
      const bb = [-R, -R, Lc + gl + R, R];
      section(d, S, barrel, bb, 1);
      section(d, S, rectPath([0, -rf, cv, 2 * rf], [Lc - cv, -rf, cv, rf - rr * 1.5], [Lc - cv, rr * 1.5, cv, rf - rr * 1.5]), bb, -1);
      section(d, S, rectPath([Lc, rr * 1.2, gl, 0.2 * R - rr * 1.2], [Lc, -0.2 * R, gl, 0.2 * R - rr * 1.2]), bb, 1, 0.7);
      // The valve chest on the far side, and the slide valve in it.
      const c0 = 0.6 * R, c1 = 1.4 * R, v0 = rb + t, v1 = rb + t + 0.32 * R;
      const chest = new Path2D();
      chest.rect(c0, Math.min(o * v0, o * v1), c1 - c0, v1 - v0);
      chest.rect(c0 + t, Math.min(o * v0, o * (v1 - t)), c1 - c0 - 2 * t, v1 - t - v0);
      section(d, S, chest, bb, -1, 1, "evenodd");
      pen(d, S, "medium"); box(d, (c0 + c1) / 2 - 0.2 * R, Math.min(o * v0, o * (v0 + 0.13 * R)), 0.4 * R, 0.13 * R);
      pen(d, S, "hidden"); seg(d, c0 + t, o * (v0 - t), cv + 0.05 * R, o * (rb - 0.02 * R)); seg(d, c1 - t, o * (v0 - t), Lc - cv - 0.05 * R, o * (rb - 0.02 * R));
      // The piston and its rod.
      const piston = rectPath([px - pw / 2, -rb + 0.015 * R, pw, 2 * rb - 0.03 * R]);
      section(d, S, piston, bb, -1, 0.8);
      pen(d, S, "thin"); for (const s of [-0.25, 0.25]) { seg(d, px + s * pw, -rb, px + s * pw, -rb + 0.06 * R); seg(d, px + s * pw, rb, px + s * pw, rb - 0.06 * R); }
      pen(d, S, "heavy"); seg(d, px + pw / 2, rr, xc - 0.22 * R, rr); seg(d, px + pw / 2, -rr, xc - 0.22 * R, -rr);
      pen(d, S, "centre"); seg(d, -0.3 * R, 0, X0 + fr + 2 * k, 0);
      // The stroke, the cylinder's note, the parts' numbers.
      dimX(d, S, xMin, 0.25 * R * -o, xMax, 0.25 * R * -o, -o * 0.62 * R, inch(2 * c));
      write(d, S, `CYL. ${inch(2 * rb)} × ${inch(2 * c)} STROKE`, Lc / 2, -o * (rf + 6 * k), 0.9);
      balloon(d, S, 1, Lc * 0.75, o * (rb + t * 0.5), Lc * 0.75 + 0.5 * R, o * (rf + 6 * k));
      balloon(d, S, 2, xc, o * 0.2 * R, xc, o * (rf + 6 * k));
      balloon(d, S, 3, X0 - fr * 0.5, o * fr * 0.86, X0 - fr * 0.62, o * (fr * 0.86 + 7 * k));
    },
  };
}

// Line shafting in half section: plain bearings with their brasses, spur wheels, a pulley with its
// crowned rim, a flange coupling and a collar on a turned shaft; the section on the far side, the
// outside view on the near one, the shaft and the arms never lined, as the convention has it.
function shaft(S, rng, want = 0) {
  const R = S.R, o = S.o, k = S.k, rs = 0.16 * R;
  const plan = rng.pick([["bearing", "gear", "pulley", "bearing"], ["coupling", "bearing", "pulley", "bearing"], ["bearing", "gear", "gear", "bearing", "collar"], ["collar", "bearing", "pulley", "gear", "bearing"]]);
  const W = { bearing: 0.62, gear: 0.5, pulley: 0.9, coupling: 0.55, collar: 0.2 };
  const top = { bearing: 0.6, gear: 1, pulley: 0.86, coupling: 0.58, collar: 0.3 };
  let x = 0.35 * R;
  const parts = [], add = (kind) => { parts.push({ kind, a: x, b: x + W[kind] * R }); x = parts.at(-1).b + rng.range(0.3, 0.65) * R; };
  plan.forEach(add);
  // A longer shaft carries more: another wheel, pulley or coupling, and the bearing after it.
  while (x + 1.6 * R < want) { add(rng.pick(["gear", "pulley", "coupling", "gear", "pulley", "collar"])); add("bearing"); }
  const end = parts.at(-1).b + 0.35 * R, inch = (v) => inches((v / R) * S.perR);
  const Y = (v) => o * v, N = (v) => -o * v;
  return {
    len: end, caption: "SECTION THRO' SHAFT",
    draw(d) {
      const bb = [0, -1.2 * R, end, 1.2 * R], ch = 0.04 * R;
      pen(d, S, "centre"); seg(d, -0.25 * R, 0, end + 0.25 * R, 0);
      const sh = new Path2D();
      sh.moveTo(0, -rs + ch); sh.lineTo(ch, -rs); sh.lineTo(end - ch, -rs); sh.lineTo(end, -rs + ch);
      sh.lineTo(end, rs - ch); sh.lineTo(end - ch, rs); sh.lineTo(ch, rs); sh.lineTo(0, rs - ch); sh.closePath();
      pen(d, S, "heavy"); d.stroke(sh);
      parts.forEach((p, i) => {
        const { a, b } = p, mid = (a + b) / 2, f = i % 2 ? 1 : -1, v1 = top[p.kind] * R;
        erase(d, rectPath([a, Y(rs + 0.6 * k), b - a, Y(v1 - rs)], [a, N(0.7 * k), b - a, N(v1)]));
        const out = (...rects) => { pen(d, S, "heavy"); for (const [x0, x1, w0, w1] of rects) box(d, x0, Math.min(N(w0), N(w1)), x1 - x0, Math.abs(w1 - w0)); };
        if (p.kind === "bearing") {
          section(d, S, rectPath([a, Y(rs), b - a, Y(0.06 * R)]), bb, -f, 0.6);
          section(d, S, rectPath([a + 0.04 * R, Y(rs + 0.06 * R), b - a - 0.08 * R, Y(v1 - rs - 0.06 * R)]), bb, f);
          out([a + 0.04 * R, b - 0.04 * R, rs, v1]);
          pen(d, S, "hidden"); seg(d, a, N(rs + 0.06 * R), b, N(rs + 0.06 * R));
        } else if (p.kind === "gear") {
          const w = 0.08 * R, g = new Path2D(), pts = [[a, 0.16], [b, 0.16], [b, 0.34], [mid + w, 0.34], [mid + w, 0.72], [b, 0.72], [b, 0.84], [a, 0.84], [a, 0.72], [mid - w, 0.72], [mid - w, 0.34], [a, 0.34]];
          pts.forEach(([px, v], j) => (j ? g.lineTo(px, Y(v * R)) : g.moveTo(px, Y(v * R))));
          g.closePath();
          section(d, S, g, bb, f);
          pen(d, S, "heavy"); box(d, a, Math.min(Y(0.84 * R), Y(R)), b - a, 0.16 * R);
          pen(d, S, "centre"); seg(d, a - 2 * k, Y(0.92 * R), b + 2 * k, Y(0.92 * R)); seg(d, a - 2 * k, N(0.92 * R), b + 2 * k, N(0.92 * R));
          out([a, b, 0, R]);
          pen(d, S, "hidden"); seg(d, a, N(0.84 * R), b, N(0.84 * R)); seg(d, a, N(0.34 * R), b, N(0.34 * R));
        } else if (p.kind === "pulley") {
          const crown = 0.03 * R, rim = new Path2D(), hw = 0.22 * (b - a);
          rim.moveTo(a, Y(0.8 * R)); rim.lineTo(b, Y(0.8 * R)); rim.lineTo(b, Y(0.86 * R)); rim.quadraticCurveTo(mid, Y(0.86 * R + 2 * crown), a, Y(0.86 * R)); rim.closePath();
          section(d, S, rim, bb, f, 0.7);
          section(d, S, rectPath([mid - hw, Y(rs), 2 * hw, Y(0.3 * R - rs)]), bb, f);
          pen(d, S, "medium"); for (const s of [-1, 1]) seg(d, mid + s * 0.07 * R, Y(0.3 * R), mid + s * 0.05 * R, Y(0.8 * R));
          pen(d, S, "heavy"); d.beginPath(); d.moveTo(a, 0); d.lineTo(a, N(0.86 * R)); d.quadraticCurveTo(mid, N(0.86 * R + 2 * crown), b, N(0.86 * R)); d.lineTo(b, 0); d.stroke();
          pen(d, S, "hidden"); box(d, mid - hw, Math.min(N(0.3 * R), 0), 2 * hw, 0.3 * R);
        } else if (p.kind === "coupling") {
          const fw = 0.2 * R;
          section(d, S, rectPath([a, Y(rs), fw, Y(v1 - rs)]), bb, f);
          section(d, S, rectPath([b - fw, Y(rs), fw, Y(v1 - rs)]), bb, -f);
          erase(d, rectPath([a - 0.05 * R, Y(0.41 * R), b - a + 0.1 * R, Y(0.09 * R)]));
          pen(d, S, "heavy"); box(d, a - 0.05 * R, Math.min(Y(0.41 * R), Y(0.5 * R)), b - a + 0.1 * R, 0.09 * R);
          box(d, a - 0.1 * R, Math.min(Y(0.38 * R), Y(0.53 * R)), 0.05 * R, 0.15 * R); box(d, b + 0.05 * R, Math.min(Y(0.38 * R), Y(0.53 * R)), 0.05 * R, 0.15 * R);
          out([a, a + fw, 0, v1], [b - fw, b, 0, v1]);
          pen(d, S, "hidden"); seg(d, a - 0.05 * R, N(0.455 * R), b + 0.05 * R, N(0.455 * R));
        } else {
          section(d, S, rectPath([a, Y(rs), b - a, Y(v1 - rs)]), bb, f);
          erase(d, rectPath([mid - 0.035 * R, Y(0.2 * R), 0.07 * R, Y(0.16 * R)]));
          pen(d, S, "heavy"); box(d, mid - 0.035 * R, Math.min(Y(0.2 * R), Y(0.36 * R)), 0.07 * R, 0.16 * R);
          out([a, b, 0, v1]);
        }
      });
      // Centres along the near side, the parts' numbers along the far.
      const centres = parts.filter((p) => p.kind !== "collar").map((p) => (p.a + p.b) / 2);
      for (let i = 1; i < centres.length; i++) dimX(d, S, centres[i - 1], N(0.3 * R), centres[i], N(0.3 * R), N(1.1 * R), inch(centres[i] - centres[i - 1]));
      parts.forEach((p, i) => balloon(d, S, i + 1, (p.a + p.b) / 2, Y(top[p.kind] * R * 0.75), (p.a + p.b) / 2 + 0.25 * R, Y(1.14 * R)));
      if (R > 40) write(d, S, `M.S. SHAFT ${inch(2 * rs)} DIA.`, end * 0.5, N(1.1 * R + 10 * k), 0.9);
    },
  };
}

// Cross sections of the shaft at its keyways, lettered.
function sections(S, rng) {
  const R = S.R, o = S.o, k = S.k, n = rng.int(2, 3), rs = Array.from({ length: n }, () => rng.range(0.2, 0.32) * R);
  return {
    len: 0.9 * R + 0.95 * R * (n - 1), caption: "SECTIONS",
    draw(d) {
      rs.forEach((r, i) => {
        const x = 0.45 * R + 0.95 * R * i, kd = 0.32 * r, kw = 0.55 * r, p = disc(x, 0, r);
        p.rect(x - kw / 2, o > 0 ? r * 0.95 - kd : -r * 0.95, kw, kd);
        hatch(d, S, p, [x - r, -r, x + r, r], i % 2 ? 1 : -1, 0.8, "evenodd");
        pen(d, S, "heavy"); ring(d, x, 0, r); box(d, x - kw / 2, o > 0 ? r * 0.95 - kd : -r * 0.95, kw, kd);
        centreMark(d, S, x, 0, r);
        const L = "ABC"[i];
        write(d, S, `${L}–${L}`, x, -o * (r + 7.5 * k), 0.95, { weight: 600 });
      });
    },
  };
}

// Wheel teeth drawn full size: three teeth of the rim in section, their pitch line, the pitch.
function teeth(S, rng) {
  const R = S.R, o = S.o, k = S.k, p = rng.range(0.85, 1) * R, n = 3, len = n * p + 0.4 * R;
  const Y = (v) => o * v, root = -0.18 * R, tip = 0.36 * R, pitch = 0.08 * R, base = -0.5 * R;
  return {
    len, caption: "TEETH, FULL SIZE",
    draw(d) {
      const g = new Path2D();
      g.moveTo(0, Y(base)); g.lineTo(0, Y(root));
      for (let i = 0; i < n; i++) {
        const x = 0.2 * R + i * p;
        g.lineTo(x + 0.1 * p, Y(root));
        g.quadraticCurveTo(x + 0.15 * p, Y(pitch + 0.1 * R), x + 0.3 * p, Y(tip));
        g.lineTo(x + 0.5 * p, Y(tip));
        g.quadraticCurveTo(x + 0.65 * p, Y(pitch + 0.1 * R), x + 0.7 * p, Y(root));
      }
      g.lineTo(len, Y(root)); g.lineTo(len, Y(base));
      // The rim broken off below: a freehand line.
      for (let x = len; x > 0; ) { const nx = Math.max(0, x - 0.3 * R); g.quadraticCurveTo((x + nx) / 2, Y(base + rng.range(-0.06, 0.06) * R), nx, Y(base)); x = nx; }
      g.closePath();
      hatch(d, S, g, [0, -R, len, R], 1);
      pen(d, S, "heavy"); d.stroke(g);
      pen(d, S, "centre"); seg(d, -2 * k, Y(pitch), len + 2 * k, Y(pitch));
      const c0 = 0.2 * R + 0.4 * p;
      dimX(d, S, c0, Y(tip), c0 + p, Y(tip), Y(tip + 0.22 * R), `${inches((p / R) * S.perR * 0.35)} C.P.`);
    },
  };
}

// A bolt and nut with its washer, the thread drawn as the convention draws it.
function bolt(S, rng) {
  const R = S.R, k = S.k, d0 = 0.16 * R, hh = 0.3 * R, hw = 0.4 * R, end = 2.2 * R, nut = rng.range(1.45, 1.6) * R;
  const hex = (d, x0) => {
    erase(d, rectPath([x0, -hw, hh, 2 * hw]));
    pen(d, S, "heavy"); box(d, x0, -hw, hh, 2 * hw);
    pen(d, S, "medium"); seg(d, x0, -hw / 2, x0 + hh, -hw / 2); seg(d, x0, hw / 2, x0 + hh, hw / 2);
    pen(d, S, "thin"); for (const [y0, y1] of [[-hw, -hw / 2], [-hw / 2, hw / 2], [hw / 2, hw]]) { d.beginPath(); d.moveTo(x0, y0); d.quadraticCurveTo(x0 + 0.08 * R, (y0 + y1) / 2, x0, y1); d.stroke(); }
  };
  return {
    len: end + 0.2 * R, caption: `BOLT, ${inches((2 * d0 / R) * S.perR * 0.3)} DIA.`,
    draw(d) {
      pen(d, S, "centre"); seg(d, -0.2 * R, 0, end + 0.25 * R, 0);
      pen(d, S, "heavy"); seg(d, hh, -d0, end - 0.03 * R, -d0); seg(d, hh, d0, end - 0.03 * R, d0);
      seg(d, end, -d0 + 0.03 * R, end, d0 - 0.03 * R); seg(d, end - 0.03 * R, -d0, end, -d0 + 0.03 * R); seg(d, end - 0.03 * R, d0, end, d0 - 0.03 * R);
      pen(d, S, "thin"); seg(d, 1.25 * R, -0.8 * d0, end, -0.8 * d0); seg(d, 1.25 * R, 0.8 * d0, end, 0.8 * d0);
      for (let x = 1.25 * R; x < end - 0.04 * R; x += 0.075 * R) seg(d, x, -d0, x + 0.035 * R, d0);
      hex(d, 0);
      erase(d, rectPath([nut - 0.05 * R, -0.46 * R, 0.05 * R, 0.92 * R]));
      pen(d, S, "heavy"); box(d, nut - 0.05 * R, -0.46 * R, 0.05 * R, 0.92 * R);
      hex(d, nut);
    },
  };
}

// A wheel's own view: the flywheel, or a spur wheel, with its diameter.
function face(S, rng, z) {
  const R = S.R, o = S.o, k = S.k, r = 0.98 * R, len = 2 * r + 0.3 * R, arms = rng.pick([5, 6]), spin = rng() * TAU;
  return {
    len, caption: z ? "WHEEL, FRONT VIEW" : "FLYWHEEL",
    draw(d) {
      wheel(d, S, len / 2, 0, r, z, spin, arms);
      write(d, S, `${inches(((2 * r) / R) * S.perR)} ${z ? "P.C.D." : "DIA."}${z ? `  ${z} T.` : ""}`, len / 2, o * (r + (z ? 0.2 * r : 0) + 7 * k), 0.9);
    },
  };
}

const VIEWS = {
  train: [5.3, gearTrain, true], engine: [7, engine], shaft: [6, shaft, true], sections: [2.4, sections], teeth: [3.3, teeth], bolt: [2.4, bolt],
  flywheel: [2.3, (S, r) => face(S, r, 0)], wheel: [2.3, (S, r) => face(S, r, r.int(22, 28))],
};
// The machines, by slot: their title, the views of the main strip, and those beside the title block.
const MACHINES = [
  { title: "SPUR GEARING", main: ["train", "teeth", "sections"], side: ["shaft", "bolt"] },
  { title: "HORIZONTAL ENGINE", main: ["engine", "shaft", "sections"], side: ["flywheel", "train"] },
  { title: "LINE SHAFTING", main: ["shaft", "sections", "bolt"], side: ["wheel", "train", "teeth"] },
];

// The views of one strip, from `from` to `to` along it: the first always, each next while it fits with
// room between; the first that can grow (a train, a shaft) takes most of what is left, up to most of
// the strip, and the rest is spread evenly between them, each with its caption before it where the gap
// takes it.
function strip(d, S, names, from, to, stream, tag) {
  const R = S.R, avail = to - from, gapMin = 1.6 * R, built = [];
  const make = (name, want) => VIEWS[name][1](S, stream(`${tag}:${name}`), want);
  let used = 0;
  for (const name of names) {
    const v = make(name, 0);
    if (built.length && used + v.len + 1.1 * R * (built.length + 1) > avail) break;
    built.push({ name, v }); used += v.len;
  }
  const grow = built.find((b) => VIEWS[b.name][2]);
  if (grow) {
    const want = Math.min(grow.v.len + avail - used - gapMin * (built.length + 1), 0.72 * avail);
    if (want > grow.v.len + R) { used -= grow.v.len; grow.v = make(grow.name, want); used += grow.v.len; }
  }
  const gap = (avail - used) / (built.length + 1);
  let x = from + gap;
  for (const { v } of built) {
    const tw = widthOf(d, S, v.caption, 0.95, 600);
    if (gap > tw + 1.3 * R) {
      write(d, S, v.caption, x - 0.5 * R, 0, 0.95, { weight: 600, align: "right" });
      pen(d, S, "thin"); seg(d, x - 0.5 * R - tw, S.text * 0.62, x - 0.5 * R, S.text * 0.62);
    }
    d.save(); d.translate(x, 0); v.draw(d); d.restore();
    x += v.len + gap;
  }
}

// The title block, L along and B across, centred on its axis.
function titleBlock(d, S, L, B, t) {
  const y0 = -B / 2, xn = L * 0.7, two = B >= 30, k = S.k;
  pen(d, S, "heavy"); box(d, 0, y0, L, B);
  pen(d, S, "medium"); seg(d, xn, y0, xn, y0 + B);
  if (two) { pen(d, S, "thin"); seg(d, 0, y0 + B * 0.6, xn, y0 + B * 0.6); }
  letter(d, S, t.title, xn / 2, y0 + (two ? B * 0.31 : B / 2), Math.min(B * (two ? 0.3 : 0.46), 13), { weight: 650, fit: xn - 7 * k });
  if (two) letter(d, S, t.line, xn / 2, y0 + B * 0.8, Math.min(B * 0.17, 7.5), { fit: xn - 7 * k });
  letter(d, S, "DRG. No.", (xn + L) / 2, y0 + B * 0.26, Math.min(B * 0.17, 7.5), { fit: L - xn - 5 * k });
  letter(d, S, t.no, (xn + L) / 2, y0 + B * 0.64, Math.min(B * 0.36, 14), { weight: 650, fit: L - xn - 6 * k });
}

// The sheet's border: a trim line, the border, zone marks between them (numbers across, letters down)
// and the centring arrows.
function border(d, S, w, h, m) {
  const t = m * 0.36, k = S.k;
  pen(d, S, "thin"); box(d, t, t, w - 2 * t, h - 2 * t);
  pen(d, S, "heavy"); box(d, m, m, w - 2 * m, h - 2 * m);
  const nx = Math.max(2, Math.round((w - 2 * m) / 125)), ny = Math.max(2, Math.round((h - 2 * m) / 125)), px = Math.min(7, (m - t) * 0.72);
  pen(d, S, "thin");
  for (let i = 0; i <= nx; i++) {
    const x = m + (i * (w - 2 * m)) / nx;
    if (i > 0 && i < nx) { seg(d, x, t, x, m); seg(d, x, h - m, x, h - t); }
    if (i < nx) { const c = x + (w - 2 * m) / nx / 2; letter(d, S, String(i + 1), c, (t + m) / 2, px); letter(d, S, String(i + 1), c, h - (t + m) / 2, px); }
  }
  for (let j = 0; j <= ny; j++) {
    const y = m + (j * (h - 2 * m)) / ny;
    if (j > 0 && j < ny) { pen(d, S, "thin"); seg(d, t, y, m, y); seg(d, w - m, y, w - t, y); }
    if (j < ny) { const c = y + (h - 2 * m) / ny / 2, L = String.fromCharCode(65 + j); letter(d, S, L, (t + m) / 2, c, px); letter(d, S, L, w - (t + m) / 2, c, px); }
  }
  d.setLineDash([]); d.fillStyle = S.white; d.globalAlpha = 0.9;
  for (const [x, y, a] of [[w / 2, m, Math.PI / 2], [w / 2, h - m, -Math.PI / 2], [m, h / 2, 0], [w - m, h / 2, Math.PI]]) {
    d.save(); d.translate(x, y); d.rotate(a); d.beginPath(); d.moveTo(0, 0); d.lineTo(-(m - t) * 0.9, -2.2 * k); d.lineTo(-(m - t) * 0.9, 2.2 * k); d.closePath(); d.fill(); d.restore();
  }
}

// What the text's box shows of the drawing: 1 over the box, easing to 0 across `F` around it.
function boxMask(m, tb, F) {
  const solid = "rgba(255,255,255,1)", none = "rgba(255,255,255,0)";
  m.fillStyle = solid; m.fillRect(tb.x, tb.y, tb.w, tb.h);
  const side = (x0, y0, x1, y1, r) => { const g = m.createLinearGradient(x0, y0, x1, y1); g.addColorStop(0, solid); g.addColorStop(1, none); m.fillStyle = g; m.fillRect(...r); };
  side(tb.x, 0, tb.x - F, 0, [tb.x - F, tb.y, F, tb.h]);
  side(tb.x + tb.w, 0, tb.x + tb.w + F, 0, [tb.x + tb.w, tb.y, F, tb.h]);
  side(0, tb.y, 0, tb.y - F, [tb.x, tb.y - F, tb.w, F]);
  side(0, tb.y + tb.h, 0, tb.y + tb.h + F, [tb.x, tb.y + tb.h, tb.w, F]);
  for (const [cx, cy, sx, sy] of [[tb.x, tb.y, -1, -1], [tb.x + tb.w, tb.y, 0, -1], [tb.x, tb.y + tb.h, -1, 0], [tb.x + tb.w, tb.y + tb.h, 0, 0]]) {
    const g = m.createRadialGradient(cx, cy, 0, cx, cy, F); g.addColorStop(0, solid); g.addColorStop(1, none);
    m.fillStyle = g; m.fillRect(cx + sx * F, cy + sy * F, F, F);
  }
}

// One construction mark of the tile, at (x, y), as fn(ctx, x, y), with how far it reaches.
function marks(r, ink, faint) {
  const line = (c, x1, y1, x2, y2, col = ink) => { c.strokeStyle = col; c.beginPath(); c.moveTo(x1, y1); c.lineTo(x2, y2); c.stroke(); };
  const prick = (c, x, y) => { c.fillStyle = ink; c.beginPath(); c.arc(x, y, 0.75, 0, TAU); c.fill(); };
  const kind = r();
  if (kind < 0.34) {
    // A centre mark: a broken cross, sometimes a small circle round it.
    const a = r.range(6, 12), ci = r.chance(0.55) ? r.range(3, 7) : 0;
    return { ext: a + 2, draw(c, x, y) {
      for (const [ux, uy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) line(c, x + ux * 2, y + uy * 2, x + ux * a, y + uy * a);
      if (ci) { c.strokeStyle = faint; c.beginPath(); c.arc(x, y, ci, 0, TAU); c.stroke(); }
      prick(c, x, y);
    } };
  }
  if (kind < 0.64) {
    // A compass arc, with the prick and a small cross where the compass stood.
    const rad = r.range(45, 150), a0 = r.range(0, TAU), sw = r.range(0.35, 1.1);
    return { ext: rad + 3, draw(c, x, y) {
      c.strokeStyle = faint; c.beginPath(); c.arc(x, y, rad, a0, a0 + sw); c.stroke();
      line(c, x - 3, y, x + 3, y, faint); line(c, x, y - 3, x, y + 3, faint); prick(c, x, y);
    } };
  }
  if (kind < 0.8) {
    // Bisecting a line: arcs from each end crossing above and below it, and the bisector through them.
    const L = r.range(26, 44), ang = r.range(0, Math.PI), rad = L * r.range(1.25, 1.45), hgt = Math.sqrt(rad * rad - L * L);
    return { ext: rad + L, draw(c, x, y) {
      const ux = Math.cos(ang), uy = Math.sin(ang), A = [x - ux * L, y - uy * L], B = [x + ux * L, y + uy * L];
      const P = [[x - uy * hgt, y + ux * hgt], [x + uy * hgt, y - ux * hgt]];
      line(c, A[0], A[1], B[0], B[1], faint);
      c.strokeStyle = ink;
      for (const C of [A, B]) for (const Q of P) { const f = Math.atan2(Q[1] - C[1], Q[0] - C[0]); c.beginPath(); c.arc(C[0], C[1], rad, f - 0.16, f + 0.16); c.stroke(); }
      line(c, P[0][0] + uy * 8, P[0][1] - ux * 8, P[1][0] - uy * 8, P[1][1] + ux * 8, faint);
      prick(c, ...A); prick(c, ...B);
    } };
  }
  // A short dimension: its line, oblique ticks at its ends, and the extension lines.
  const L = r.range(26, 60) / 2, ang = r.pick([0, Math.PI / 2, Math.PI / 4, -Math.PI / 4]);
  return { ext: L + 12, draw(c, x, y) {
    const ux = Math.cos(ang), uy = Math.sin(ang), A = [x - ux * L, y - uy * L], B = [x + ux * L, y + uy * L];
    line(c, A[0], A[1], B[0], B[1]);
    for (const [px, py] of [A, B]) {
      line(c, px - uy * 10, py + ux * 10, px + uy * 3, py - ux * 3, faint);
      line(c, px - (ux - uy) * 2.6, py - (uy + ux) * 2.6, px + (ux - uy) * 2.6, py + (uy + ux) * 2.6);
    }
  } };
}

export default {
  name: "blueprint",
  about: "An engineering drawing of c.1900 as a blueprint: a machine's views in white line on Prussian blue.",
  display: { family: "Archivo", files: ["font-archivo.woff2"], weights: "100 900", bold: 640, axes: '"wdth" 88' },
  palette: PALETTE,
  // The prints, in PRINTS's order: Prussian, teal, violet, Vandyke, green, slate.
  slots: [0, 1 / 6, 2 / 6, 3 / 6, 4 / 6, 5 / 6],
  paint(ctx, { w, h, dpr, at, slot, seed, stream, quiet, column, kit }) {
    const pr = printOf(at);
    // The print's ground, at most a third of a megapixel, smooth enough to scale up.
    const res = Math.min(dpr, Math.sqrt(0.33e6 / (w * h)));
    const g = kit.shader(GROUND, w * res, h * res, { u_g: kit.rgb(pr.ground).map((v) => v / 255), u_seed: (hash(seed) % 1000) / 97, u_px: 1 / res });
    if (g) ctx.drawImage(g, 0, 0, w, h);
    else { ctx.fillStyle = mix(pr.ground, "#000000", 0.03); ctx.fillRect(0, 0, w, h); }
    kit.grain(ctx, w, h, 0.035, "blueprint-grain");

    // The drawing, on a layer of its own.
    const ink = kit.canvas(w * dpr, h * dpr), d = ink.getContext("2d");
    d.setTransform(dpr, 0, 0, dpr, 0, 0); d.lineJoin = "round";
    const sheet = Math.min(w, h), m = Math.max(9, Math.min(15, sheet * 0.017));
    const base = { k: Math.max(0.8, Math.min(1.25, sheet / 700)), white: pr.white, fine: pr.fine, text: 7 };
    border(d, base, w, h, m);
    d.save(); d.beginPath(); d.rect(m + 0.8, m + 0.8, w - 2 * m - 1.6, h - 2 * m - 1.6); d.clip();

    const machine = MACHINES[slot % MACHINES.length], who = stream("who");
    const perR = who.pick([8, 9, 10, 12]);
    const months = ["JAN.", "FEB.", "MAR.", "APR.", "MAY", "JUNE", "JULY", "AUG.", "SEPT.", "OCT.", "NOV.", "DEC."];
    const title = {
      title: machine.title, no: String(who.int(1100, 9800)),
      line: `SCALE ${who.pick(["1½ IN.", "3 IN.", "1 IN.", "2 IN."])} = 1 FT.   ${who.pick(["J.H.", "W.R.T.", "A.McL.", "E.B.", "G.S.F.", "T.O'N."])}   ${who.pick(months)} ${who.int(1896, 1912)}`,
    };
    const tb = kit.textBox({ w, h, quiet, column }), F = 12;
    const viewS = (R, o) => { const k = Math.max(0.6, Math.min(1.6, R / 22)); return { R, k, o, white: pr.white, fine: pr.fine, perR, text: Math.max(6, Math.min(11, 6.8 * k)) }; };

    if (tb?.wide) {
      // Down the gutters, each view a quarter turn round so its lettering reads from the right; the
      // main machine on one side, the title block at the foot of the other with the views beside it.
      const left = { a: m + 3, b: tb.x - F, o: -1 }, right = { a: tb.x + tb.w + F, b: w - m - 3, o: 1 };
      const mainLeft = stream("layout").chance(0.5), from = m + 5, to = h - m - 5, len = to - from;
      for (const [band, main] of [[left, mainLeft], [right, !mainLeft]]) {
        const B = band.b - band.a;
        if (B < 24) continue;
        const names = main ? machine.main : machine.side;
        let x0 = 0;
        d.save(); d.translate((band.a + band.b) / 2, to); d.rotate(-Math.PI / 2);
        if (!main) {
          const Bt = Math.min(B, 64), Lt = Math.min(len * 0.32, Bt * 4.2);
          titleBlock(d, viewS(Math.min(22, B * 0.36), band.o), Lt, Bt, title);
          x0 = Lt;
        }
        const R = Math.min(B * 0.31, (len - x0) / (VIEWS[names[0]][0] + 0.6));
        strip(d, viewS(R, band.o), names, x0, len, stream, main ? "main" : "side");
        d.restore();
      }
    } else {
      // Across the foot, under the text, the title block in the corner below the views.
      const top = tb ? tb.y + tb.h + F : h * 0.56, bot = h - m - 3, foot = bot - top;
      const Bt = Math.max(16, Math.min(30, foot * 0.2)), Lt = Math.min(w * 0.55, Bt * 7.5);
      d.save(); d.translate(w - m - 3 - Lt, bot - Bt / 2); titleBlock(d, viewS(Math.min(22, foot * 0.3), 1), Lt, Bt, title); d.restore();
      const B = foot - Bt - 4, len = w - 2 * m - 6;
      if (B >= 24) {
        const R = Math.min(B * 0.31, len / (VIEWS[machine.main[0]][0] + 0.5));
        d.save(); d.translate(m + 3, top + B / 2); strip(d, viewS(R, 1), machine.main, 0, len, stream, "main"); d.restore();
      }
    }
    d.restore();

    // Printed onto the ground: where the text runs only as a ghost between the ground and the veil,
    // everywhere else white with a little bleed into the blue.
    const W = ink.width, H = ink.height;
    let ghost = null;
    if (tb) {
      const mask = kit.canvas(W, H), mx = mask.getContext("2d");
      mx.setTransform(dpr, 0, 0, dpr, 0, 0); boxMask(mx, tb, F);
      ghost = kit.canvas(W, H);
      const gx = ghost.getContext("2d");
      gx.drawImage(ink, 0, 0);
      gx.globalCompositeOperation = "source-in"; gx.fillStyle = pr.phantom; gx.fillRect(0, 0, W, H);
      gx.globalCompositeOperation = "destination-in"; gx.drawImage(mask, 0, 0);
      d.setTransform(1, 0, 0, 1, 0, 0); d.globalAlpha = 1; d.globalCompositeOperation = "destination-out"; d.drawImage(mask, 0, 0);
    }
    const q = 3, small = kit.canvas(W / q, H / q), sx = small.getContext("2d");
    sx.imageSmoothingQuality = "medium"; sx.drawImage(ink, 0, 0, small.width, small.height);
    ctx.save(); ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 0.3; ctx.drawImage(small, 0, 0, W, H);
    ctx.globalAlpha = 1; ctx.drawImage(ink, 0, 0);
    if (ghost) ctx.drawImage(ghost, 0, 0);
    ctx.restore();
  },
  // The tracing the print was made from: white paper a touch cool, its grain, and the draughtsman's
  // faint construction in pale blue pencil, scattered over the sheet and wrapping at its edges.
  tile(ctx, { size: S, stream, paper, kit }) {
    const [L] = kit.oklch(paper), f = kit.fromOklch;
    ctx.fillStyle = f(L + 0.005, 0.006, 235); ctx.fillRect(0, 0, S, S);
    const gr = stream("grain"), n = 128, g = kit.canvas(n, n), gx = g.getContext("2d"), img = gx.createImageData(n, n);
    for (let i = 0; i < img.data.length; i += 4) { img.data[i] = img.data[i + 1] = img.data[i + 2] = 128 + gr.gauss() * 40; img.data[i + 3] = 255; }
    gx.putImageData(img, 0, 0);
    ctx.save(); ctx.globalCompositeOperation = "overlay"; ctx.globalAlpha = 0.045; ctx.fillStyle = ctx.createPattern(g, "repeat"); ctx.fillRect(0, 0, S, S); ctx.restore();
    const ink = f(L - 0.15, 0.034, 230), faint = f(L - 0.09, 0.024, 230), r = stream("marks"), k = 4, step = S / k;
    ctx.save(); ctx.lineWidth = 0.6; ctx.lineCap = "round";
    for (let j = 0; j < k; j++) for (let i = 0; i < k; i++) {
      if (r() < 0.32) continue;
      const x = (i + r.range(0.15, 0.85)) * step, y = (j + r.range(0.15, 0.85)) * step, mk = marks(r, ink, faint);
      kit.around(S, (dx, dy) => {
        const X = x + dx, Y = y + dy;
        if (X + mk.ext > 0 && X - mk.ext < S && Y + mk.ext > 0 && Y - mk.ext < S) mk.draw(ctx, X, Y);
      });
    }
    ctx.restore();
  },
};
