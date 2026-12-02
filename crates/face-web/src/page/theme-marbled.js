// Marbled: Turkish ebru and the Victorian endpaper it became, as the margin of an album page.
//
// What it depicts. Ink floated on a bath of size, dropped and combed, and taken up on a sheet of
// paper. The window is a page of an Ottoman album (a murakka): the text sits on a plain panel of
// burnished paper and the marbled sheet is its margin, so the column is calm by construction and
// the marbling fills the free space round it, the gutters and the head on a wide window, the head
// and the foot on a phone. The panel was laid on the bath like a last great drop of clear size: the
// ink it pushed aside banks up along its edge in close, crisp veins, so the pattern visibly flows
// round the text. A thumbnail is a marbled board with a paper label where its quiet box is.
//
// Who each agent is. Its place `at` picks one of the marbler's classic patterns and its own ink set,
// each with a dominant ink so agents in one area are told apart at a glance by colour as well as
// pattern: slot 0 shell stone in slate blue, then nonpareil in madder rose, gel-git (come-and-go)
// in sage, Spanish in warm grey and ochre, French curl in lilac, bouquet in sea teal. The seed
// places every drop and sets the combs' spacing, pull and phase, each from its own stream.
//
// Technique. Mathematical marbling (Jaffer and Lu): each drop of ink pushes everything already on
// the bath outward so area is kept, and each pass of a stylus or comb drags it along, every
// operation a deformation of the plane with a closed-form inverse. One fragment shader through
// kit.shader walks each pixel back through the window, the combs and the drops, latest first, until
// it lands inside a drop: that drop's ink is the pixel's. Veins are not drawn; they fall out: the
// first, dark drops are squeezed by every later one into thin rings, and every drop carries a
// little more pigment at its rim. The walk carries the deformation's Jacobian, so every boundary's
// distance is known in screen pixels: edges are antialiased exactly, and a rim or vein squeezed
// thinner than a pixel fades instead of aliasing. A shell stone's drops have a pale ring inside
// the rim; the Spanish pattern's ink lies in the fine diagonal bands a jerked sheet takes up. The
// pigment's mottle is noise in the ink's own coordinates, so the comb drags it too. Then the kit's
// grain for the paper.
//
// The tile is the same marbling, washed nearly out: a faint combed ebru in grey-blue on the map's
// own paper, as the pale ebru calligraphers wrote on. Every drop and comb repeats with the square,
// so its edges meet exactly.

const MAXD = 160;

