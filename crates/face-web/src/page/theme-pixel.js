// Pixel: a sunlit coast as a 16-colour adventure game of about 1990 drew it, the screen you stood on
// before you clicked anywhere: cliffs on either hand, a calm sea out to the horizon, clouds, and
// something to walk to (a lighthouse, a harbour town, a castle).
//
// Who each agent is: one of six screens, each a time of day with its own sixteen colours, as an
// Amiga or ST game gave each room its own palette: a blue morning with a lighthouse, a golden
// afternoon over a sandstone town with the sun low, an overcast northern headland with a castle, a
// rose dawn over fishing cottages with the sun on the horizon, a chalk-white noon town over a
// turquoise sea, and an emerald day after rain with a windmill. Which side the near cliff stands on,
// the clouds, islands, boats and gulls come from the agent's own streams.
//
// Technique: the picture is worked out as palette indices on a coarse grid of art pixels, each a
// whole number of device pixels (3 CSS px, 4 on a large window), and drawn up with smoothing off, so
// every pixel is one of the screen's sixteen colours and stays crisp at any dpr. Gradients (sky, sea,
// cloud, rock) step between neighbouring colours of a ramp through the period's ordered dither
// patterns (25, 50, 75%), in bands, as a pixel artist would set them by hand, never as noise.
//
// Where things go: the text column is open sky and sea in colours lighter than the veil, so text
// passes over the whole picture without flattening it; the dark things (cliffs, buildings, outlines)
// stand in the gutters of a wide window, and at the foot of a narrow one, either side of a bay.
//
// Chosen against: EGA's fixed sixteen (its magenta, brown and pure blue are garish behind text and
// give every agent the same colours); a night or dusk scene (Marama has the night, and Max found a
// night sky too much as a background); smooth Bayer dither everywhere, which reads as a filter, not
// as drawn.
//
// The tile is the paper of the same game's map screen: two tones, the map's paper and a faint cool
// grey, set in drifting patches of the ordered patterns. Each pattern cell is 4 CSS px of whole device
// pixels, drawn with smoothing off and offset half a cell so the tile's edge falls inside a cell: at
// 0.5x a cell is still 2 px and never averages to grey mush, at 2x it is 8 px with only a soft rim,
// and the repeat's seam is no different from the inside.

const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
// Each screen's sixteen colours, by role: outline, rock dark, mid and light, grass dark and light,
// roofs and bands, white, shade, the sky from its top to the horizon, the near and far sea, the sun.
const OUT = 0, RD = 1, RM = 2, RL = 3, GD = 4, GL = 5, RED = 6, WH = 7, SH = 8, S0 = 9, S1 = 10, S2 = 11, S3 = 12, SN = 13, SM = 14, SUN = 15;

// The six screens, in the order planned: each next as unlike those before as the set allows.
const SCENES = [
  { name: "morning", sun: "high", sky: "cumulus", near: "lighthouse", far: "headland", shape: 0.3,
    c: ["#1d2240", "#4b4459", "#7e7482", "#b8ab9b", "#2e5a3b", "#6f9a4b", "#b8443a", "#fbfaf3", "#cbd5e2", "#84aee0", "#a4c3ea", "#c5d9f0", "#e3ecf3", "#8dbbd6", "#b1d1e1", "#f5e6a6"] },
  { name: "golden", sun: "low", sky: "wisps", near: "town", far: "stacks", shape: 0.5,
    c: ["#2a1d2c", "#5c3934", "#975c43", "#d29a68", "#3d5230", "#8b9a49", "#7e2c2c", "#fff7e8", "#ecd4c0", "#a8c2d6", "#cdd3d0", "#ecdcc2", "#f8e7c8", "#a2b8c0", "#c9cec2", "#ffe7a2"] },
  { name: "overcast", sun: "none", sky: "deck", near: "castle", far: "stacks", shape: 0.35,
    c: ["#1b2426", "#3a4547", "#5e6a68", "#8f9a92", "#2d4a36", "#5d7e4e", "#7c3b35", "#f3f5f1", "#c3cbc9", "#a9b8bc", "#bfcacc", "#d3dbd9", "#e3e9e5", "#97b2aa", "#b7c9c1", "#e9ecd8"] },
  { name: "dawn", sun: "rising", sky: "wisps", near: "cottages", far: "beacon", shape: 0.55,
    c: ["#2a2042", "#4f3f60", "#7b6782", "#a99199", "#33484b", "#66806b", "#a2414f", "#fff5f1", "#e5ced7", "#b2b3dc", "#ccbfdc", "#e7cad5", "#f8dccf", "#ada6cb", "#cec3da", "#fff0c6"] },
  { name: "noon", sun: "high", sky: "puffs", near: "whitetown", far: "headland", shape: 0.4,
    c: ["#1d2a46", "#5a6a7b", "#9fa9b0", "#e7e6dd", "#386a3d", "#79a84f", "#c0513b", "#ffffff", "#c6dbe8", "#78ace8", "#98c2ee", "#bcd8f2", "#def0f6", "#5cc3c7", "#9adcd8", "#fff3be"] },
  { name: "emerald", sun: "high", sky: "towers", near: "windmill", far: "stacks", shape: 0.3,
    c: ["#142a2c", "#2e4a4b", "#4f7069", "#86a091", "#23503a", "#5a9051", "#a8413b", "#f8fcf7", "#c5dbd7", "#8cc3cf", "#aad3d8", "#c8e4e0", "#e2f0ea", "#7bbfaf", "#a7d5c7", "#f3efbf"] },
];

