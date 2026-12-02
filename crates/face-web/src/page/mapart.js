// ─── The map's art (spike) ─────────────────────────────────────────────────
// Each area's theme, painted as its cover picture at low resolution (its
// field), turned into fields (tone, edges, direction, colour), and drawn on
// the map's paper by one style's shader. The fields are smooth and the style
// thresholds them per screen pixel, so a line or a wash's edge is crisp at
// every zoom, the way a distance field draws text. The picture is a function
// of the area's look alone; the layout only says where it sits.

import { paintInto, quietOf } from "./theme.js";

export const FIELD_DPR = 0.5;
const SAL = new URLSearchParams(location.search).get("sal") === "1";

// Paint `theme` for `who` as a cover picture of w×h world px and derive its fields.
export function fieldOf(theme, who, w, h, dpr = FIELD_DPR, column = null) {
  const canvas = document.createElement("canvas");
  const t0 = performance.now();
  paintInto(canvas, theme, who, column ? quietOf({ w, h }, column) : null, { w, h, dpr }, column);
  const paintMs = performance.now() - t0;
  const W = canvas.width, H = canvas.height;
  const px = canvas.getContext("2d").getImageData(0, 0, W, H).data;
  const t1 = performance.now();
  const f = derive(px, W, H, W / w);
  return { w, h, W, H, ...f, paintMs, deriveMs: performance.now() - t1, picture: canvas };
}

function gauss(src, W, H, s) {
  const r = Math.max(1, Math.ceil(s * 3)), k = new Float32Array(2 * r + 1);
  let sum = 0;
  for (let i = -r; i <= r; i++) sum += k[i + r] = Math.exp(-(i * i) / (2 * s * s));
  for (let i = 0; i < k.length; i++) k[i] /= sum;
  const tmp = new Float32Array(W * H), out = new Float32Array(W * H);
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    let a = 0;
    for (let i = -r; i <= r; i++) a += k[i + r] * src[y * W + Math.min(W - 1, Math.max(0, x + i))];
    tmp[y * W + x] = a;
  }
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    let a = 0;
    for (let i = -r; i <= r; i++) a += k[i + r] * tmp[Math.min(H - 1, Math.max(0, y + i)) * W + x];
    out[y * W + x] = a;
  }
  return out;
}
function box3(src, W, H, r) {
  let a = src;
  for (let pass = 0; pass < 3; pass++) {
    const t = new Float32Array(W * H), o = new Float32Array(W * H);
    for (let y = 0; y < H; y++) {
      let acc = 0;
      for (let i = -r; i <= r; i++) acc += a[y * W + Math.min(W - 1, Math.max(0, i))];
      for (let x = 0; x < W; x++) {
        t[y * W + x] = acc / (2 * r + 1);
        acc += a[y * W + Math.min(W - 1, x + r + 1)] - a[y * W + Math.max(0, x - r)];
      }
    }
    for (let x = 0; x < W; x++) {
      let acc = 0;
      for (let i = -r; i <= r; i++) acc += t[Math.min(H - 1, Math.max(0, i)) * W + x];
      for (let y = 0; y < H; y++) {
        o[y * W + x] = acc / (2 * r + 1);
        acc += t[Math.min(H - 1, y + r + 1) * W + x] - t[Math.max(0, y - r) * W + x];
      }
    }
    a = o;
  }
  return a;
}

// A running min (or max) over a window of 2r+1 along x (step 1) or y (step W).
function run(src, W, H, r, alongY, take) {
  const out = new Float32Array(W * H), n = alongY ? H : W, m = alongY ? W : H;
  const buf = new Float32Array(n);
  for (let j = 0; j < m; j++) {
    for (let i = 0; i < n; i++) buf[i] = src[alongY ? i * W + j : j * W + i];
    for (let i = 0; i < n; i++) {
      let v = buf[i];
      for (let d = Math.max(0, i - r); d <= Math.min(n - 1, i + r); d++) v = take(v, buf[d]);
      out[alongY ? i * W + j : j * W + i] = v;
    }
  }
  return out;
}
// What of `f` is long, thin and upright: a run taller than 2·len that is narrower than 2·thick.
// The map's streams run down the page, so such a stroke in a picture would read as one.
function uprightStrokes(f, W, H, len, thick) {
  const tall = run(run(f, W, H, len, true, Math.min), W, H, len, true, Math.max);
  const wide = run(run(tall, W, H, thick, false, Math.min), W, H, thick, false, Math.max);
  const out = new Float32Array(W * H);
  for (let i = 0; i < W * H; i++) out[i] = Math.max(0, tall[i] - wide[i]);
  return run(out, W, H, Math.max(1, Math.round(thick / 2)), false, Math.max);
}