const FRAG = `precision highp float;
uniform vec2 u_res;
uniform float u_k, u_tile, u_nd, u_nc;
uniform vec4 u_box, u_look, u_span;
uniform vec3 u_win, u_ground, u_paper, u_key;
uniform vec4 u_d[${MAXD}];
uniform vec4 u_ca[4], u_cb[4], u_cc[4];
uniform vec3 u_ink[6], u_dark[6];
const float TAU = 6.2831853, PI = 3.14159265;

float hash(vec2 p) { vec3 q = fract(vec3(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
float vnoise(vec2 p, float per) {
  vec2 i = floor(p), f = fract(p), u = f * f * (3.0 - 2.0 * f), j = i + 1.0;
  if (per > 0.0) { i = mod(i, per); j = mod(j, per); }
  return mix(mix(hash(i), hash(vec2(j.x, i.y)), u.x), mix(hash(vec2(i.x, j.y)), hash(j), u.x), u.y);
}
vec3 ink(float id) { vec3 c = u_ink[0]; for (int i = 1; i < 6; i++) if (float(i) == id) c = u_ink[i]; return c; }
vec3 dark(float id) { vec3 c = u_dark[0]; for (int i = 1; i < 6; i++) if (float(i) == id) c = u_dark[i]; return c; }
mat2 outer(vec2 a, vec2 b) { return mat2(a * b.x, a * b.y); }

void main() {
  // S the point on the window (CSS px), P where its ink was before each operation, walked back;
  // J how P moves as S does, so a boundary's distance from S is known in pixels.
  vec2 S = vec2(gl_FragCoord.x, u_res.y - gl_FragCoord.y) / u_k, P = S;
  float px = 1.0 / u_k, edge = 1e9;
  mat2 J = mat2(1.0);

  // The panel: plain paper, and the ink it pushed aside banked against its edge.
  if (u_tile == 0.0) {
    vec2 c = 0.5 * (u_box.xy + u_box.zw), d = P - c, q = abs(d) - 0.5 * (u_box.zw - u_box.xy) + u_win.x;
    float sd = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - u_win.x;
    if (sd <= 0.0) { gl_FragColor = vec4(u_paper, 1.0); return; }
    edge = sd;
    vec2 n = q.x > 0.0 && q.y > 0.0 ? normalize(q) * sign(d) : q.x > q.y ? vec2(sign(d.x), 0.0) : vec2(0.0, sign(d.y));
    float e = u_win.y * exp(-sd / u_win.z);
    P -= n * e;
    J = mat2(1.0) + (e / u_win.z) * outer(n, n);
  }

  // The combs and the stylus, latest first. 1: every tine pulls the same way; 2: the tines
  // alternate (gel-git); either may run in a wave. 3: a lattice of curls.
  for (int i = 0; i < 4; i++) {
    if (float(i) >= u_nc) break;
    vec4 A = u_ca[i], B = u_cb[i], C = u_cc[i];
    vec2 M = A.yz, N = vec2(-M.y, M.x), rel = P - C.xy;
    float s = A.w, m = dot(rel, M);
    if (A.x < 2.5) {
      float ph = TAU * m / B.z + B.w;
      float u = (dot(rel, N) + B.y * sin(ph)) / s;
      vec2 du = (N + B.y * TAU / B.z * cos(ph) * M) / s;
      float g, gp;
      if (A.x < 1.5) {
        // A row of Lorentzian pulls summed in closed form, peaks 1 on the tines, floor 0 between.
        float e = exp(TAU * C.z), ch = 0.5 * (e + 1.0 / e), g0 = (ch - 1.0) / (ch + 1.0);
        float den = ch - cos(TAU * u);
        g = ((ch - 1.0) / den - g0) / (1.0 - g0);
        gp = -(ch - 1.0) * TAU * sin(TAU * u) / (den * den) / (1.0 - g0);
      } else {
        // The same with every other tine pulling back.
        float e = exp(PI * C.z), ch1 = 0.5 * (e + 1.0 / e), sh1 = 0.5 * (e - 1.0 / e);
        float ch2 = 2.0 * ch1 * ch1 - 1.0, sh2 = 2.0 * sh1 * ch1;
        float f0 = sh1 / (ch1 - 1.0) - sh2 / (ch2 - 1.0);
        float d1 = ch1 - cos(PI * u), d2 = ch2 - cos(TAU * u);
        g = (sh1 / d1 - sh2 / d2) / f0;
        gp = (-sh1 * PI * sin(PI * u) / (d1 * d1) + sh2 * TAU * sin(TAU * u) / (d2 * d2)) / f0;
      }
      P -= B.x * g * M;
      J = (mat2(1.0) - B.x * gp * outer(M, du)) * J;
    } else {
      vec2 f = vec2(m, dot(rel, N)), w = f - s * floor(f / s + 0.5);
      float rho = length(w), Rc = 0.5 * s;
      if (rho < Rc && rho > 1e-4) {
        float t = 1.0 - rho * rho / (Rc * Rc), th = B.x * t * t * t, dth = -6.0 * B.x * t * t * rho / (Rc * Rc);
        float c = cos(th), sn = sin(th);
        vec2 w2 = vec2(c * w.x + sn * w.y, -sn * w.x + c * w.y), pw = vec2(w2.y, -w2.x);
        mat2 Jf = mat2(c, -sn, sn, c) + dth * outer(pw, w / rho);
        mat2 F = mat2(M, N), Ft = mat2(M.x, N.x, M.y, N.y);
        P += M * (w2.x - w.x) + N * (w2.y - w.y);
        J = F * Jf * Ft * J;
      }
    }
  }

  // The drops, latest first, until the point is inside one. Each pushes what lay round it outward,
  // fading out by four radii; near, how far the nearest edge passed is, and whose ink is across it.
  float hit = -1.0, tq = 0.0, din = 0.0, rimw = 0.0, near = 1e9, nid = 0.0;
  for (int i = 0; i < ${MAXD}; i++) {
    if (float(i) >= u_nd) break;
    vec4 D = u_d[i];
    vec2 v = P - D.xy;
    if (u_tile > 0.0) v -= u_tile * floor(v / u_tile + 0.5);
    float r = D.z, rr = dot(v, v);
    if (rr > 16.0 * r * r) continue;
    float rho = sqrt(rr);
    vec2 n = v / max(rho, 1e-5);
    float gl = max(length(vec2(dot(J[0], n), dot(J[1], n))), 1e-6);
    if (rho < r) { hit = D.w; tq = rho / r; din = (r - rho) / gl; rimw = u_look.x * r / gl; break; }
    float dd = (rho - r) / gl;
    if (dd < near) { near = dd; nid = floor(D.w); }
    float sq = sqrt(rr - r * r), delta = rho - sq;
    float x = clamp((rho - 2.0 * r) / (2.0 * r), 0.0, 1.0), T = 1.0 - x * x * (3.0 - 2.0 * x), dT = -6.0 * x * (1.0 - x) / (2.0 * r);
    float rp = rho - delta * T, drp = min(1.0 - (1.0 - rho / max(sq, 1e-5)) * T - delta * dT, 1e4), tg = rp / rho;
    J = (mat2(tg) + (drp - tg) * outer(n, n)) * J;
    P += n * (rp - rho);
  }

  // Where no drop lies, the ground ink the bath was first sprinkled with.
  vec3 col = u_ground;
  if (hit >= 0.0) {
    float id = floor(hit), tone = fract(hit) * 2.0 - 1.0;
    col = ink(id) * (1.0 + 0.04 * tone);
    // A shell's pale ring inside its rim.
    col = mix(col, u_paper, u_look.z * exp(-pow((tq - 0.84) / 0.055, 2.0)));
    // The rim: pigment gathered at the edge, a hairline at least, fading as it is squeezed thinner.
    float wpx = max(rimw, 0.8 * px), cover = clamp(rimw / (0.8 * px), 0.0, 1.0);
    col = mix(col, dark(id), (1.0 - smoothstep(0.0, wpx, din)) * cover * u_look.y);
  }
  // The pigment's mottle, in the ink's own coordinates, fading where the deformation squeezes it.
  float st = max(length(J[0]), length(J[1])), per = u_tile > 0.0 ? u_tile : 0.0;
  float mo = (vnoise(P / 4.0, per / 4.0) - 0.5) * clamp(2.2 - st / 2.0, 0.0, 1.0)
           + 1.2 * (vnoise(P / 16.0 + 7.0, per / 16.0) - 0.5) * clamp(2.2 - st / 8.0, 0.0, 1.0);
  col *= 1.0 + u_look.w * mo;
  // Antialiasing: the ink across the nearest edge, as much as it covers of this pixel.
  if (near < px) col = mix(col, mix(ink(nid), dark(nid), 0.5 * u_look.y), 0.5 * (1.0 - near / px));
  // Spanish: the ink taken up in fine diagonal bands as the sheet was laid down in jerks.
  if (u_span.x > 0.0) {
    vec2 dir = vec2(cos(u_span.z), sin(u_span.z));
    float t = dot(S, dir) / u_span.y + 0.9 * sin(dot(S, vec2(-dir.y, dir.x)) / 70.0 + u_span.w) + 0.35 * sin(dot(S, dir) / 23.0);
    float b = 0.5 + 0.5 * sin(TAU * t);
    col *= 1.0 - u_span.x * (b * b * b - 0.3);
  }
  // Where text will scroll over it, the pale pull of the same bath that calligraphers wrote on:
  // every channel lifted to at least u_key, so the veil has nothing to flatten.
  col = u_key + (1.0 - u_key) * col;
  // The tile's paper: a fine tooth.
  if (u_tile > 0.0) col *= 1.0 + 0.016 * (vnoise(S / 2.0, u_tile / 2.0) - 0.5);
  if (edge < px) col = mix(u_paper, col, edge / px);
  gl_FragColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}`;

