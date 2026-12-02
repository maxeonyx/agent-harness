// Bauhaus: a modernist poster, as the Bauhaus and the Swiss printed them from 1923 to about 1960.
//
// What it depicts. Nothing but form: discs, rings, half and quarter discs, bars, a triangle, a
// hairline, laid on an implied grid in flat red, yellow, blue and black on off-white paper, with most
// of the sheet left bare. Each composition is asymmetric and balanced: one heavy figure, a lighter
// counterweight across the page from it, and one long bar or line that ties the figure to the page's
// edge and runs off it, as the posters of Joost Schmidt, Herbert Bayer and Max Bill do.
//
// Where it sits. The figures stand on the window's edges and grow inward, toward the text, never
// into it: on a window with gutters (a desktop chat card and wider), the heavy figure in one gutter
// and its counterweight in the other, at the opposite height; on a narrow one (a phone) both at the
// foot, side by side, running off its edges. One composition fits every window: it is drawn in a frame
// whose one axis runs along the edge and whose other points inward, scaled so its inward reach meets
// the free space, so the same agent reads the same on a phone and a desktop. The text's box is the
// bare sheet.
//
// Who each agent is. The agent's place `at` picks its composition and with it its leading colour:
// slot 0 a red sun crossed by a black horizon bar; then blue arches standing on the edge; a yellow
// disc cut by black and red diagonals; black concentric arcs, each broken at its own angle, round a red
// half disc; a red and blue pinwheel of quarter discs; Kandinsky's yellow triangle, red square and blue
// disc on one line. The seed sets the rest, each part from its own stream: which gutter or end holds
// the heavy figure, which way it faces, where along the edge each figure stands, and small shifts in
// size and accent.
//
// Technique. Flat ink, as a lithograph lays it: each shape a crisp vector edge in one solid colour,
// opaque over the one under it, drawn on its own layer; the ink is then given a faint unevenness, a
// slow mottle a few percent toward the paper, so it reads as printed rather than filled; and the
// paper a fine tooth. Hairlines are grey. No gradient, no shadow, no blur.
//
// The map's tile is the same sheet seen from far off: a few clusters of small marks in grey and a
// greyed blue (a ring with a dot in it, a short bar, a half disc against a bar, a run of dots), a
// few very pale discs and bars printed as faint planes, and the paper's tooth. No grid: the grid is
// only implied by the marks' right angles. No red or yellow, whose greys pass through orange.
//
// What it keeps clear of: misregistered overprints and grain, which make a risograph of it (Riso
// was turned down); a grid ruled across the sheet (Ledger's fault); and letters, which a poster would
// have but would here be read as text. Specks of bare paper in the ink read as dust at full size, so
// the ink is only mottled. Figures scaled down to fit a desktop card's narrow gutter read as stickers,
// so they sink past the edge instead. A long bar or rule beside the column read as the window's
// border or a scrollbar, so in a gutter every bar is short; on a phone's foot a rule across the
// whole width read as a table's, so the one that stands highest is short there too. Text over the
// black at a phone's foot read 6.95:1, since the veil holds the palest ink it serves at exactly 7:1
// and lets a trace of the painting through: so reading text is a shade blacker than the lead, and
// the hairlines are grey.

const TAU = Math.PI * 2, PI = Math.PI;

// The four inks, as the posters printed them: a red short of vermilion, a clean cadmium yellow, a
// cobalt blue and a warm black; and the grey the hairlines are drawn in, as Swiss posters rule theirs,
// light enough that the veil under text never has to lift it.
const INK = { R: "#c8281f", Y: "#f3c814", B: "#1f4f9f", K: "#1c1b19", G: "#a29f97" };
const PAPER = "#f5f2ea";