// The fields: A = (tone, fine edges, edge strength, coarse edges), C = the edge's direction as
// (cos 2θ, sin 2θ), colour = the picture, tint = its mean colour.
// Tone is how much pigment a place takes. A dark picture keeps its values (night stays darker than
// day) but only near its subject: tone is weighted by salience, how much happens nearby, so an
// empty sky fades to paper and no picture shows as a tinted box. Hue counts as well as value, so
// pale mountains on a yellow plain still part from it.
function derive(px, W, H, S) {
  const n = W * H, L = new Float32Array(n), A_ = new Float32Array(n), B_ = new Float32Array(n), col = new Uint8Array(n * 4);
  let mr = 0, mg = 0, mb = 0;
  const lin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  for (let i = 0; i < n; i++) {
    const r = px[4 * i] / 255, g = px[4 * i + 1] / 255, b = px[4 * i + 2] / 255;
    const R = lin(r), G = lin(g), B = lin(b);
    const l = Math.cbrt(0.4122214708 * R + 0.5363325363 * G + 0.0514459929 * B);
    const m = Math.cbrt(0.2119034982 * R + 0.6806995451 * G + 0.1073969566 * B);
    const s = Math.cbrt(0.0883024619 * R + 0.2817188376 * G + 0.6299787005 * B);
    L[i] = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
    A_[i] = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
    B_[i] = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
    col[4 * i] = px[4 * i]; col[4 * i + 1] = px[4 * i + 1]; col[4 * i + 2] = px[4 * i + 2]; col[4 * i + 3] = 255;
    mr += r; mg += g; mb += b;
  }
  // S is field px per world px: every scale below is in world px.
  const g1 = gauss(L, W, H, 1.0 * S), g2 = gauss(L, W, H, 1.6 * S), c1 = gauss(L, W, H, 2.2 * S), c2 = gauss(L, W, H, 3.5 * S);
  const ga = gauss(A_, W, H, 1.2 * S), gb = gauss(B_, W, H, 1.2 * S);
  const R0 = Math.max(2, Math.round(0.03 * Math.min(W, H)));
  const baseL = box3(L, W, H, R0), baseA = box3(A_, W, H, R0), baseB = box3(B_, W, H, R0);
  const gx = new Float32Array(n), gy = new Float32Array(n), energy = new Float32Array(n);
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    const i = y * W + x, xr = y * W + Math.min(W - 1, x + 1), xl = y * W + Math.max(0, x - 1), yd = Math.min(H - 1, y + 1) * W + x, yu = Math.max(0, y - 1) * W + x;
    gx[i] = (c1[xr] - c1[xl]) / 2 * S; gy[i] = (c1[yd] - c1[yu]) / 2 * S;
    const ex = Math.hypot(g1[xr] - g1[xl], 2 * (ga[xr] - ga[xl]), 2 * (gb[xr] - gb[xl]));
    const ey = Math.hypot(g1[yd] - g1[yu], 2 * (ga[yd] - ga[yu]), 2 * (gb[yd] - gb[yu]));
    energy[i] = Math.hypot(ex, ey) * S;
  }
  // Salience: edge energy gathered over a wide neighbourhood, against the picture's own busiest parts.
  const sal = box3(energy, W, H, Math.round(R0 * 1.6));
  const sorted = Float32Array.from(sal).sort(), top = sorted[Math.floor(n * 0.97)] || 1;
  const jxx = new Float32Array(n), jxy = new Float32Array(n), jyy = new Float32Array(n);
  for (let i = 0; i < n; i++) { jxx[i] = gx[i] * gx[i]; jxy[i] = gx[i] * gy[i]; jyy[i] = gy[i] * gy[i]; }
  const sxx = gauss(jxx, W, H, 4 * S), sxy = gauss(jxy, W, H, 4 * S), syy = gauss(jyy, W, H, 4 * S);
  const A = new Float32Array(n * 4), C = new Float32Array(n * 4);
  const ink = new Float32Array(n);
  for (let i = 0; i < n; i++) ink[i] = Math.max(Math.max(0, 0.92 - g1[i]) * 0.6, Math.hypot(ga[i], gb[i]) * 2, Math.abs(g1[i] - baseL[i]) * 2);
  const upright = uprightStrokes(ink, W, H, Math.round(40 * S), Math.max(2, Math.round(4 * S)));
  const smooth = (a, b, x) => { const t = Math.min(1, Math.max(0, (x - a) / (b - a))); return t * t * (3 - 2 * t); };
  // Value, normalised per picture: its lightest places are paper, its most common value a pale
  // wash, its darkest the deepest the map allows. A night keeps its moon as paper and its sky as a
  // light wash; a day keeps its haze as paper. The picture's value order survives; its key does not.
  const sl = Float32Array.from(g2).sort(), q = (p) => sl[Math.min(n - 1, Math.floor(n * p))];
  const lo = q(0.02), med = q(0.5), hi = Math.max(q(0.985), med + 0.02);
  const MED = +(new URLSearchParams(location.search).get("med") || 0.14);
  const VALUE = (l) => (l >= med ? MED * (hi - l) / (hi - med) : MED + (1 - MED) * (med - l) / Math.max(0.02, med - lo));
  for (let i = 0; i < n; i++) {
    const near = SAL ? smooth(0.08, 0.7, sal[i] / top) : 1;
    const value = 0.45 * Math.min(1, Math.max(0, VALUE(g2[i])));
    const hue = 0.4 * Math.hypot(baseA[i], baseB[i]);
    const dark = Math.max(0, baseL[i] - g1[i]), light = Math.max(0, g1[i] - baseL[i]);
    const apart = Math.hypot(ga[i] - baseA[i], gb[i] - baseB[i]);
    const LC = +(new URLSearchParams(location.search).get("lc") || 1.8);
    const t = near * (value + hue) + LC * (1.2 * dark + 1.4 * apart - 0.8 * light);
    const cut = smooth(0.02, 0.08, upright[i]);
    A[4 * i] = Math.min(1, Math.max(0, t)) * (1 - cut);
    A[4 * i + 1] = (g1[i] - g2[i]) * 9;
    A[4 * i + 2] = Math.min(1, Math.hypot(gx[i], gy[i]) / 0.03);
    A[4 * i + 3] = (c1[i] - c2[i]) * 7;
    const a = Math.atan2(2 * sxy[i], sxx[i] - syy[i]) / 2 + Math.PI / 2;
    C[4 * i] = Math.cos(2 * a); C[4 * i + 1] = Math.sin(2 * a); C[4 * i + 2] = cut; C[4 * i + 3] = 1;
  }
  return { A, C, col, tint: [mr / n, mg / n, mb / n] };
}