// ---- The patterns -------------------------------------------------------------------------------

// A comb or stylus pass: kind 1 every tine the same way, 2 alternating (gel-git), 3 curls. M the
// way it moves, s the tines' spacing, alpha the pull (for curls, the turn), wa and wl the wave its
// path runs in, a the tines' sharpness (a fraction of s).
const perp = ([x, y]) => [-y, x];
function pass(kind, M, s, alpha, r, { a = 0.15, wa = 0, wl = 1 } = {}) {
  return { kind, M, s, alpha, a, wa, wl, ph: r.range(0, 2 * Math.PI), C: [r.range(0, 2 * s), r.range(0, 2 * s)] };
}
const gelgit = (M, R, r, k = 2.4, opts) => { const s = R * k * r.range(0.88, 1.12); return pass(2, M, s, s * r.range(1.0, 1.25), r, { a: 0.12, ...opts }); };
const fine = (M, R, r) => { const s = R * 0.44 * r.range(0.9, 1.1); return pass(1, M, s, R * r.range(0.8, 0.95), r, { a: 0.16 }); };

// Each pattern: the ground ink sprinkled over the whole bath first; the inks then dropped, in order,
// as [colour, how much of the sheet its drops cover, drop size], the first the dark one every later
// drop squeezes into veins, the last the dominant one; its stones' scale; and its passes.
const PATTERNS = [
  { name: "shell", r: 1.1, shell: 0.35, span: 0, ground: "#dcd1b6",
    inks: [["#3a4b60", 0.07, 0.5], ["#c59a94", 0.3, 0.8], ["#7e96ae", 1.0, 1.1]],
    passes: () => [] },
  { name: "nonpareil", r: 0.85, shell: 0, span: 0, ground: "#ecdcd6",
    inks: [["#5a3a46", 0.06, 0.5], ["#7c8da3", 0.22, 0.8], ["#a9b49b", 0.18, 0.8], ["#b7777f", 0.75, 1]],
    passes: (M, R, r) => [gelgit(M, R, r), fine(perp(M), R, r)] },
  { name: "gel-git", r: 0.9, shell: 0, span: 0, ground: "#dfe3d6",
    inks: [["#3d4b42", 0.07, 0.55], ["#8d9daa", 0.2, 0.8], ["#cca59c", 0.15, 0.8], ["#8ca385", 0.8, 1]],
    passes: (M, R, r) => { const s = R * 2.2 * r.range(0.9, 1.1); return [pass(2, M, s, s * r.range(1.4, 1.7), r, { a: 0.12, wa: 0.25 * s, wl: 7 * s })]; } },
  { name: "spanish", r: 1.05, shell: 0, span: 0.09, ground: "#e4ddd0",
    inks: [["#4b4137", 0.08, 0.55], ["#6d7b8b", 0.22, 0.8], ["#c8a866", 0.28, 0.85], ["#a9a093", 0.85, 1.1]],
    passes: (M, R, r) => [pass(1, M, R * 3, R * r.range(0.8, 1.0), r, { a: 0.3 })] },
  { name: "french curl", r: 0.85, shell: 0, span: 0, ground: "#e8e3ee",
    inks: [["#463b53", 0.06, 0.5], ["#a8b39b", 0.17, 0.8], ["#cfa8a6", 0.18, 0.8], ["#9a8cb0", 0.8, 1]],
    passes: (M, R, r) => [gelgit(M, R, r), fine(perp(M), R, r), pass(3, M, R * 3.6 * r.range(0.9, 1.1), r.range(4.5, 6), r)] },
  { name: "bouquet", r: 0.85, shell: 0, span: 0, ground: "#e2ebe7",
    inks: [["#2e4749", 0.06, 0.5], ["#d7cbae", 0.18, 0.8], ["#c69b93", 0.16, 0.8], ["#6d9a97", 0.8, 1]],
    passes: (M, R, r) => { const s = R * 1.7 * r.range(0.9, 1.1); return [gelgit(M, R, r), fine(perp(M), R, r), pass(1, M.map((v) => -v), s, R * r.range(0.9, 1.1), r, { a: 0.2, wa: 0.45 * s, wl: 2.2 * s })]; } },
];

