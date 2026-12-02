// The themes an area wears (`Theme` in crates/core/src/design.rs), the kit their grounds are painted
// with, and how the face dresses a chat window in one and paints its ground (ground.js).
//
// A theme is the module theme-<name>.js, whose default export is
//   { name, about, palette, display, slots, paint(ctx, scene), tile(ctx, scene) }
// palette holds design.rs's `Palette` fields as hex colours (figure: four); display its `Face`
// ({ family, files, weights, bold, axes }), its files served beside this module as page files; slots the identities'
// places in the theme's range of colour, in [0, 1), in the order checked by eye: slot 0 the area's
// main agent, then each next agent as far from those before as the art allows.
//
// paint draws into a 2D context already scaled to CSS pixels, given
//   scene = { w, h, dpr, seed, slot, at, line, root, rng, stream, noise, quiet, column, veil, kit }
// where quiet is the box the first text in the window sits in ({ x, y, w, h }, CSS px), which the
// art keeps calm, and column ({ x, w }) the text column across the window's whole height. The window
// is the chat window, any shape from a phone's (about 0.45 wide to high) to a desktop chat card's
// (about 1.05) and wider, and the painting is composed for the one it is given. It stays still
// while whatever the window shows (the chat, a page) scrolls over it, so the column ends up under
// text: the art keeps it open (sea, sky, plain ground) and puts its subject in the window's free
// space, which kit.textBox(scene) gives as the box to keep open. A window with gutters a subject
// fits in keeps its subject in them, or above the first text; a narrow one (a phone) at its foot,
// which shows between and after the text. Each block's veil eases to nothing across the gutters, so a
// subject in the gutter's outer part stays nearly whole as text passes beside it; on a narrow
// window it runs off both edges. veil ({ colour, blend }, CSS values) is what a block's veil brings
// the art under the text to: a ground that keeps its column at least that light (that dark, on a
// dark page) is left as it is when text scrolls over it, so no pale band slides over its subject.
// A picture with no
// window (a thumbnail) gets a small quiet box in the upper middle and no column, so it is
// composed as a cover would be. dpr is the device pixels per CSS pixel, for shaders and hairlines.
// seed, slot, root and line are the task's `Identity`; at is its slot's place (slots[slot], round
// again past the last), which the ground maps onto its own colour. stream(part) is a random source of
// its own for one part of the picture ("sun", "coast"): each part draws from its own stream, so
// changing how one part draws leaves every agent's other parts where they were. rng is one stream for
// the whole picture. line is the task's place in the tree below its furthest ancestor wearing the same
// theme, the child numbers from there down ([] for that agent, [2] for its third child, [2, 0] for that
// one's first), for a ground whose picture of a child is a closer look at its parent's; root is that
// ancestor's seed, which such a ground paints the whole line's picture from.
// paint is synchronous and deterministic in the identity and size, never animated, and may use only
// fonts the page has already loaded (wear waits for the display face).
//
// tile, which a theme may have, paints the area's patch of the map: one seamless square, repeated
// under the map's streams, nodes and names, given
//   scene = { size, dpr, rng, stream, noise, paper, kit }
// where size is the square's side in CSS px (TILE), and paper the map's ground, which its own ground
// stays within a few points of lightness of, so neighbouring areas sit together. It is painted once
// per theme and dpr (paintTile) and shown at any zoom without being painted again, at 0.5x to 2x the
// size it was painted at: line work, a faded wash, a paper's texture, never what reads as blur. Like
// an old map's paper, it reads as paper and doesn't stand out, and the streams and names stay what is
// seen: a little colour, low in chroma, and no orange or gold (hue 35-75 only near grey), which is
// Max's own colour on the map. It is opaque, synchronous and deterministic; its edges meet when
// repeated: kit.around(size, draw) draws something in each wrapped place it shows, and
// kit.periodic(f, size) makes any field f(x, y) repeat every size.
//
// Neither paint nor tile touches `document`: kit.canvas(w, h) makes the canvas a picture needs, so
// either can run off the page's thread.

// FNV-1a over the seed string, so an agent's id always gives the same number.
export function hash(str) {
  let h = 2166136261;
  for (const ch of String(str)) { h ^= ch.codePointAt(0); h = Math.imul(h, 16777619); }
  return h >>> 0;
}