export default {
  name: "bauhaus",
  about: "A modernist poster: discs, bars and arcs in flat red, yellow, blue and black on off-white paper, composed in the margins.",
  display: { family: "Jost", files: ["font-jost.woff2"], weights: "100 900", bold: 600, axes: null },
  palette: {
    paper: PAPER, tint: "#fbf9f4", line: "#e1ddd2",
    // Reading text a shade blacker than the lead, so the veil (held at exactly the bar for the
    // palest of the inks it serves, here the lead's) leaves the chat's text a margin over the
    // darkest ink under it.
    ink: "#151413", body: "#33312d", muted: "#79756c",
    accent: "#1f4a94", figure: ["#b8271f", "#1f4f9c", "#7a6a0c", "#45433e"], cover_ink: "#1a1918", cover_body: "#33312d",
  },
  // The six compositions, in the order planned: each next as unlike those before as the set allows.
  slots: [0, 1 / 6, 2 / 6, 3 / 6, 4 / 6, 5 / 6],
  paint,
  tile,
};

// ---- The compositions -----------------------------------------------------------------------
//
// Each is drawn in units of the grid's module, in a frame standing on the window's edge: x runs
// along the edge (0 the figure's middle), y inward from it (0 the edge). The heavy figure (`primary`)
// reaches REACH inward, its counterweight (`secondary`) SHORT. Where the free space is shallower than
// a figure (a desktop card's gutter), the figure sinks past the edge rather than shrinking, as a
// poster's forms bleed off the sheet: so its low parts, the bars along the edge among them, are cut,
// and what shows is its large forms and the accents above them. Bars run far along the edge only on
// the foot (`foot`), where they read as a horizon; in a gutter they would read as its border. `r` is
// the agent's stream for small shifts, `hair` a hairline's width in units.

const REACH = 2.4, SHORT = 1.6;