// The drops: each ink's round in turn over the region, one drop to a cell of a grid sized to give
// the ink its share, at a random place in its cell, each round in random order. keep(x, y, r) says
// whether a drop can show. Latest first, as the shader walks them.
function sow(inks, R, { x0, y0, w, h }, keep, r, period = 0) {
  const out = [];
  inks.forEach(([, share, size], id) => {
    const rad = R * size;
    let g = Math.sqrt((Math.PI * rad * rad) / share);
    if (period) g = period / Math.max(1, Math.round(period / g));
    const round = [];
    for (let y = y0; y < y0 + h - 1e-6; y += g) for (let x = x0; x < x0 + w - 1e-6; x += g) {
      const d = [x + r() * g, y + r() * g, rad * r.range(0.8, 1.2), id + 0.5 + r.range(-0.45, 0.45)];
      if (keep(d[0], d[1], d[2])) round.push(d);
    }
    for (let i = round.length - 1; i > 0; i--) { const j = Math.floor(r() * (i + 1)); [round[i], round[j]] = [round[j], round[i]]; }
    out.push(...round);
  });
  return out.reverse();
}

// The signed distance from the panel, a box with rounded corners ([x0, y0, x1, y1], radius rc).
function sdBox(x, y, [x0, y0, x1, y1], rc) {
  const qx = Math.abs(x - (x0 + x1) / 2) - (x1 - x0) / 2 + rc, qy = Math.abs(y - (y0 + y1) / 2) - (y1 - y0) / 2 + rc;
  return Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - rc;
}