// A seeded random source (mulberry32) with a few helpers.
export function rng(seed) {
  let a = typeof seed === "number" ? seed >>> 0 : hash(seed);
  const r = () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  r.range = (lo, hi) => lo + (hi - lo) * r();
  r.int = (lo, hi) => Math.floor(lo + (hi - lo + 1) * r());
  r.pick = (xs) => xs[Math.floor(r() * xs.length)];
  r.chance = (p) => r() < p;
  r.gauss = () => { let u = 0, v = 0; while (!u) u = r(); while (!v) v = r(); return Math.sqrt(-2 * Math.log(u)) * Math.cos(6.283185307 * v); };
  r.fork = (label) => rng(hash(label) ^ Math.floor(r() * 4294967296));
  return r;
}

// Seeded 2D simplex noise in [-1, 1], with fractal sums and domain warping.
export function noise(seed) {
  const r = rng(seed), perm = new Uint8Array(512), p = new Uint8Array(256);
  for (let i = 0; i < 256; i++) p[i] = i;
  for (let i = 255; i > 0; i--) { const j = Math.floor(r() * (i + 1)); [p[i], p[j]] = [p[j], p[i]]; }
  for (let i = 0; i < 512; i++) perm[i] = p[i & 255];
  const G = [[1, 1], [-1, 1], [1, -1], [-1, -1], [1, 0], [-1, 0], [0, 1], [0, -1]];
  const F2 = 0.5 * (Math.sqrt(3) - 1), G2 = (3 - Math.sqrt(3)) / 6;
  function n2(x, y) {
    const s = (x + y) * F2, i = Math.floor(x + s), j = Math.floor(y + s), t = (i + j) * G2;
    const x0 = x - (i - t), y0 = y - (j - t), i1 = x0 > y0 ? 1 : 0, j1 = 1 - i1;
    const x1 = x0 - i1 + G2, y1 = y0 - j1 + G2, x2 = x0 - 1 + 2 * G2, y2 = y0 - 1 + 2 * G2;
    const ii = i & 255, jj = j & 255;
    let n = 0, q;
    let t0 = 0.5 - x0 * x0 - y0 * y0;
    if (t0 > 0) { q = G[perm[ii + perm[jj]] & 7]; t0 *= t0; n += t0 * t0 * (q[0] * x0 + q[1] * y0); }
    let t1 = 0.5 - x1 * x1 - y1 * y1;
    if (t1 > 0) { q = G[perm[ii + i1 + perm[jj + j1]] & 7]; t1 *= t1; n += t1 * t1 * (q[0] * x1 + q[1] * y1); }
    let t2 = 0.5 - x2 * x2 - y2 * y2;
    if (t2 > 0) { q = G[perm[ii + 1 + perm[jj + 1]] & 7]; t2 *= t2; n += t2 * t2 * (q[0] * x2 + q[1] * y2); }
    return 70 * n;
  }
  function fbm(x, y, octaves = 5, lacunarity = 2, gain = 0.5) {
    let sum = 0, amp = 1, norm = 0;
    for (let o = 0; o < octaves; o++) { sum += amp * n2(x, y); norm += amp; amp *= gain; x = x * lacunarity + 17.3; y = y * lacunarity - 9.1; }
    return sum / norm;
  }
  // fbm sampled at a point pushed around by two other fbm fields (Inigo Quilez's domain warp).
  function warp(x, y, strength = 1, octaves = 4) {
    const qx = fbm(x + 1.7, y + 9.2, octaves), qy = fbm(x + 8.3, y + 2.8, octaves);
    return fbm(x + strength * qx, y + strength * qy, octaves);
  }
  return { n2, fbm, warp };
}

// Film grain over what is drawn: a seeded tile of mono noise blended in with `overlay`.
export function grain(ctx, w, h, amount = 0.06, seed = "grain", size = 192) {
  const r = rng(seed), tile = canvas(size, size);
  const t = tile.getContext("2d"), img = t.createImageData(size, size);
  for (let i = 0; i < img.data.length; i += 4) {
    const v = Math.max(0, Math.min(255, 128 + r.gauss() * 46));
    img.data[i] = img.data[i + 1] = img.data[i + 2] = v; img.data[i + 3] = 255;
  }
  t.putImageData(img, 0, 0);
  ctx.save();
  ctx.globalCompositeOperation = "overlay";
  ctx.globalAlpha = amount;
  ctx.fillStyle = ctx.createPattern(tile, "repeat");
  ctx.fillRect(0, 0, w, h);
  ctx.restore();
}