// ─── Drawing ───────────────────────────────────────────────────────────────
const VERT = `#version 300 es
in vec2 a_c;
uniform vec4 u_rect; uniform vec3 u_cam; uniform vec2 u_view;
out vec2 v_uv; out vec2 v_p;
void main() {
  v_uv = a_c;
  v_p = mix(u_rect.xy, u_rect.zw, a_c);
  vec2 s = (u_cam.xy + v_p * u_cam.z) / u_view * 2.0 - 1.0;
  gl_Position = vec4(s.x, -s.y, 0, 1);
}`;

const HEAD = `#version 300 es
precision highp float;
in vec2 v_uv; in vec2 v_p;
uniform sampler2D u_a, u_b, u_c;
uniform vec4 u_rect; uniform float u_seed, u_s; uniform vec3 u_tint; uniform vec2 u_tex;
out vec4 o;
float h21(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float vn(vec2 p) { vec2 i = floor(p), f = fract(p), u = f * f * (3. - 2. * f);
  return mix(mix(h21(i), h21(i + vec2(1, 0)), u.x), mix(h21(i + vec2(0, 1)), h21(i + vec2(1, 1)), u.x), u.y); }
float fbm(vec2 p) { float s = 0., a = .5; for (int i = 0; i < 4; i++) { s += a * vn(p); p = p * 2.03 + 17.1; a *= .5; } return s / .9375; }
// Noise of feature size f world px, faded to its mean once it is under ~2 device px.
float fine(vec2 p, float f) { return mix(.5, vn(p / f), smoothstep(1., 3., f * u_s)); }
// Bicubic (B-spline) sampling from four bilinear taps, so thresholds of a field stay smooth when magnified.
vec4 cubic(sampler2D t, vec2 uv) {
  vec2 st = uv * u_tex - .5, i = floor(st), f = fract(st);
  vec2 w0 = (1. - f) * (1. - f) * (1. - f) / 6., w1 = (4. - 6. * f * f + 3. * f * f * f) / 6.;
  vec2 w2 = (1. + 3. * f + 3. * f * f - 3. * f * f * f) / 6., w3 = f * f * f / 6.;
  vec2 g0 = w0 + w1, g1 = w2 + w3, h0 = (w1 / g0 - 1. + i + .5) / u_tex, h1 = (w3 / g1 + 1. + i + .5) / u_tex;
  return g0.y * (g0.x * texture(t, vec2(h0.x, h0.y)) + g1.x * texture(t, vec2(h1.x, h0.y)))
       + g1.y * (g0.x * texture(t, vec2(h0.x, h1.y)) + g1.x * texture(t, vec2(h1.x, h1.y)));
}
// A vignette, not a card: a rounded, ragged patch that ends short of the territory's sides and
// thins out upward, into the past, as a wash running dry.
float mask() {
  vec2 size = u_rect.zw - u_rect.xy, c = (v_uv - .5) * 2.;
  float wob = fbm(v_p / (.22 * size.x) + u_seed) - .5;
  float r = pow(pow(abs(c.x), 2.4) + pow(abs(c.y), 2.4), 1. / 2.4) + .32 * wob;
  return smoothstep(1., .72, r) * smoothstep(-.04, .32, v_uv.y + .2 * wob);
}
// A colour as a faded stain: its hue at a middle value, most of its chroma gone.
vec3 stain(vec3 c, float sat) {
  float l = dot(c, vec3(.299, .587, .114));
  vec3 g = mix(vec3(l), c, sat), hn = g / max(max(g.r, g.g), max(g.b, .04));
  return mix(vec3(.52, .5, .46), hn * .78, .55 + .45 * sat);
}
const vec3 SEPIA = vec3(.33, .24, .16);
vec3 inkOf() { vec3 t = u_tint / max(max(u_tint.r, u_tint.g), max(u_tint.b, .04)); return mix(SEPIA, t * .38, .3); }
// Pen lines on the field's edges: the zero crossing of a difference of Gaussians, at a width in
// world px, crisp at any zoom, broken here and there as a pen lifts.
float pen(float E, float strength, float width) {
  float dE = length(vec2(dFdx(E), dFdy(E))) + 1e-5;
  float dist = abs(E) / dE, w = max(.6, width * u_s);
  float cov = 1. - smoothstep(w * .5 - .5, w * .5 + .5, dist);
  float lift = smoothstep(.28, .5, vn(v_p / 16. + 7.3 * u_seed)) * (1. - texture(u_c, v_uv).b);
  return cov * smoothstep(.45, .9, strength) * lift * min(1., width * u_s / .6);
}
`;