// The shader's uniforms for a set of drops, passes and inks.
function uniforms(kit, drops, passes, inks, darkBy) {
  const u = { u_nd: drops.length, u_nc: passes.length };
  drops.forEach((d, i) => { u[`u_d[${i}]`] = d; });
  passes.slice().reverse().forEach((c, i) => {
    u[`u_ca[${i}]`] = [c.kind, c.M[0], c.M[1], c.s];
    u[`u_cb[${i}]`] = [c.alpha, c.wa, c.wl, c.ph];
    u[`u_cc[${i}]`] = [c.C[0], c.C[1], c.a, 0];
  });
  const f = (hex) => kit.rgb(hex).map((v) => v / 255);
  inks.forEach((c, i) => {
    const [L, C, h] = kit.oklch(c);
    u[`u_ink[${i}]`] = f(c);
    u[`u_dark[${i}]`] = f(kit.fromOklch(L - darkBy, C * 1.15, h));
  });
  return u;
}

// ---- The window ---------------------------------------------------------------------------------

function paint(ctx, { w, h, dpr, at, stream, quiet, column, veil, kit }) {
  const pat = PATTERNS[Math.round((at ?? 0) * PATTERNS.length) % PATTERNS.length];
  const paper = PALETTE.paper, tb = kit.textBox({ w, h, quiet, column }), big = 4 * (w + h);
  // The panel: the box the text covers and a margin, running off the window where the text does,
  // so a wide window's marbling is its gutters and a narrow one's its foot; on a thumbnail, a label
  // on the quiet box. axis is the way the stylus runs: down a gutter, along a foot. D is how deep
  // under the panel the ink banked at its edge came from, lam the distance it eases back over.
  let box, axis, rc, D;
  if (tb) {
    const m = 12;
    box = tb.wide ? [tb.x - m, -big, tb.x + tb.w + m, h + big] : [-big, -big, w + big, tb.y + tb.h + m];
    axis = tb.wide ? [0, 1] : [1, 0];
    rc = 40; D = 30;
  } else {
    const q = quiet ?? { x: w * 0.3, y: h * 0.18, w: w * 0.4, h: h * 0.22 }, m = Math.max(5, 0.03 * Math.min(w, h));
    box = [q.x - m, q.y - m, q.x + q.w + m, q.y + q.h + m];
    axis = [0, 1];
    rc = Math.min(3 * m, (box[2] - box[0]) / 2, (box[3] - box[1]) / 2); D = rc / 1.2;
  }
  const lam = D / 3;
  // On a narrow window text scrolls over the foot, so it is the pale pull: every channel at least
  // the grey a little lighter than the veil's colour, so the veil leaves it be and inline code's own
  // tint over it still keeps its bar.
  const lin = (v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  const lum = (hex) => kit.rgb(hex).map((v) => lin(v / 255)).reduce((s, v, i) => s + v * [0.2126, 0.7152, 0.0722][i], 0);
  const floor = Math.min(0.9, 1.1 * lum(veil?.colour?.startsWith("#") ? veil.colour : "#ababab"));
  const key = tb && !tb.wide ? 1.055 * floor ** (1 / 2.4) - 0.055 : 0;

  // The stones' scale, grown until the drops that can show fit the shader.
  let R = 14 * Math.min(1.3, Math.max(0.8, Math.sqrt(w * h) / 700)) * pat.r, drops, passes;
  for (let tries = 0; ; tries++) {
    passes = pat.passes(axis, R, stream("combs"));
    // Only drops whose ink can show: within reach of the window and of the panel's edge.
    const drag = passes.reduce((s, c) => s + (c.kind === 3 ? 0.5 * c.s : c.alpha + c.wa), 0), E = drag + 1.3 * R;
    drops = sow(pat.inks, R, { x0: -E, y0: -E, w: w + 2 * E, h: h + 2 * E }, (x, y, r) => sdBox(x, y, box, rc) > -(D + drag + r), stream("drops"));
    if (drops.length <= MAXD || tries >= 6) break;
    R *= Math.sqrt(drops.length / (MAXD - 8));
  }
  drops = drops.slice(0, MAXD);

  const inks = pat.inks.map(([c]) => c), lead = inks[inks.length - 1], f = (hex) => kit.rgb(hex).map((v) => v / 255);
  const keyed = (hex) => kit.mix(hex, "#ffffff", key);
  const spanish = stream("spanish");
  const u = {
    ...uniforms(kit, drops, passes, inks, 0.13),
    u_tile: 0, u_box: box, u_win: [rc, D, lam],
    u_ground: f(pat.ground), u_paper: f(paper), u_key: [key, key, key],
    u_look: [0.06, 0.55, pat.shell, 0.06],
    u_span: [pat.span, 6.5, spanish.range(0.8, 1.1), spanish.range(0, 6.28)],
  };
  const k = Math.min(Math.max(dpr, 1), Math.sqrt(1.2e6 / (w * h)));
  u.u_k = k;
  const img = kit.shader(FRAG, w * k, h * k, u);
  if (img) ctx.drawImage(img, 0, 0, w, h);
  else {
    // Without WebGL: the margin in the pattern's own ink, flat, round the plain panel.
    ctx.fillStyle = keyed(kit.mix(paper, lead, 0.5)); ctx.fillRect(0, 0, w, h);
    ctx.fillStyle = paper; ctx.beginPath(); ctx.roundRect(box[0], box[1], box[2] - box[0], box[3] - box[1], rc); ctx.fill();
  }
  kit.grain(ctx, w, h, 0.03, "marbled-grain");
}

// ---- The tile -----------------------------------------------------------------------------------

function tile(ctx, { size, dpr, stream, paper, kit }) {
  // Grey-blue inks a few points under the map's own paper, the first the veins.
  const [L] = kit.oklch(paper), ink = (dL, c) => kit.fromOklch(L - dL, c, 248);
  const inks = [ink(0.01, 0.01), ink(0.004, 0.007), ink(0.0015, 0.003), ink(0.0065, 0.009)];
  const shares = [[0.08, 0.55], [0.3, 0.9], [0.3, 1], [0.32, 1.05]];
  const r = stream("drops"), cr = stream("combs");
  const drops = sow(inks.map((c, i) => [c, ...shares[i]]), 46, { x0: 0, y0: 0, w: size, h: size }, () => true, r, size).slice(0, MAXD);
  // A gel-git down the sheet in a long wave, then a broad comb across it, each repeating with the square.
  const passes = [
    { kind: 2, M: [0, 1], s: size / 6, alpha: size / 6 * cr.range(0.9, 1.1), a: 0.13, wa: 10, wl: size / 2, ph: cr.range(0, 6.28), C: [cr.range(0, size), 0] },
    { kind: 1, M: [1, 0], s: size / 6, alpha: 26, a: 0.22, wa: 9, wl: size / 2, ph: cr.range(0, 6.28), C: [0, cr.range(0, size)] },
  ];
  const f = (hex) => kit.rgb(hex).map((v) => v / 255);
  const u = {
    ...uniforms(kit, drops, passes, inks, 0.005),
    u_tile: size, u_k: dpr, u_box: [0, 0, 0, 0], u_win: [1, 0, 1], u_key: [0, 0, 0],
    u_ground: f(paper), u_paper: f(paper), u_look: [0.07, 0.6, 0, 0.012], u_span: [0, 1, 0, 0],
  };
  const img = kit.shader(FRAG, size * dpr, size * dpr, u);
  // Drawn pixel for pixel: smoothing would shift it a fraction of a pixel and show the repeat.
  ctx.imageSmoothingEnabled = false;
  if (img) ctx.drawImage(img, 0, 0, size, size);
  else { ctx.fillStyle = paper; ctx.fillRect(0, 0, size, size); }
}

const PALETTE = {
  paper: "#f5f2ea", tint: "#fbf9f4", line: "#e3ded2",
  ink: "#1d1c1a", body: "#3b3935", muted: "#827d74",
  accent: "#3d5878", figure: ["#4f6e8e", "#9b5a63", "#5d7a59", "#857245"], cover_ink: "#1d1c1a", cover_body: "#3b3935",
};

export default {
  name: "marbled",
  about: "Turkish ebru and Victorian marbled endpaper: the text on a plain panel, the marbling its margin.",
  display: { family: "Libre Caslon Text", files: ["font-libre-caslon-text.woff2"], weights: "400 700", bold: 620, axes: null },
  palette: PALETTE,
  // Shell, nonpareil, gel-git, Spanish, French curl, bouquet: slate, rose, sage, ochre-grey, lilac, teal.
  slots: [0, 1 / 6, 2 / 6, 3 / 6, 4 / 6, 5 / 6],
  paint,
  tile,
};