// One shared WebGL canvas for every ground's shaders, so a page with many grounds holds one context.
// shader(fragmentSource, width, height, uniforms) draws a full-screen pass and returns the canvas:
// drawImage it at once, since the next call reuses it. Uniforms: a number is a float, an array of
// 2 to 4 numbers a vec; an array uniform is set element by element by name (u_t[0], u_t[1], ...).
// A canvas is a sampler2D. u_res (vec2, device pixels) is always set. Returns null without WebGL.
let gl = null, glCanvas = null;
const programs = new Map(), textures = [];
export function shader(frag, w, h, uniforms = {}) {
  if (!glCanvas) {
    glCanvas = canvas(1, 1);
    gl = glCanvas.getContext("webgl", { preserveDrawingBuffer: true, premultipliedAlpha: false, antialias: false });
    if (gl) {
      // dFdx, dFdy and fwidth, for a shader that writes `#extension GL_OES_standard_derivatives : enable`.
      gl.getExtension("OES_standard_derivatives");
      const buf = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, buf);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    }
  }
  if (!gl) return null;
  let prog = programs.get(frag);
  if (!prog) {
    const compile = (type, src) => {
      const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error("shader: " + gl.getShaderInfoLog(s));
      return s;
    };
    prog = gl.createProgram();
    gl.attachShader(prog, compile(gl.VERTEX_SHADER, "attribute vec2 p; void main(){ gl_Position = vec4(p, 0., 1.); }"));
    gl.attachShader(prog, compile(gl.FRAGMENT_SHADER, frag));
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) throw new Error("shader link: " + gl.getProgramInfoLog(prog));
    programs.set(frag, prog);
  }
  glCanvas.width = Math.max(1, Math.round(w)); glCanvas.height = Math.max(1, Math.round(h));
  gl.viewport(0, 0, glCanvas.width, glCanvas.height);
  gl.useProgram(prog);
  const loc = gl.getAttribLocation(prog, "p");
  gl.enableVertexAttribArray(loc);
  gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
  const all = { u_res: [glCanvas.width, glCanvas.height], ...uniforms };
  let unit = 0;
  for (const [name, v] of Object.entries(all)) {
    const u = gl.getUniformLocation(prog, name);
    if (u === null) continue;
    if (typeof v === "number") gl.uniform1f(u, v);
    else if (Array.isArray(v)) gl[`uniform${v.length}fv`](u, v);
    else {
      // A canvas is a texture, its top row at v = 0, linearly filtered and clamped at its edges.
      textures[unit] ??= gl.createTexture();
      gl.activeTexture(gl.TEXTURE0 + unit);
      gl.bindTexture(gl.TEXTURE_2D, textures[unit]);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, v);
      for (const [k, x] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, x);
      gl.uniform1i(u, unit++);
    }
  }
  gl.drawArrays(gl.TRIANGLES, 0, 3);
  return glCanvas;
}

// Hex colour helpers for painting: mix two colours, or give one an alpha.
export function rgb(hex) { const n = parseInt(hex.slice(1), 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255]; }
export function mix(a, b, t) { const A = rgb(a), B = rgb(b); return "#" + A.map((x, i) => Math.round(x + (B[i] - x) * t).toString(16).padStart(2, "0")).join(""); }
export function alpha(hex, a) { const [r, g, b] = rgb(hex); return `rgba(${r},${g},${b},${a})`; }