const KINDS = [
  { // A red sun behind a black horizon bar, a post with a yellow moon by it; a yellow half disc rising.
    primary(p, r, hair, foot) {
      const R = 1.1 * jitter(r, 0.1), hy = r.range(0.36, 0.56);
      p.disc(0, 1.16, R, "R");
      p.rect(foot ? -13 : -2.6, hy, 0.8, hy + 0.2, "K");
      p.bar(1.78, -0.2, 1.78, 2.28, hair, "G");
      p.disc(1.78, 2.28, 0.075, "K");
      p.disc(1.16, 2.06, 0.25, r.chance(0.7) ? "Y" : "B");
    },
    secondary(p, r) {
      p.wedge(0, 0, 0.85 * jitter(r, 0.1), 0, PI, "Y");
      p.rect(0.98, 0, 1.43, 0.45, "B");
      p.disc(-0.62, 1.38, 0.1, "K");
    },
  },
  { // Blue arches standing on the edge, a red doorway in the great one, a black lintel over them.
    primary(p, r, hair, foot) {
      p.ring(0, 0, 1.22, 0.76, "B", 0, PI);
      p.wedge(0, 0, 0.46, 0, PI, "R");
      p.wedge(2.25, 0, 0.62 * jitter(r, 0.12), 0, PI, "B");
      p.bar(-1.9, 2.02, foot ? 4.2 : 1.6, 2.02, hair, "G");
      p.rect(-1.9, 2.02, -0.7, 2.18, "K");
      p.disc(2.25, 1.32, 0.2, r.chance(0.6) ? "Y" : "K");
    },
    secondary(p, r) {
      p.rect(-0.11, 0, 0.11, 1.45, "K");
      p.disc(0.66, 1.2, 0.28, "B");
      p.rect(-0.72, 0, -0.42, 0.3, r.chance(0.6) ? "R" : "Y");
    },
  },
  { // A yellow disc cut by a black and a red diagonal, a black dot, a hairline running off.
    primary(p, r, hair, foot) {
      p.disc(0, 1.2, 1.08 * jitter(r, 0.08), "Y");
      const t = r.range(-0.15, 0.15);
      p.bar(-1.6 + t, -0.3, 1.25 + t, 2.5, 0.2, "K");
      p.bar(-0.82 + t, -0.3, 2.03 + t, 2.5, 0.09, "R");
      p.disc(-1.12, 1.92, 0.14, "K");
      p.bar(0.4, 0.24, foot ? 13 : 3, 0.24, hair, "G");
    },
    secondary(p, r) {
      p.wedge(0, 0, 0.95 * jitter(r, 0.1), 0, PI / 2, "Y");
      p.bar(-0.45, 0.15, 1.2, 1.5, 0.07, "K");
      p.disc(1.5, 0.42, 0.16, "B");
    },
  },
  { // Black arcs round a red one and a black half disc on the edge, each broken at its own angle.
    primary(p, r, hair, foot) {
      const arcs = [[2.12, 0.14, 0.08, 0.62, "K"], [1.72, 0.2, 0, 1, "K"], [1.32, 0.12, 0.3, 1, "K"], [0.96, 0.22, 0, 0.74, "R"]];
      for (const [R, t, a0, a1, k] of arcs) {
        const s = r.range(-0.05, 0.05);
        p.ring(0, 0, R, t, k, PI * Math.max(0, a0 + s), PI * Math.min(1, a1 + s));
      }
      p.wedge(0, 0, 0.5, 0, PI, "K");
      p.rect(2.45, 0, foot ? 13 : 3.2, 0.13, "R");
    },
    secondary(p, r) {
      p.ring(0, 1.0, 0.5, 0.1, "K");
      p.disc(0, 1.0, 0.16, "R");
      p.rect(-0.7, 0, 0.7, 0.12, r.chance(0.5) ? "K" : "B");
    },
  },
  { // A pinwheel of quarter discs: red and blue round a shared middle, black and yellow fans outside.
    primary(p, r, hair, foot) {
      const c = 0.72, b = 0.5, mid = [0, b + c];
      const [m0, m1] = r.chance(0.5) ? ["R", "B"] : ["B", "R"];
      // The four middle cells turn on the corner they share, so their quarters make one disc.
      p.wedge(...mid, c, PI, 1.5 * PI, m0);
      p.wedge(...mid, c, 1.5 * PI, 2 * PI, m1);
      p.wedge(...mid, c, 0, 0.5 * PI, m0);
      p.wedge(...mid, c, 0.5 * PI, PI, m1);
      // The outer cells turn on their far corners, fanning back toward the middle; one is left bare.
      const outer = [[-2 * c, b, 0, 0.5 * PI], [-2 * c, b + 2 * c, 1.5 * PI, 2 * PI], [2 * c, b, 0.5 * PI, PI], [2 * c, b + 2 * c, PI, 1.5 * PI]];
      const bare = r.int(0, 3), inks = r.chance(0.5) ? ["K", "Y", m1, "K"] : ["Y", "K", "K", m0];
      outer.forEach(([x, y, a0, a1], i) => { if (i !== bare) p.wedge(x, y, c, a0, a1, inks[i]); });
      p.rect(foot ? -13 : -2.6, 0, -2 * c - 0.18, 0.14, "K");
      p.disc(0, b + 2 * c + 0.32, 0.12, "K");
    },
    secondary(p, r) {
      p.wedge(0, 0, 0.75, 0, PI, r.chance(0.5) ? "R" : "B");
      p.wedge(0.75, 0, 0.75, PI / 2, PI, "K");
      p.disc(-0.95, 1.3, 0.12, "Y");
    },
  },
  { // Kandinsky's triad on one line: a yellow triangle, a red square, a blue disc, descending.
    primary(p, r, hair, foot) {
      const b = 0.84, k = jitter(r, 0.06);
      p.bar(-2.7, b, foot ? 13 : 2.1, b, hair, "G");
      p.poly([[-2.35, b], [-0.75, b], [-1.55, b + 1.45 * k]], "Y");
      p.rect(-0.45, b, 0.45, b + 0.75 * k, "R");
      p.disc(1.2, b + 0.36, 0.36, "B");
      p.disc(2.1, 2.12, 0.09, "K");
    },
    secondary(p, r, hair) {
      p.bar(0, -0.2, 0, 1.3, hair, "G");
      p.disc(0, 1.3, 0.26, r.chance(0.5) ? "B" : "R");
      p.poly([[0.35, 0], [1.0, 0], [0.675, 0.56]], "K");
    },
  },
];