const PAPER = `#version 300 es
precision highp float;
in vec2 v_uv; in vec2 v_p;
uniform float u_s;
out vec4 o;
float h21(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float vn(vec2 p) { vec2 i = floor(p), f = fract(p), u = f * f * (3. - 2. * f);
  return mix(mix(h21(i), h21(i + vec2(1, 0)), u.x), mix(h21(i + vec2(0, 1)), h21(i + vec2(1, 1)), u.x), u.y); }
void main() {
  vec3 ground = vec3(.941, .933, .902);
  float fib = mix(.5, vn(v_p * vec2(.9, .25)), smoothstep(1., 3., 1.5 * u_s));
  float cloud = vn(v_p / 260.) * .6 + vn(v_p / 90.) * .4;
  o = vec4(ground * (1. - .018 * fib - .02 * cloud + .012), 1);
}`;

export const STYLES = {
  none: HEAD + `void main() { o = vec4(1); }`,
  // Faded watercolour: flat washes laid one over another, each drying to a darker edge, no line.
  watercolour: HEAD + `
void main() {
  vec4 A = cubic(u_a, v_uv); vec3 col = texture(u_b, v_uv).rgb;
  float m = mask();
  float t = A.r * m + (fbm(v_p / 38. + u_seed) - .5) * .06 + (vn(v_p / 9.) - .5) * .012;
  float dt = length(vec2(dFdx(t), dFdy(t))) + 1e-6;
  float edge = smoothstep(.1, .45, A.b);
  float D = 0.;
  for (int i = 0; i < 4; i++) {
    float th = float[4](.04, .12, .24, .4)[i];
    float sd = (t - th) / dt;
    float inside = clamp(sd + .5, 0., 1.);
    float rim = inside * (1. - smoothstep(0., max(1.2, 2.2 * u_s), sd)) * (.35 + .65 * edge);
    D += inside * .16 + rim * .12;
  }
  D *= .8 + .4 * fine(v_p, 2.);
  vec3 P = mix(vec3(1), stain(col, .38), clamp(D, 0., .55));
  o = vec4(P, 1);
}`,
  // Hand-tinted: a pen drawing in iron-gall ink over one flat, faded wash, as an old map was coloured by hand.
  "pen-and-wash": HEAD + `
void main() {
  vec4 A = cubic(u_a, v_uv); vec3 col = texture(u_b, v_uv).rgb;
  float m = mask();
  float t = A.r * m + (fbm(v_p / 30. + u_seed) - .5) * .05;
  float dt = length(vec2(dFdx(t), dFdy(t))) + 1e-6;
  float wash = clamp((t - .07) / dt + .5, 0., 1.) * (.14 + .12 * smoothstep(.07, .5, t));
  wash *= .8 + .4 * fine(v_p, 2.4);
  vec3 P = mix(vec3(1), stain(col, .45), wash);
  float ink = max(pen(A.a, A.b * 1.6, .9), .75 * pen(A.g, A.b * 1.3, .6)) * m;
  P *= mix(vec3(1), inkOf(), ink * .75);
  o = vec4(P, 1);
}`,
  // Copperplate: tone as engraved hatching in one ink, contours cut over it.
  engraving: HEAD + `
float hatch(vec2 p, float ang, float space, float tone) {
  vec2 q = p + vec2(0., 5. * (vn(p / 45. + u_seed) - .5));
  float u = (cos(ang) * q.y - sin(ang) * q.x) / space;
  float d = abs(fract(u) - .5), fw = fwidth(u);
  float half_ = clamp(tone, 0., .48);
  float cov = clamp((half_ - d) / max(fw, 1e-4) + .5, 0., 1.) * smoothstep(0., .04, half_);
  return mix(cov, 1.4 * half_, smoothstep(.22, .45, fw));
}
void main() {
  vec4 A = cubic(u_a, v_uv);
  float m = mask(), T = A.r * m;
  float h1 = hatch(v_p, -.12, 3.4, (T - .08) * 1.1);
  float h2 = hatch(v_p, 1.02, 3.9, (T - .3) * .9);
  float h3 = hatch(v_p, 2.2, 4.6, (T - .5) * .8);
  float region = clamp((T - .1) / (fwidth(T) + 1e-5) + .5, 0., 1.);
  float ink = max(max(h1, h2), h3) * region;
  ink = max(ink, max(pen(A.a, A.b, 1.0), .6 * pen(A.g, A.b * .7, .7)) * m);
  vec3 P = mix(vec3(1), inkOf(), ink * .58);
  o = vec4(P, 1);
}`,
  // Pastel: chalk dragged along the picture's forms, catching on the paper's tooth.
  pastel: HEAD + `
void main() {
  vec4 A = cubic(u_a, v_uv); vec3 col = texture(u_b, v_uv).rgb; vec2 cs = texture(u_c, v_uv).rg;
  float m = mask(), T = A.r * m;
  float th = .5 * atan(cs.y, cs.x); vec2 d = vec2(cos(th), sin(th));
  vec2 q = vec2(dot(v_p, d), dot(v_p, vec2(-d.y, d.x)));
  // Soft chalk: streaks laid along the forms, blended, the paper's tooth left bare where it is thin.
  float stroke = .6 * vn(q / vec2(46., 5.) + u_seed) + .4 * mix(.5, vn(q / vec2(18., 2.2) - u_seed), smoothstep(1., 3., 2.2 * u_s));
  float tooth = .7 * fine(v_p, 1.8) + .3 * fine(v_p + 31., .9);
  float amt = clamp(T * 1.25 * (.55 + .9 * stroke), 0., 1.);
  float cov = smoothstep(1. - amt - .22, 1. - amt + .22, tooth) * smoothstep(.0, .12, amt);
  vec3 s = mix(stain(col, .7), vec3(1), .12);
  vec3 P = mix(vec3(1), s, cov * .62);
  o = vec4(P, 1);
}`,
};