export default {
  name: "pixel",
  about: "A sunlit coast as 16-colour game art of about 1990: cliffs, sea and clouds in chunky pixels and ordered dither, each agent a different time of day.",
  display: { family: "Pixelify Sans", files: ["font-pixelify-sans.woff2"], weights: "400 700", bold: 600, axes: null },
  palette: {
    paper: "#f0f1ee", tint: "#f8f9f6", line: "#d8dcd9",
    // The lead's ink and the quiet text's set the veil, a shade lighter than the reading ink, so
    // the reading text keeps a margin over inline code's chip.
    ink: "#0e1117", body: "#2b313c", muted: "#686e78",
    accent: "#2456b0", figure: ["#2f7d4a", "#2a5cb8", "#b03a48", "#6b4fa0"], cover_ink: "#181b23", cover_body: "#2b313c",
  },
  slots: [0, 1 / 6, 2 / 6, 3 / 6, 4 / 6, 5 / 6],
  paint,
  tile,
};

// ---- The screen ------------------------------------------------------------------------------

function paint(ctx, { w, h, dpr, at, stream, noise, quiet, column, kit }) {
  const sc = SCENES[Math.round((at ?? 0) * SCENES.length) % SCENES.length];
  // The art pixel: whole device pixels, about 3 CSS px (4 on a large window), a 320-wide screen's.
  const P = Math.max(2, Math.round((w >= 1200 ? 4 : 3) * dpr)), k = P / dpr;
  const W = Math.ceil(Math.round(w * dpr) / P), H = Math.ceil(Math.round(h * dpr) / P);
  const q = quiet ?? { x: w * 0.25, y: h * 0.2, w: w * 0.5, h: h * 0.3 };
  const tb = kit.textBox({ w, h, quiet: q, column });
  const wide = !tb || tb.wide;
  // The open span in art px: the column on a wide window (the quiet box's on a thumbnail), else all.
  const ax = wide ? Math.ceil((tb ? tb.x : q.x) / k) : 0, bx = wide ? Math.floor((tb ? tb.x + tb.w : q.x + q.w) / k) : W;

  const px = new Uint8Array(W * H);
  const put = (x, y, i) => { if (x >= 0 && y >= 0 && x < W && y < H) px[y * W + x] = i; };
  const get = (x, y) => (x >= 0 && y >= 0 && x < W && y < H ? px[y * W + x] : -1);
  const dz = (x, y, f) => BAYER[(y & 3) * 4 + (x & 3)] < Math.round(Math.max(0, Math.min(1, f)) * 4) * 4;
  const ramp = (x, y, t, cs) => {
    if (cs.length < 2) return cs[0];
    // Each colour holds solid for half its step, and the patterns fill only the turn between.
    const p = Math.max(0, Math.min(1, t)) * (cs.length - 1), i = Math.min(cs.length - 2, Math.floor(p));
    return dz(x, y, (p - i - 0.25) * 2) ? cs[i + 1] : cs[i];
  };
  const isSea = (i) => i === SN || i === SM || i === S3 || i === S2;

  // The frame: which side the near cliff stands on, the horizon, the sun.
  const fr = stream("frame");
  const side = fr.chance(0.5) ? -1 : 1;
  const X = (s, d) => (s < 0 ? d : W - 1 - d);
  const hy = Math.round(H * (wide ? fr.range(0.42, 0.5) : fr.range(0.54, 0.6)));
  const gN = side < 0 ? ax : W - bx, gF = side < 0 ? W - bx : ax;
  const sunX = Math.round(wide ? (ax + bx) / 2 - side * (bx - ax) * 0.22 : W / 2 - side * W * 0.24);
  const lowSun = sc.sun === "low" || sc.sun === "rising";
  const sunDir = lowSun ? -side : fr.chance(0.5) ? 1 : -1;

  // Sky and sea, banded through the ordered patterns.
  for (let y = 0; y < hy; y++) {
    const t = (y / hy) ** 0.85;
    for (let x = 0; x < W; x++) px[y * W + x] = ramp(x, y, t, [S0, S1, S2, S3]);
  }
  for (let y = hy; y < H; y++) {
    const t = ((y - hy) / (H - hy)) ** 0.75;
    for (let x = 0; x < W; x++) px[y * W + x] = ramp(x, y, t, [SM, SN]);
  }

  // The sun, low or rising: a white disc in rings of its glow.
  const sr = Math.max(3, Math.round(Math.min(W, H) * 0.035));
  const sy = sc.sun === "low" ? hy - Math.round(H * 0.1) : hy + Math.round(sr * 0.3);
  if (lowSun) {
    for (let y = sy - sr - 7; y < Math.min(hy, sy + sr + 7); y++) for (let x = sunX - sr - 7; x <= sunX + sr + 7; x++) {
      const d = Math.hypot(x - sunX, y - sy);
      if (d <= sr) put(x, y, WH);
      else if (d <= sr + 1.3) put(x, y, SUN);
      else if (d <= sr + 3.6) { if (dz(x, y, 0.5)) put(x, y, SUN); }
      else if (d <= sr + 6.5 && dz(x, y, 0.25)) put(x, y, SUN);
    }
  }

  // Clouds: puffs on a flat base, lit from the sun's side, shaded toward the base.
  const cloud = (cx, base, cw, ch, r) => {
    const n = Math.max(2, Math.round(cw / (ch * 0.9))), puffs = [];
    for (let i = 0; i < n; i++) {
      const u = (i + 0.5) / n, pr = ch * (0.45 + 0.55 * Math.sin(Math.PI * u)) * r.range(0.8, 1.12);
      puffs.push([cx - cw / 2 + u * cw + r.range(-0.15, 0.15) * (cw / n), base - pr * 0.55, pr]);
    }
    const inside = (x, y) => y <= base && puffs.some(([px0, py0, pr]) => (x - px0) ** 2 + ((y - py0) * 1.2) ** 2 < pr * pr);
    for (let y = Math.floor(base - ch * 1.4); y <= base; y++) for (let x = Math.floor(cx - cw / 2 - ch); x <= cx + cw / 2 + ch; x++) {
      if (y < 0 || y >= hy || x < 0 || x >= W || !inside(x, y)) continue;
      const t = (y - (base - ch)) / ch - (0.35 * sunDir * (x - cx)) / (cw / 2);
      const rim = !inside(x - sunDir, y - 1);
      put(x, y, y === base ? SH : rim ? WH : ramp(x, y, t * 0.95 - 0.15, [WH, WH, SH]));
    }
  };
  const streak = (x0, y, len, i) => {
    for (let j = 0; j < len; j++) if ((j > 2 && j < len - 3) || (x0 + j + y) % 2 === 0) { if (y < hy) put(x0 + j, y, i); }
  };
  const cl = stream("clouds"), span = bx - ax, cx0 = (a, b) => Math.round(ax + span * cl.range(a, b));
  if (sc.sky === "cumulus" || sc.sky === "towers") {
    const big = sc.sky === "towers";
    for (let i = 0, n = cl.int(2, 3); i < n; i++) {
      const cw = span * cl.range(0.16, 0.28) * (big && i === 0 ? 1.4 : 1), ch = cw * (big && i === 0 ? cl.range(0.65, 0.8) : cl.range(0.3, 0.42));
      cloud(i === 0 && big ? Math.round((ax + bx) / 2 + side * span * 0.25) : cx0(0.1, 0.9), Math.round(hy * cl.range(0.45, 0.82)), cw, ch, cl);
    }
    cloud(cx0(0.3, 0.7), hy - 1, span * 0.55, Math.max(4, hy * 0.1), cl);
  } else if (sc.sky === "puffs") {
    for (let i = 0, n = cl.int(4, 6); i < n; i++) { const cw = span * cl.range(0.06, 0.13); cloud(cx0(0, 1), Math.round(hy * cl.range(0.2, 0.75)), cw, cw * 0.45, cl); }
  } else if (sc.sky === "deck") {
    for (let i = 0, n = Math.max(4, Math.round(W / 40)); i < n; i++) { const cw = W * cl.range(0.18, 0.32); cloud(Math.round(W * (i + cl.range(0, 1)) / n), Math.round(hy * cl.range(0.22, 0.42)), cw, cw * cl.range(0.22, 0.32), cl); }
    for (let i = 0; i < 6; i++) streak(cl.int(0, W), Math.round(hy * cl.range(0.5, 0.9)), cl.int(12, 40), cl.chance(0.5) ? WH : S3);
    cloud(cx0(0.2, 0.8), hy - 1, span * 0.4, Math.max(3, hy * 0.07), cl);
  } else {
    for (let i = 0, n = cl.int(6, 9); i < n; i++) streak(cl.int(-10, W), Math.round(hy * cl.range(0.12, 0.85)), cl.int(14, Math.max(20, span * 0.35)), cl.pick([WH, S3, SUN]));
    const cw = span * cl.range(0.14, 0.2);
    cloud(cx0(0.15, 0.85), Math.round(hy * cl.range(0.3, 0.55)), cw, cw * 0.3, cl);
  }

  // Islands far out on the horizon, in the far sea's colour.
  const isl = stream("islands");
  for (let i = 0, n = isl.int(1, 2); i < n; i++) {
    const cx = Math.round(ax + span * isl.range(0.1, 0.9)), hw = Math.round(span * isl.range(0.06, 0.14)), hh = isl.range(2, Math.max(3, H * 0.025));
    for (let x = cx - hw; x <= cx + hw; x++) {
      const u = (x - cx) / hw, ht = Math.round(hh * (1 - u * u) ** 0.6 + 0.9 * noise.n2(x * 0.25, 7 + i));
      for (let y = hy - ht; y < hy; y++) put(x, y, y === hy - ht && (x - cx) * sunDir > 0 ? S2 : SM);
    }
  }

  // Waves: short dashes a step lighter than the sea, longer toward the viewer; the sun's path.
  const wv = stream("waves");
  for (let y = hy + 2; y < H; y += 3) {
    const t = (y - hy) / (H - hy);
    for (let i = 0, n = Math.round(W * (0.012 + 0.035 * t)); i < n; i++) {
      const x = wv.int(0, W - 1), len = 1 + Math.floor(t * 5 * wv());
      for (let j = 0; j < len; j++) { const c = get(x + j, y); put(x + j, y, c === SN ? SM : c === SM ? S3 : c); }
    }
  }
  if (lowSun) {
    const gl = stream("glitter");
    for (let y = hy + 1; y < H; y++) {
      const t = (y - hy) / (H - hy), hw = sr * (0.7 + 2.6 * t), p = 0.3 * (1 - t) ** 2.5;
      for (let x = Math.round(sunX - hw); x <= sunX + hw; x++) if ((y - hy) % 2 === 1 && gl() < p) put(x, y, gl() < 0.5 ? WH : SUN);
    }
  }

  // A mass of land standing in the sea: per column its top row U and its waterline B.
  const empty = () => ({ U: new Int16Array(W).fill(32000), B: new Int16Array(W).fill(-1) });
  const cliff = (s, top, rise, crest, reach, base, shape, far, salt) => {
    const m = { ...empty(), far };
    for (let d = 0; d <= reach; d++) {
      const x = X(s, d);
      if (x < 0 || x >= W) continue;
      const u = d <= crest
        ? top - rise * (1 - d / Math.max(1, crest)) ** 1.6 + 0.7 * noise.n2(d * 0.3, salt)
        : top + (base - top) * ((d - crest) / Math.max(1, reach - crest)) ** shape + 1.6 * noise.n2(d * 0.35, salt + 4);
      m.U[x] = Math.round(Math.min(u, base)); m.B[x] = base + Math.round(1.3 * noise.n2(d * 0.3, salt + 8));
    }
    return m;
  };
  const stack = (cx, hw, top, base, far, salt) => {
    const m = { ...empty(), far };
    for (let x = cx - hw; x <= cx + hw; x++) {
      if (x < 0 || x >= W) continue;
      const u = Math.abs(x - cx) / hw;
      m.U[x] = Math.round(top + u ** 4 * (base - top) * 0.45 + 0.8 * noise.n2(x * 0.4, salt)); m.B[x] = base + Math.round(noise.n2(x * 0.5, salt + 3));
    }
    return m;
  };
  const has = (m, x) => x >= 0 && x < W && m.B[x] >= 0;
  const drawMass = (m) => {
    let y0 = 32000, y1 = -1;
    for (let x = 0; x < W; x++) if (m.B[x] >= 0) { y0 = Math.min(y0, m.U[x]); y1 = Math.max(y1, m.B[x]); }
    if (y1 < 0) return;
    y0 = Math.max(0, y0); y1 = Math.min(H - 1, y1);
    const lx = new Int16Array(H).fill(W), rx = new Int16Array(H).fill(-1);
    for (let x = 0; x < W; x++) if (m.B[x] >= 0) for (let y = Math.max(y0, m.U[x]); y <= Math.min(y1, m.B[x]); y++) { lx[y] = Math.min(lx[y], x); rx[y] = Math.max(rx[y], x); }
    const rock = m.far ? [RL, RL, RM, RM] : [RL, RM, RD, OUT], grass = m.far ? [GL, GL, GD] : [GL, GD];
    for (let x = 0; x < W; x++) {
      if (m.B[x] < 0) continue;
      let sl = 0;
      for (const n of [x - 1, x + 1]) if (has(m, n)) sl = Math.max(sl, Math.abs(m.U[n] - m.U[x])); else if (n >= 0 && n < W) sl = 9;
      const gd = m.far ? 1 + (noise.n2(x * 0.5, 31) > 0 ? 1 : 0) : 2 + Math.round(1.2 + noise.n2(x * 0.5, 31));
      for (let y = Math.max(0, m.U[x]); y <= Math.min(H - 1, m.B[x]); y++) {
        const below = y - m.U[x];
        let i;
        if (sl <= 1 && below < gd) i = below === 0 ? GL : ramp(x, y, below / gd + 0.25 * noise.n2(x * 0.7, y * 0.7), grass);
        else {
          const eL = lx[y] > 0 ? x - lx[y] : 99, eR = rx[y] < W - 1 ? rx[y] - x : 99, e = Math.min(eL, eR);
          const lit = (eR <= eL ? 1 : -1) === sunDir;
          const str = 0.6 * noise.n2(x * 0.5, y * 0.07 + 50) + 0.4 * noise.n2(x * 0.13 + 9, y * 0.3);
          let t = lit ? 0.08 + 0.045 * Math.min(e, 10) + 0.2 * str : 0.48 + 0.025 * Math.min(e, 8) + 0.18 * str;
          if (m.B[x] - y < 2) t += 0.2;
          if (sl <= 1 && below === gd) t += 0.3;
          i = e === 0 ? (lit ? RL : m.far ? RM : OUT) : ramp(x, y, t, rock);
        }
        px[y * W + x] = i;
      }
    }
    // Surf where it meets the sea.
    for (let x = 0; x < W; x++) {
      if (m.B[x] < hy) continue;
      const y = m.B[x] + 1;
      if (isSea(get(x, y)) && noise.n2(x * 0.6, 77) > -0.5) put(x, y, WH);
      if (isSea(get(x, y + 1)) && dz(x, y + 1, 0.5)) put(x, y + 1, WH);
    }
  };
  const groundAt = (m, xa, xb) => { let g = -1; for (let x = Math.min(xa, xb); x <= Math.max(xa, xb); x++) if (has(m, x)) g = Math.max(g, m.U[x]); return g; };
  // Whether the ground under a footprint is level enough to build on, not a cliff's face.
  const level = (m, x, hw) => { let lo = 32000, hi = -1; for (let j = x - hw; j <= x + hw; j++) if (has(m, j)) { lo = Math.min(lo, m.U[j]); hi = Math.max(hi, m.U[j]); } return hi >= 0 && hi - lo <= 2; };

  // Buildings, trees, boats and gulls, drawn pixel by pixel; the shaded side is away from the sun.
  const shaded = (dx, hw) => (dx * sunDir < 0 ? (Math.abs(dx) >= hw ? 2 : Math.abs(dx) >= hw - 1 ? 1 : 0) : 0);
  const lighthouse = (cx, gy, hgt, hw0) => {
    const bandH = Math.max(3, Math.round(hgt / 6));
    for (let j = 0; j < hgt; j++) {
      const y = gy - j, hw = j < hgt * 0.5 ? hw0 : Math.max(1, hw0 - 1), band = Math.floor(j / bandH) % 2 === 1;
      for (let dx = -hw - 1; dx <= hw + 1; dx++) {
        if (Math.abs(dx) === hw + 1) { put(cx + dx, y, OUT); continue; }
        const s = shaded(dx, hw);
        put(cx + dx, y, s === 2 || (s === 1 && dz(cx + dx, y, 0.5)) ? (band ? RD : SH) : band ? RED : WH);
      }
    }
    const top = gy - hgt, hw = Math.max(1, hw0 - 1);
    for (let dx = -hw - 2; dx <= hw + 2; dx++) put(cx + dx, top, OUT);
    for (let r = 1; r <= 3; r++) for (let dx = -hw; dx <= hw; dx++) put(cx + dx, top - r, Math.abs(dx) === hw ? OUT : SUN);
    for (let r = 0; r <= hw; r++) for (let dx = -hw - 1 + r; dx <= hw + 1 - r; dx++) put(cx + dx, top - 4 - r, Math.abs(dx) === hw + 1 - r ? OUT : RED);
    put(cx, top - 5 - hw, OUT);
    put(cx, gy, OUT); put(cx, gy - 1, OUT);
    if (hgt > 14) { put(cx, gy - Math.round(hgt * 0.45), OUT); put(cx, gy - Math.round(hgt * 0.75), OUT); }
  };
  // A house of ww x hh walls on ground row gy, centred at cx: gabled, or flat-roofed (`flat`).
  const house = (cx, gy, ww, hh, flat = false, roof = RED) => {
    const x0 = cx - (ww >> 1), x1 = x0 + ww - 1;
    for (let y = gy - hh + 1; y <= gy + 1; y++) for (let x = x0 - 1; x <= x1 + 1; x++) {
      if (x === x0 - 1 || x === x1 + 1) { put(x, y, OUT); continue; }
      const s = shaded(x - cx, ww >> 1);
      put(x, y, s === 2 ? SH : s === 1 && dz(x, y, 0.5) ? SH : WH);
    }
    if (ww >= 4) for (let x = x0 + 1; x < x1; x += 2) put(x, gy - hh + 2, OUT);
    put(cx, gy, OUT); if (hh > 3) put(cx, gy - 1, OUT);
    if (flat) { for (let x = x0 - 1; x <= x1 + 1; x++) put(x, gy - hh, OUT); return; }
    for (let r = 0; ; r++) {
      const a = x0 - 1 + r, b = x1 + 1 - r;
      if (a > b) break;
      for (let x = a; x <= b; x++) put(x, gy - hh - r, x === a || x === b || r === 0 ? OUT : roof);
    }
  };
  const tree = (cx, gy, r, tall = false) => {
    put(cx, gy, RD); put(cx, gy - 1, RD);
    const ry = tall ? r * 2.4 : r, cy = gy - 1 - ry;
    for (let y = Math.floor(cy - ry - 1); y <= cy + ry + 1; y++) for (let x = cx - r - 1; x <= cx + r + 1; x++) {
      const u = (x - cx) / (r + 0.5), v = (y - cy) / (ry + 0.5), d = u * u + v * v;
      if (d > 1) continue;
      const edge = d > 0.55 && (u * sunDir < -0.2 || v > 0.4);
      put(x, y, edge ? OUT : ramp(x, y, 0.45 + 0.4 * v - 0.45 * u * sunDir, [GL, GD]));
    }
  };
  const boat = (cx, wy, s) => {
    for (let dx = -s - 1; dx <= s + 1; dx++) put(cx + dx, wy - 1, Math.abs(dx) === s + 1 ? OUT : RED);
    for (let dx = -s; dx <= s; dx++) put(cx + dx, wy, OUT);
    const mh = 2 * s + 2;
    for (let j = 2; j <= mh + 1; j++) put(cx, wy - j, OUT);
    for (let j = 0; j < mh - 1; j++) for (let dx = 1; dx <= Math.ceil(((j + 1) * (s + 1)) / mh); dx++) put(cx + dx * sunDir, wy - 2 - mh + 1 + j, dx === 1 ? SH : WH);
    put(cx - s - 2, wy + 1, WH); put(cx + s + 2, wy + 1, WH);
  };
  const gull = (x, y, i) => { put(x - 2, y + 1, i); put(x - 1, y, i); put(x, y + 1, i); put(x + 1, y, i); put(x + 2, y + 1, i); };
  const castle = (cx, gy, ww) => {
    const hh = Math.max(5, Math.round(ww * 0.55)), x0 = cx - (ww >> 1), x1 = x0 + ww - 1;
    const block = (a, b, top) => {
      for (let y = top; y <= gy + 1; y++) for (let x = a - 1; x <= b + 1; x++) {
        if (x === a - 1 || x === b + 1) { put(x, y, OUT); continue; }
        const s = shaded(x - (a + b) / 2, (b - a) / 2);
        put(x, y, s === 2 ? RM : (y - top) % 3 === 2 && (x + Math.floor((y - top) / 3) * 2) % 4 === 0 ? RM : s === 1 && dz(x, y, 0.5) ? RM : RL);
      }
      for (let x = a - 1; x <= b + 1; x++) put(x, top - 1, (x - a) % 2 === 0 ? OUT : get(x, top - 1));
      for (let x = a - 1; x <= b + 1; x++) if ((x - a) % 2 === 0) put(x, top - 2, OUT);
    };
    const tw = Math.max(3, Math.round(ww * 0.28)), tx = sunDir > 0 ? x0 : x1 - tw + 1;
    block(x0, x1, gy - hh + 3);
    block(Math.round(cx - ww * 0.18), Math.round(cx + ww * 0.12), gy - hh);
    block(tx, tx + tw - 1, gy - hh - 4);
    for (const x of [Math.round(cx - ww * 0.05), tx + (tw >> 1)]) { put(x, gy - hh + 2, OUT); put(x, gy - hh + 3, OUT); }
    const fx = tx + (tw >> 1);
    for (let j = 3; j <= 6; j++) put(fx, gy - hh - 4 - j, OUT);
    for (let j = 0; j < 2; j++) for (let dx = 1; dx <= 3; dx++) put(fx - dx * sunDir, gy - hh - 10 + j, RED);
  };
  const windmill = (cx, gy, hgt) => {
    for (let j = 0; j < hgt; j++) {
      const y = gy - j, hw = j < hgt * 0.4 ? 2 : 1;
      for (let dx = -hw - 1; dx <= hw + 1; dx++) {
        const s = shaded(dx, hw);
        put(cx + dx, y, Math.abs(dx) === hw + 1 ? OUT : s === 2 ? SH : WH);
      }
    }
    put(cx, gy, OUT); put(cx, gy - 1, OUT);
    const hy0 = gy - hgt;
    for (let dx = -2; dx <= 2; dx++) put(cx + dx, hy0, OUT);
    for (let dx = -1; dx <= 1; dx++) put(cx + dx, hy0 - 1, RD);
    const L = Math.round(hgt * 0.75);
    for (const [sx, sy] of [[1, 1], [1, -1], [-1, 1], [-1, -1]]) for (let i = 1; i <= L; i++) {
      put(cx + i * sx, hy0 - 1 + i * sy, OUT);
      if (i >= 3 && i % 2 === 1) put(cx + i * sx + (sy > 0 ? -sx : sx), hy0 - 1 + i * sy, SH);
    }
  };

  // The far side: a low headland, sea stacks before it, or a beacon on it.
  const sh = stream("shore");
  const farM = wide
    ? cliff(-side, hy - Math.max(2, Math.round(H * 0.04)), 2, Math.round(gF * 0.35), Math.round(gF * 0.85), hy + Math.round((H - hy) * 0.3), 0.7, true, 21)
    : cliff(-side, Math.round(H * 0.8), 2, Math.round(W * 0.1), Math.round(W * 0.3), Math.round(H * 0.9), 0.6, true, 21);
  drawMass(farM);
  const fx = (d) => X(-side, d);
  if (sc.far === "beacon") {
    const x = fx(Math.round((wide ? gF : W) * 0.12)), gy = groundAt(farM, x - 1, x + 1) - 1;
    if (gy > 0) lighthouse(x, gy, wide ? 9 : 8, 1);
  } else if (sc.far === "headland") {
    for (let i = 0; i < 2; i++) { const x = fx(Math.round((wide ? gF : W) * sh.range(0.05, 0.22))), gy = groundAt(farM, x, x) - 1; if (gy > 0) tree(x, gy, 1); }
  } else {
    const stacks = wide
      ? [[0.25, 0.2, 0.5, 0.78], [0.6, 0.13, 0.35, 0.66]]
      : [[0.36, 0.035, 0.775, 0.94], [0.47, 0.022, 0.86, 0.93]];
    stacks.forEach(([d, hwf, tf, bf], i) => {
      const hw = Math.max(2, Math.round((wide ? gF : W) * hwf));
      const top = wide ? hy + Math.round((H - hy) * (tf - 0.32)) : Math.round(H * tf), base = wide ? hy + Math.round((H - hy) * bf) : Math.round(H * bf);
      drawMass(stack(fx(Math.round((wide ? gF : W) * d)), hw, top, base, false, 40 + i * 7));
    });
  }

  // Boats out on the open sea.
  const bt = stream("boats");
  for (let i = 0, n = wide ? bt.int(1, 2) : 1; i < n; i++) {
    const t = bt.range(0.12, wide ? 0.45 : 0.35), wy = Math.round(hy + 4 + (H - hy) * t);
    boat(Math.round(wide ? ax + span * bt.range(0.15, 0.85) : W * (0.5 + side * bt.range(-0.05, 0.12))), wy, 1 + Math.round(t * 3));
  }

  // The near side: a cliff with what stands on it.
  const top = wide ? Math.round(H * fr.range(0.29, 0.36)) : Math.round(H * 0.735);
  const crest = wide ? Math.max(5, Math.round(gN * 0.52)) : Math.round(W * 0.2);
  const reach = wide ? Math.round(gN * 0.9) : Math.round(W * 0.46);
  const base = Math.round(H * (wide ? 0.91 : 0.95));
  const nearM = cliff(side, top, wide ? Math.max(2, Math.round(H * 0.025)) : 3, crest, reach, base, sc.shape, false, 11);
  drawMass(nearM);
  const nx = (d) => X(side, d), on = (x, hw) => groundAt(nearM, x - hw, x + hw);
  const room = crest;
  if (sc.near === "lighthouse") {
    const cd = Math.max(4, Math.min(room - 3, Math.round(room * 0.5))), x = nx(cd);
    lighthouse(x, on(x, 3) - 1, Math.max(16, Math.min(30, Math.round(H * (wide ? 0.1 : 0.11)))), 3);
    if (room >= 16) { const hx = nx(cd - 7); house(hx, on(hx, 3) - 1, 5, 3); }
    const tx = nx(Math.max(1, cd - (room >= 16 ? 12 : 4))); tree(tx, on(tx, 1) - 1, 2);
  } else if (sc.near === "town") {
    let d = Math.max(3, Math.round(room * 0.12));
    const church = nx(d + 1);
    for (let j = 0; j < 10; j++) put(church, on(church, 2) - 1 - j, j > 6 ? RED : WH);
    house(church, on(church, 2) - 1, 3, 7);
    for (let j = 0; j < 4; j++) put(church, on(church, 2) - 9 - j, j < 3 ? RED : OUT);
    d += 6;
    while (d < reach * 0.75) {
      const ww = sh.int(4, 6), x = nx(d), g = on(x, ww >> 1);
      if (g < 0 || nearM.B[x] - g < 6) break;
      if (!level(nearM, x, ww >> 1)) { d += 2; continue; }
      house(x, g - 1, ww, sh.int(3, 4), false, sh.chance(0.7) ? RED : RD);
      d += ww + sh.int(1, 3);
    }
  } else if (sc.near === "castle") {
    const ww = Math.max(9, Math.min(room - 2, 17)), x = nx(Math.max((ww >> 1) + 2, Math.round(room * 0.5)));
    castle(x, on(x, ww >> 1) - 1, ww);
  } else if (sc.near === "cottages") {
    let d = Math.max(3, Math.round(room * 0.2));
    for (let i = 0; i < (room >= 16 ? 3 : 2); i++) { const ww = sh.int(4, 5), x = nx(d); house(x, on(x, ww >> 1) - 1, ww, 3, false, i % 2 ? RD : RED); d += ww + 2; }
    const tx = nx(Math.min(room - 1, d)); tree(tx, on(tx, 1) - 1, 2);
    const by = Math.min(H - 3, base + 4), bx0 = nx(reach + 4);
    if (bx0 >= 0 && bx0 < W) boat(bx0, by, 1);
  } else if (sc.near === "whitetown") {
    let d = Math.max(2, Math.round(room * 0.08));
    const xs = [];
    while (d < room + (reach - room) * 0.2) { const ww = sh.int(4, 7); xs.push([nx(d + (ww >> 1)), ww]); d += ww + 1; }
    xs.forEach(([x, ww], i) => {
      if (!level(nearM, x, ww >> 1)) return;
      const g = on(x, ww >> 1) - 1, hh = sh.int(3, 5);
      house(x, g, ww, hh, true);
      if (i === 0) for (let r = 0; r < 3; r++) for (let dx = -2 + r; dx <= 2 - r; dx++) put(x + dx, g - hh - 1 - r, Math.abs(dx) === 2 - r ? OUT : S0);
      if (i % 2 === 1 && ww >= 6) house(x + sh.int(-1, 1), g - hh - 1, ww - 2, 3, true);
    });
    const tx = nx(Math.max(1, Math.round(room * 0.02))); tree(tx, on(tx, 1) - 1, 1, true);
  } else {
    const cd = Math.max(4, Math.min(room - 3, Math.round(room * 0.45))), x = nx(cd);
    windmill(x, on(x, 2) - 1, Math.max(10, Math.min(18, Math.round(H * 0.06))));
    if (room >= 14) { const hx = nx(Math.min(room - 2, cd + 6)); house(hx, on(hx, 2) - 1, 4, 3); }
    const tx = nx(Math.max(1, cd - 5)); tree(tx, on(tx, 1) - 1, 2);
  }

  // Gulls over the near cliff.
  const gs = stream("gulls");
  for (let i = 0, n = gs.int(sc.sky === "deck" ? 1 : 2, 4); i < n; i++) {
    const gx = wide ? nx(gs.int(2, Math.max(3, gN - 4))) : nx(gs.int(4, Math.round(W * 0.4)));
    const gy = wide ? Math.round(top - H * gs.range(0.04, 0.14)) : Math.round(H * gs.range(0.62, 0.71));
    gull(gx, gy, gs.chance(0.6) ? OUT : RM);
  }

  // The screen, drawn up with smoothing off: each art pixel P x P device pixels.
  const small = kit.canvas(W, H), sx = small.getContext("2d"), img = sx.createImageData(W, H), pal = sc.c.map(kit.rgb);
  for (let i = 0; i < W * H; i++) { const c = pal[px[i]]; img.data[4 * i] = c[0]; img.data[4 * i + 1] = c[1]; img.data[4 * i + 2] = c[2]; img.data[4 * i + 3] = 255; }
  sx.putImageData(img, 0, 0);
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(small, 0, 0, W * P, H * P);
  ctx.restore();
}