// A factor near 1, `a` wide.
function jitter(r, a) { return 1 + (r() - 0.5) * a; }

// Drawing in a figure's frame (the context carries it), in the four inks.
function pen(c) {
  const fill = (k) => { c.fillStyle = INK[k]; c.fill(); };
  return {
    disc(x, y, r, k) { c.beginPath(); c.arc(x, y, r, 0, TAU); fill(k); },
    // A ring `t` thick, or the arc of one from a0 to a1 (0 along the edge, a quarter turn inward).
    ring(x, y, r, t, k, a0 = 0, a1 = TAU) { c.beginPath(); c.arc(x, y, r + t / 2, a0, a1); c.arc(x, y, r - t / 2, a1, a0, true); c.closePath(); fill(k); },
    // A disc's slice from a0 to a1: a half disc, a quarter.
    wedge(x, y, r, a0, a1, k) { c.beginPath(); c.moveTo(x, y); c.arc(x, y, r, a0, a1); c.closePath(); fill(k); },
    rect(x0, y0, x1, y1, k) { c.beginPath(); c.rect(x0, y0, x1 - x0, y1 - y0); fill(k); },
    bar(x0, y0, x1, y1, t, k) {
      const l = Math.hypot(x1 - x0, y1 - y0), nx = (-(y1 - y0) / l) * t / 2, ny = ((x1 - x0) / l) * t / 2;
      c.beginPath(); c.moveTo(x0 + nx, y0 + ny); c.lineTo(x1 + nx, y1 + ny); c.lineTo(x1 - nx, y1 - ny); c.lineTo(x0 - nx, y0 - ny); c.closePath(); fill(k);
    },
    poly(pts, k) { c.beginPath(); pts.forEach(([x, y], i) => (i ? c.lineTo(x, y) : c.moveTo(x, y))); c.closePath(); fill(k); },
  };
}

// ---- The painting ---------------------------------------------------------------------------