// The layer: one WebGL canvas under the map's lines, the paper and every area's picture on it.
// set(areas) with each { key, rect: [x0, y0, x1, y1] world px, field, seed }; camera(x, y, k); draw().
export function artLayer(canvas, styleName = "watercolour", maxDpr = 2) {
  const gl = canvas.getContext("webgl2", { antialias: false, alpha: false, preserveDrawingBuffer: true });
  const compile = (frag) => {
    const p = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, VERT], [gl.FRAGMENT_SHADER, frag]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src); gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      gl.attachShader(p, s);
    }
    gl.bindAttribLocation(p, 0, "a_c");
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
    const u = {};
    for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) { const n = gl.getActiveUniform(p, i).name; u[n] = gl.getUniformLocation(p, n); }
    return { p, u };
  };
  const paper = compile(PAPER);
  let style = compile(STYLES[styleName]);
  const buf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buf);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  let cam = { x: 0, y: 0, k: 1 }, areas = [];
  const textures = new WeakMap();
  const upload = (W, H, levels, internal, format, type) => {
    const t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    levels.forEach((data, i) => gl.texImage2D(gl.TEXTURE_2D, i, internal, Math.max(1, W >> i), Math.max(1, H >> i), 0, format, type, data));
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAX_LEVEL, levels.length - 1);
    return t;
  };
  const texOf = (f) => {
    let t = textures.get(f);
    if (!t) {
      t = {
        a: upload(f.W, f.H, mips(f.A, f.W, f.H, Float32Array), gl.RGBA16F, gl.RGBA, gl.FLOAT),
        b: upload(f.W, f.H, mips(f.col, f.W, f.H, Uint8Array), gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE),
        c: upload(f.W, f.H, mips(f.C, f.W, f.H, Float32Array), gl.RGBA16F, gl.RGBA, gl.FLOAT),
      };
      textures.set(f, t);
    }
    return t;
  };
  function draw() {
    const dpr = Math.min(maxDpr, window.devicePixelRatio || 1), w = canvas.clientWidth, h = canvas.clientHeight;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) { canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr); }
    gl.viewport(0, 0, canvas.width, canvas.height);
    const s = cam.k * dpr;
    gl.disable(gl.BLEND);
    gl.useProgram(paper.p);
    gl.uniform4f(paper.u.u_rect, -cam.x / cam.k, -cam.y / cam.k, (w - cam.x) / cam.k, (h - cam.y) / cam.k);
    gl.uniform3f(paper.u.u_cam, cam.x, cam.y, cam.k); gl.uniform2f(paper.u.u_view, w, h); gl.uniform1f(paper.u.u_s, s);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.DST_COLOR, gl.ZERO);
    gl.useProgram(style.p);
    const u = style.u;
    gl.uniform3f(u.u_cam, cam.x, cam.y, cam.k); gl.uniform2f(u.u_view, w, h); gl.uniform1f(u.u_s, s);
    gl.uniform1i(u.u_a, 0); gl.uniform1i(u.u_b, 1); gl.uniform1i(u.u_c, 2);
    for (const a of areas) {
      if (!a.field) continue;
      const [x0, y0, x1, y1] = a.rect;
      if (cam.x + x1 * cam.k < 0 || cam.x + x0 * cam.k > w || cam.y + y1 * cam.k < 0 || cam.y + y0 * cam.k > h) continue;
      const t = texOf(a.field);
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, t.a);
      gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, t.b);
      gl.activeTexture(gl.TEXTURE2); gl.bindTexture(gl.TEXTURE_2D, t.c);
      gl.uniform4f(u.u_rect, x0, y0, x1, y1);
      gl.uniform1f(u.u_seed, a.seed ?? 0);
      gl.uniform3f(u.u_tint, ...a.field.tint);
      gl.uniform2f(u.u_tex, a.field.W, a.field.H);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }
  }
  return {
    set(list) { areas = list; },
    camera(x, y, k) { cam = { x, y, k }; },
    style(name) { style = compile(STYLES[name]); },
    draw,
  };
}

// The mip chain of an RGBA field, each level the 2×2 mean of the one before.
function mips(data, W, H, Kind) {
  const out = [data];
  let w = W, h = H, src = data;
  while (w > 1 || h > 1) {
    const nw = Math.max(1, w >> 1), nh = Math.max(1, h >> 1), dst = new Kind(nw * nh * 4);
    for (let y = 0; y < nh; y++) for (let x = 0; x < nw; x++) for (let c = 0; c < 4; c++) {
      const x0 = Math.min(w - 1, 2 * x), x1 = Math.min(w - 1, 2 * x + 1), y0 = Math.min(h - 1, 2 * y), y1 = Math.min(h - 1, 2 * y + 1);
      dst[(y * nw + x) * 4 + c] = (src[(y0 * w + x0) * 4 + c] + src[(y0 * w + x1) * 4 + c] + src[(y1 * w + x0) * 4 + c] + src[(y1 * w + x1) * 4 + c]) / 4;
    }
    out.push(dst); src = dst; w = nw; h = nh;
  }
  return out;
}