// A hex colour as OKLCH ([lightness 0-1, chroma, hue in degrees]), and back: the space to turn hues in,
// since equal steps there look equal. fromOklch lowers the chroma until the colour fits in sRGB.
const lin = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const gam = (c) => (c <= 0.0031308 ? 12.92 * c : 1.055 * c ** (1 / 2.4) - 0.055);
export function oklch(hex) {
  const [r, g, b] = rgb(hex).map((v) => lin(v / 255));
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, Math.hypot(A, B), ((Math.atan2(B, A) * 180) / Math.PI + 360) % 360];
}
export function fromOklch(L, C, h) {
  const rad = (h * Math.PI) / 180;
  for (let c = C; ; c = Math.max(0, c - 0.005)) {
    const a = c * Math.cos(rad), b = c * Math.sin(rad);
    const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3, m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3, s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
    const v = [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s];
    if (c === 0 || v.every((x) => x >= -1e-4 && x <= 1.0001)) return "#" + v.map((x) => Math.round(255 * gam(Math.min(1, Math.max(0, x)))).toString(16).padStart(2, "0")).join("");
  }
}

// An identity's place in its theme's range: its slot's, past the theme's slots round again.
export function placeOf(theme, slot) { return theme.slots[slot % theme.slots.length]; }

// The box the window's text covers, which the art keeps open (see the header): the column from the
// quiet box's top to the window's foot when each gutter is at least 9% of the width, otherwise the whole
// width from the quiet box's top to 76% of the height, leaving the foot to the subject.
export function textBox({ w, h, quiet, column: c }) {
  if (!c) return null;
  if (Math.min(c.x, w - c.x - c.w) >= 0.09 * w) return { x: c.x, y: quiet.y, w: c.w, h: h - quiet.y, wide: true };
  return { x: 0, y: quiet.y, w, h: Math.max(quiet.h, 0.76 * h - quiet.y), wide: false };
}

// A canvas off the page where there is one (in a worker, and any browser now), else on it.
export function canvas(w, h) {
  const c = typeof OffscreenCanvas === "function" ? new OffscreenCanvas(1, 1) : document.createElement("canvas");
  c.width = Math.max(1, Math.round(w)); c.height = Math.max(1, Math.round(h));
  return c;
}

// For a tile `size` wide: draw(dx, dy) once for each place a thing drawn at (x, y) shows when the
// tile repeats (dx, dy in -size, 0, size), so whatever crosses an edge comes back at the other.
export function around(size, draw) {
  for (const dy of [-size, 0, size]) for (const dx of [-size, 0, size]) draw(dx, dy);
}

// Any field f(x, y) made to repeat every `size` in x and y: f at the point and its wrapped copies,
// each weighted by how near the point is to that copy's side, so the edges meet. The middle of the
// tile loses a little of the field's contrast, which a wash or texture hides.
export function periodic(f, size) {
  return (x, y) => {
    const u = ((x % size) + size) % size / size, v = ((y % size) + size) % size / size, X = u * size, Y = v * size;
    return f(X, Y) * (1 - u) * (1 - v) + f(X - size, Y) * u * (1 - v) + f(X, Y - size) * (1 - u) * v + f(X - size, Y - size) * u * v;
  };
}

export const kit = { hash, rng, noise, grain, shader, rgb, mix, alpha, oklch, fromOklch, textBox, canvas, around, periodic };

// Where the first text lands in the window, which the art keeps calm: across the text's column, from
// 4% of the window's height down 60% of it (68% on a window taller than wide). A property of the
// window alone, never of what it shows, which scrolls over a painting that holds still: so a painting
// depends only on the task's identity and the window it is painted for, and is never painted again
// because the chat or a page changed.
export function quietOf({ w, h }, column) {
  return { x: column.x, y: h * 0.04, w: column.w, h: h * (h > w ? 0.68 : 0.6) };
}