function paint(ctx, { w, h, dpr, at, stream, noise, quiet, column, kit }) {
  const kind = KINDS[Math.floor((at ?? 0) * KINDS.length + 1e-6) % KINDS.length];
  const free = freeSpace(w, h, quiet, column, kit);
  // The module: the figures' inward reach fills the free depth, held to the window's size so a wide
  // gutter doesn't make them huge, and on the foot to the width, so both figures fit across it.
  const A = free.depth - Math.max(6, 0.08 * free.depth);
  const g = Math.max(4, free.wide ? Math.min(A / SHORT, 0.075 * Math.sqrt(w * h)) : Math.min(A / REACH, 0.1 * Math.sqrt(w * h), w / 7.4));
  const hair = Math.max(1.25, 0.03 * g) / g, D = A / g;

  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, w, h);

  // The ink, on its own layer at the canvas's own pixels.
  const W = ctx.canvas.width, H = ctx.canvas.height, layer = kit.canvas(W, H), lc = layer.getContext("2d");
  const r = stream("composition"), snap = (u) => Math.round(u / (g / 2)) * (g / 2);
  const groups = [];
  if (free.wide) {
    const [a, b] = r.chance(0.5) ? ["left", "right"] : ["right", "left"], high = r.chance(0.5);
    groups.push({ side: a, u: snap(h * (high ? r.range(0.22, 0.34) : r.range(0.6, 0.72))), draw: kind.primary, reach: REACH });
    groups.push({ side: b, u: snap(h * (high ? r.range(0.64, 0.8) : r.range(0.2, 0.32))), draw: kind.secondary, reach: SHORT });
  } else {
    const left = r.chance(0.5), m = (f) => (left ? f : 1 - f);
    groups.push({ side: "foot", u: snap(w * m(r.range(0.28, 0.36))), draw: kind.primary, reach: REACH });
    groups.push({ side: "foot", u: snap(w * m(r.range(0.8, 0.88))), draw: kind.secondary, reach: SHORT });
  }
  const limit = A + 0.5 * (free.depth - A);
  for (const grp of groups) {
    const flip = r.chance(0.5) ? 1 : -1, part = stream(`figure:${grp.side}`);
    lc.save();
    lc.setTransform(dpr, 0, 0, dpr, 0, 0);
    lc.beginPath();
    if (grp.side === "left") lc.rect(-1, -1, limit + 1, h + 2);
    else if (grp.side === "right") lc.rect(w - limit, -1, limit + 1, h + 2);
    else lc.rect(-1, h - limit, w + 2, limit + 1);
    lc.clip();
    const k = dpr * g, f = flip * k;
    if (grp.side === "left") lc.setTransform(0, f, k, 0, 0, dpr * grp.u);
    else if (grp.side === "right") lc.setTransform(0, f, -k, 0, dpr * w, dpr * grp.u);
    else lc.setTransform(f, 0, 0, -k, dpr * grp.u, dpr * h);
    lc.translate(0, Math.min(0, D - grp.reach));
    grp.draw(pen(lc), part, hair, !free.wide);
    lc.restore();
  }
  printed(lc, W, H, noise, kit);

  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.drawImage(layer, 0, 0);
  ctx.restore();
  kit.grain(ctx, w, h, 0.045, `${stream("paper")()}`, 192);
}

// The space the figures may take: on a window with gutters, each gutter's depth from the window's
// edge to the text column; otherwise the foot below the text's box (a thumbnail's below its quiet box).
function freeSpace(w, h, quiet, column, kit) {
  const tb = column ? kit.textBox({ w, h, quiet, column }) : null;
  if (tb?.wide) return { wide: true, depth: Math.min(column.x, w - column.x - column.w) };
  const top = tb ? tb.y + tb.h : Math.max(quiet.y + quiet.h, 0.55 * h);
  return { wide: false, depth: h - top };
}

// The ink made printed: a slow mottle a few percent toward the paper, laid only where there is ink.
function printed(lc, W, H, noise, kit) {
  const mw = Math.max(2, Math.ceil(W / 12)), mh = Math.max(2, Math.ceil(H / 12));
  const mottle = kit.canvas(mw, mh), mc = mottle.getContext("2d"), img = mc.createImageData(mw, mh);
  const [pr, pg, pb] = kit.rgb(PAPER);
  for (let y = 0; y < mh; y++) for (let x = 0; x < mw; x++) {
    const i = 4 * (y * mw + x), v = noise.fbm(x * 0.045, y * 0.045, 3);
    img.data[i] = pr; img.data[i + 1] = pg; img.data[i + 2] = pb; img.data[i + 3] = Math.round(255 * Math.max(0, 0.025 + 0.05 * v));
  }
  mc.putImageData(img, 0, 0);
  lc.save();
  lc.setTransform(1, 0, 0, 1, 0, 0);
  lc.globalCompositeOperation = "source-atop";
  lc.imageSmoothingEnabled = true;
  lc.drawImage(mottle, 0, 0, W, H);
  lc.restore();
}

// ---- The map's tile -------------------------------------------------------------------------

// Line work in a grey a little darker than the map's paper, a greyed blue for some, and a paler grey
// for filled marks and the faint planes.
const TILE_INK = { line: "#b9b6ad", blue: "#a7b5c3", fill: "#d6d3ca", plane: "#ebe9e1", planeBlue: "#e7e9e9" };