// ---- The map tile ----------------------------------------------------------------------------

function tile(ctx, { size, stream, noise, paper, kit }) {
  // Cells of 4 CSS px, each the paper or a faint cool grey, in drifting patches of the ordered
  // patterns (1, 2, 4 and 8 of 16) and a few lone specks.
  const C = 4, n = Math.round(size / C), N = ctx.canvas.width;
  const field = kit.periodic((x, y) => noise.fbm(x * 0.035, y * 0.035, 3) + 0.15 * noise.n2(x * 0.2 + 40, y * 0.2), n);
  const base = kit.rgb(paper), grey = kit.rgb(kit.mix(paper, "#4e5a6a", 0.055)), sp = stream("specks");
  const small = kit.canvas(n, n), sx = small.getContext("2d"), img = sx.createImageData(n, n);
  for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
    const v = field(x, y), level = v > 0.34 ? 8 : v > 0.24 ? 4 : v > 0.15 ? 2 : v > 0.07 ? 1 : 0;
    const on = BAYER[(y & 3) * 4 + (x & 3)] < level || sp() < 0.004, c = on ? grey : base, i = 4 * (y * n + x);
    img.data[i] = c[0]; img.data[i + 1] = c[1]; img.data[i + 2] = c[2]; img.data[i + 3] = 255;
  }
  sx.putImageData(img, 0, 0);
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.imageSmoothingEnabled = false;
  const off = Math.round(N / n / 2);
  for (const dy of [-off, N - off]) for (const dx of [-off, N - off]) ctx.drawImage(small, dx, dy, N, N);
  ctx.restore();
}