// The veil: what lies under each block of text on the window's painting, so the text keeps its
// contrast on every pixel by construction while the painting shows at full strength everywhere else.
// `inks` are [colour, the contrast it must keep] pairs, the first the strongest. Under dark inks the
// painting is lightened to `colour`, the darkest colour from the paper toward the first ink on which
// every ink keeps its contrast: "lighten" takes each channel's larger value, so no pixel under the
// text is darker than that colour, and a pixel lighter already is left as it is. Under light inks (a
// dark page) it is darkened to the lightest such colour from the paper toward white, the same way.
// Either is idempotent, so veils that overlap don't compound. Returns { colour, blend }, as CSS values.
export function veilOf(paper, inks, tint = null) {
  const light = lum(inks[0][0]) > lum(paper);
  const ok = (c) => inks.every(([i, k]) => contrast(i, c) >= k);
  // Toward the inks from the paper, at the painting's own hue (`tint`, its mean colour where the text
  // runs) and a little of its colour, so a flattened patch reads as the painting's, not as grey.
  const [L0] = oklch(paper), [, C, h] = tint ? oklch(tint) : [0, 0, 0];
  let colour = paper;
  for (let L = L0; L >= 0 && L <= 1; L += light ? 0.004 : -0.004) {
    const c = tint ? fromOklch(L, Math.min(C, 0.05), h) : mix(paper, light ? "#ffffff" : inks[0][0], Math.abs(L - L0));
    if (!ok(c)) break;
    colour = c;
  }
  return { colour, blend: light ? "darken" : "lighten" };
}
// The window's veil over a painting whose mean colour where the text runs is `tint`, one for every
// block: the ink (body text) and the cover ink (titles) at 7:1, and what is quieter (the palette's
// body ink, which quiet text is set in on a painting) at 5:1, a step above the 4.5 floor since
// quiet lines carry an ask's fallback.
export function pageVeil(p, tint) {
  return veilOf(p.paper, [[p.ink, 7], [p.cover_ink, 7], [p.body, 5]], tint);
}
// A colour held to `k`:1 against `ground`: stepped darker (lighter against a dark ground) at its own
// hue and chroma, only as far as the bar asks, so it keeps its tone.
export function holdOn(colour, ground, k) {
  const darker = lum(ground) > lum(colour), [L0, C, h] = oklch(colour);
  for (let L = L0; L >= 0 && L <= 1; L += darker ? -0.004 : 0.004) {
    const c = fromOklch(L, C, h);
    if (contrast(c, ground) >= k) return c;
  }
  return darker ? "#000000" : "#ffffff";
}
// The tones the window marks with, held against its veil (`veil`, pageVeil's): each figure tone
// (a done or failed state, a figure's nodes) and Max's own (`yours`, the language's) at 3:1, as marks,
// and the accent, which sets links and the working state, at 4.5:1, as text. Every pixel under a
// block is at least as far from the inks as the veil's colour, so a tone that holds against it holds
// over the whole block. As CSS custom properties: { "fig-1": colour, ..., accent, yours }.
export function pageTones(p, veil, yours) {
  const out = { accent: holdOn(p.accent, veil.colour, 4.5), yours: holdOn(yours, veil.colour, 3) };
  p.figure.forEach((c, i) => (out[`fig-${i + 1}`] = holdOn(c, veil.colour, 3)));
  return out;
}
// On a painting the window's text is set one step stronger than on paper: its body in the ink, and what
// is quieter (muted and faint alike) in the body's ink, so the veil under it can stay as near the
// painting as the contrast allows. The muted ink itself can't stand on a veil: on bare paper it is
// under 4.5:1 in the light themes. As CSS custom properties.
export function paintedInks(p) {
  return { "--body": p.ink, "--muted": p.body, "--faint": p.body, "--cover-body": p.cover_ink };
}
// Code's colours (base.css `--code-*`, GitHub's light theme, read from `root`, the document's computed
// style), each held at 4.5:1 against the code box the theme's paper makes (card.css `.prose pre`, paper
// with 4% of the ink), at its own hue, so code keeps its colours on any theme, light or dark. As CSS
// custom properties.
const CODE = ["keyword", "title", "literal", "string", "builtin", "comment", "tag", "bullet"];
export function codeTones(p, root) {
  const box = mix(p.paper, p.ink, 0.04);
  return Object.fromEntries(CODE.map((k) => [`--code-${k}`, holdOn(root.getPropertyValue(`--code-${k}`).trim(), box, 4.5)]));
}
// How far the soft veil goes toward the veil's colour (0: the clamp alone).
const SOFT = 0.85;
// Everything the window sets for its blocks' veils over a painting (card.css reads it), so the face and
// theme-check draw the same thing: the veil at the painting's own hue where the text runs; where it
// starts and how far it fades (`--veil-l`, the column's distance from the window's left; `--veil-g`,
// the gutter it fades across, none under 48 px, where it runs off the window's edges instead); the
// marks' tones held against it; and the soft veil under it, a screen (or multiply) toward the same
// colour that lifts the painting's darks (or dims its lights) most of the way while keeping their
// texture. The soft veil shows only where it has something to keep: a block's place in the window as
// it scrolls (its view timeline, run by the compositor) sets its strength, from how much of the
// painting at that height the clamp would flatten, as keyframes named `name`. A property of the
// painting and the window, never of the page. `canvas` is painted at `dpr` device px per CSS px;
// `column` is in CSS px; `yours` is the language's tone for Max. Returns { vars, frames }.
export function veilStyle({ palette: p, canvas, dpr, column, yours, name }) {
  const tint = meanColour(canvas, { x: column.x * dpr, y: 0, w: column.w * dpr, h: canvas.height });
  const veil = pageVeil(p, tint), lighten = veil.blend === "lighten";
  const vars = {
    "--veil-l": `${column.x}px`, "--veil-g": `${column.x >= 48 ? column.x : 0}px`,
    "--veil": veil.colour, "--veil-blend": veil.blend,
    "--veil-soft": mix(lighten ? "#000000" : "#ffffff", veil.colour, SOFT), "--veil-soft-blend": lighten ? "screen" : "multiply",
    "--soft-frames": name,
  };
  for (const [k, c] of Object.entries(pageTones(p, veil, yours))) vars[`--${k}`] = c;
  const rows = beyond(canvas, veil.colour, veil.blend), n = rows.length, frames = [];
  for (let i = 0; i <= 20; i++) {
    const r = Math.round((1 - i / 20) * (n - 1)), near = rows.slice(Math.max(0, r - 2), r + 3);
    frames.push(`${i * 5}% { opacity: ${Math.min(1, 1.6 * Math.max(...near)).toFixed(2)} }`);
  }
  return { vars, frames: `@keyframes ${name} { ${frames.join(" ")} }` };
}
// A painting's mean colour inside a box (its own pixels), from a small copy.
export function meanColour(canvas, box) {
  const n = 16, c = document.createElement("canvas");
  c.width = c.height = n;
  const x = c.getContext("2d", { willReadFrequently: true });
  x.drawImage(canvas, box.x, box.y, box.w, box.h, 0, 0, n, n);
  const d = x.getImageData(0, 0, n, n).data, sum = [0, 0, 0];
  for (let i = 0; i < d.length; i += 4) for (let j = 0; j < 3; j++) sum[j] += lin(d[i + j] / 255);
  return "#" + sum.map((v) => Math.round(255 * gam(v / (n * n))).toString(16).padStart(2, "0")).join("");
}
// Row by row down a painting (or a `box` of it, in its own pixels), the share of each row a veil of
// `colour` with `blend` would flatten: darker than the colour under a lighten, lighter under a darken.
export function beyond(canvas, colour, blend, { rows = 24, cols = 32, box = { x: 0, y: 0, w: canvas.width, h: canvas.height } } = {}) {
  const c = document.createElement("canvas");
  c.width = cols; c.height = rows;
  const x = c.getContext("2d", { willReadFrequently: true });
  x.drawImage(canvas, box.x, box.y, box.w, box.h, 0, 0, cols, rows);
  const d = x.getImageData(0, 0, cols, rows).data, L = lum(colour), out = [];
  for (let r = 0; r < rows; r++) {
    let n = 0;
    for (let i = r * cols * 4; i < (r + 1) * cols * 4; i += 4) {
      const y = 0.2126 * lin(d[i] / 255) + 0.7152 * lin(d[i + 1] / 255) + 0.0722 * lin(d[i + 2] / 255);
      if (blend === "lighten" ? y < L * 0.92 : y > L * 1.1 + 0.005) n++;
    }
    out.push(n / cols);
  }
  return out;
}
// Relative luminance and WCAG contrast of hex colours.
function lum(hex) { return rgb(hex).map((v) => lin(v / 255)).reduce((s, c, i) => s + c * [0.2126, 0.7152, 0.0722][i], 0); }
export function contrast(a, b) { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); }