function tile(ctx, { size, stream, paper, kit }) {
  // The paper and its tooth, pixel by pixel, so the square repeats with no seam.
  const N = ctx.canvas.width, img = ctx.createImageData(N, N), [pr, pg, pb] = kit.rgb(paper), t = stream("tooth");
  for (let i = 0; i < img.data.length; i += 4) {
    const v = (t() + t() - 1) * 2.4;
    img.data[i] = pr + v; img.data[i + 1] = pg + v; img.data[i + 2] = pb + v; img.data[i + 3] = 255;
  }
  ctx.putImageData(img, 0, 0);

  // A few faint planes: pale discs and bars, as if printed and faded.
  const pl = stream("planes"), planes = [];
  for (let i = 0; i < 3; i++) {
    const x = pl() * size, y = pl() * size, col = pl.chance(0.5) ? TILE_INK.plane : TILE_INK.planeBlue;
    planes.push(i < 2 ? { x, y, col, r: pl.range(34, 62) } : { x, y, col, bw: pl.range(110, 170), bh: pl.range(10, 16), up: pl.chance(0.5) });
  }
  for (const q of planes) kit.around(size, (dx, dy) => {
    ctx.fillStyle = q.col;
    if (q.r) { ctx.beginPath(); ctx.arc(q.x + dx, q.y + dy, q.r, 0, TAU); ctx.fill(); }
    else if (q.up) ctx.fillRect(q.x + dx, q.y + dy, q.bh, q.bw);
    else ctx.fillRect(q.x + dx, q.y + dy, q.bw, q.bh);
  });

  // Clusters of small marks, spaced apart (on the wrapped square) so none crowd.
  const m = stream("marks"), spots = [];
  const near = (a, b) => { const dx = Math.abs(a[0] - b[0]), dy = Math.abs(a[1] - b[1]); return Math.hypot(Math.min(dx, size - dx), Math.min(dy, size - dy)); };
  for (let tries = 0; spots.length < 14 && tries < 800; tries++) {
    const s = [m() * size, m() * size];
    if (spots.every((o) => near(o, s) > 104)) spots.push(s);
  }
  const marks = spots.map(([x, y]) => ({ x, y, kind: m.int(0, 3), turn: m.int(0, 3) * PI / 2 + (m.chance(0.2) ? PI / 4 : 0), size: m.range(0.8, 1.25), blue: m.chance(0.3) }));
  for (const q of marks) kit.around(size, (dx, dy) => cluster(ctx, q, q.x + dx, q.y + dy));
}

// One cluster of the tile's marks at (x, y): a ring with a dot in it, a short bar with a small ring
// at its end, a half disc against a bar, or a run of three dots.
function cluster(c, q, x, y) {
  const ink = q.blue ? TILE_INK.blue : TILE_INK.line, s = q.size;
  c.save();
  c.translate(x, y);
  c.rotate(q.turn);
  c.fillStyle = ink; c.strokeStyle = ink; c.lineWidth = 1.25;
  if (q.kind === 0) {
    c.beginPath(); c.arc(0, 0, 9 * s, 0, TAU); c.stroke();
    c.beginPath(); c.arc(3.2 * s, -2.4 * s, 2.1, 0, TAU); c.fill();
  } else if (q.kind === 1) {
    c.fillRect(-12 * s, -1.4, 24 * s, 2.8);
    c.beginPath(); c.arc(12 * s + 6, 0, 3.6, 0, TAU); c.stroke();
  } else if (q.kind === 2) {
    c.fillStyle = TILE_INK.fill;
    c.beginPath(); c.moveTo(-9 * s, 0); c.arc(0, 0, 9 * s, PI, TAU); c.closePath(); c.fill();
    c.fillStyle = ink; c.fillRect(-13 * s, 1.5, 26 * s, 2.6);
  } else {
    for (let i = -1; i <= 1; i++) { c.beginPath(); c.arc(i * 7, 0, 1.8, 0, TAU); c.fill(); }
  }
  c.restore();
}