// Paint a theme's ground into a canvas sized to its element, at up to 2x device pixels, for a task's
// identity ({ slot, seed, root, line }, as `Identity` in crates/core/src/design.rs).
// size ({ w, h, dpr }) paints a canvas that is not on the page, at that size; column ({ x, w }) is
// the window's text column, none for a picture with no window.
// Returns how long the paint took, in ms.
export function paintInto(canvas, theme, who, quiet, size = null, column = null) {
  const { slot, seed, root = seed, line = [] } = who;
  const w = size?.w ?? canvas.clientWidth, h = size?.h ?? canvas.clientHeight, dpr = size?.dpr ?? Math.min(2, window.devicePixelRatio || 1);
  canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr);
  const ctx = canvas.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  quiet ??= { x: w * 0.25, y: h * 0.2, w: w * 0.5, h: h * 0.3 };
  const t0 = performance.now();
  const stream = (part) => rng(`${theme.name}:${seed}:${part}`);
  theme.paint(ctx, { w, h, dpr, seed, slot, at: placeOf(theme, slot), line, root, rng: rng(`${theme.name}:${seed}`), stream, noise: noise(`${theme.name}:${seed}`), quiet, column, veil: column ? pageVeil(theme.palette, theme.palette.paper) : null, kit });
  return performance.now() - t0;
}

// The side of a theme's map tile, in CSS px.
export const TILE = 512;

// Paint a theme's map tile into a canvas at dpr ({ dpr, paper }: paper the map's ground colour).
// Returns how long the paint took, in ms.
export function paintTile(canvas, theme, { dpr, paper }) {
  canvas.width = canvas.height = Math.round(TILE * dpr);
  const ctx = canvas.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  const t0 = performance.now(), at = `${theme.name}:tile`;
  theme.tile(ctx, { size: TILE, dpr, rng: rng(at), stream: (part) => rng(`${at}:${part}`), noise: noise(at), paper, kit });
  return performance.now() - t0;
}

// A theme by name (the themes are `THEMES` in crates/core/src/design.rs): theme-<name>.js's default export.
export async function load(name) { return (await import(`./theme-${name}.js`)).default; }

// Dress an element (the chat window's card) in a theme: its tokens as the language's CSS custom properties,
// and its display face, loaded from the face's files. Resolves once the face is ready, since a ground
// that letters (Harbour's soundings) paints in it.
export async function wear(el, theme) {
  const p = theme.palette, d = theme.display, s = el.style;
  for (const k of ["paper", "ink", "body", "muted", "line", "tint", "accent"]) s.setProperty(`--${k}`, p[k]);
  // What the chat around a page reads: its cards on the paper, its quietest text in the muted ink.
  s.setProperty("--white", p.paper);
  s.setProperty("--hover", `color-mix(in oklab, ${p.paper}, ${p.ink} 9%)`);
  s.setProperty("--faint", p.muted);
  p.figure.forEach((c, i) => s.setProperty(`--fig-${i + 1}`, c));
  const root = getComputedStyle(el.ownerDocument.documentElement);
  for (const [k, c] of Object.entries(codeTones(p, root))) s.setProperty(k, c);
  // The language's maroon and red (base.css), which the card sets text in (a failure, an error) and on
  // (an armed Done? or Send, in the paper's colour): each held at 4.5:1 against the paper at its own hue,
  // so both read on a dark paper. On a light paper they hold already and stay as they are.
  for (const k of ["--maroon", "--red"]) s.setProperty(k, holdOn(root.getPropertyValue(k).trim(), p.paper, 4.5));
  s.setProperty("--cover-ink", p.cover_ink);
  s.setProperty("--cover-body", p.cover_body);
  s.setProperty("--display", `"${d.family}", Georgia, serif`);
  s.setProperty("--display-bold", String(d.bold));
  s.setProperty("--display-var", d.axes ?? "normal");
  if (![...document.fonts].some((f) => f.family.replace(/"/g, "") === d.family)) {
    for (const file of d.files) document.fonts.add(new FontFace(d.family, `url(${new URL(`./${file}`, import.meta.url)})`, { weight: d.weights }));
  }
  // A face that fails to load leaves the fallback: the page never waits on it.
  await document.fonts.load(`${d.bold} 34px "${d.family}"`).catch(() => {});
}

// paintInto's time is the script's alone: the browser rasters the canvas, and runs shaders, later and
// off the page's thread. settle(canvas) waits for that by reading one pixel back, and returns how
// long it waited. Only for measuring: in a page it would block the thread the raster was spared.
export function settle(canvas) {
  const t0 = performance.now();
  canvas.getContext("2d").getImageData(0, 0, 1, 1);
  return performance.now() - t0;
}
