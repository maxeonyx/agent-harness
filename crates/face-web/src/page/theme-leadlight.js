// Leadlight: a Gothic rose window glowing in a dark nave, seen at the edge of the window.
//
// What it depicts: stained glass lit from behind. A rose of stone tracery, an oculus at its heart, a
// wheel of lancets round it and an outer ring (foiled roundels with small oculi between, or a second
// ring of lancets), every light glazed in pot-metal glass cut and leaded into pieces: a border of
// short pieces round each light, a ground cut in chevrons, a medallion with a jewel at its centre.
// The wall around it is the nave's dark, with only the window's own glow on it.
//
// Composition: the rose sits on the window's edge, its centre on the edge or beyond it, so the painting
// shows part of a rose, never a sticker of a whole one. On a window with gutters it rises from the side
// into the gutter's outer part (a half rose, or the long arc of a larger one), with a thinner arc of a
// second rose low or high on the other side for some agents; on a phone it rises from the foot under
// the last text; on a thumbnail it rises from the foot under the cover's lead. The column stays the
// plain dark of the nave.
//
// Who the agent is: its place `at` sets the glass, its field the colour that dominates: cobalt (the
// Chartres blue, with ruby borders), amber, ruby, emerald, murrey, azure, each with its own border,
// medallion and jewel colours. Its seed sets the tracery: six to sixteen lights, round or pointed
// heads, roundels or a double wheel, trefoils, quatrefoils or sexfoils, which side, how much of the
// rose shows, and where the sun stands behind it.
//
// Technique: one fragment shader pass per rose (kit.shader), over the rose's box alone. The tracery is
// a signed distance in each light's sector frame (the plane folded into one mirrored sector), so stone
// and leads are antialiased at any size, the design is symmetric and the glass is not: each piece takes
// its own shade of its colour, its own streak direction, mottled density and seeds, lit by an uneven
// light behind, darker toward its leads, tone-mapped so bright glass burns toward white as real glass
// does. Stone bars are thicker than leads and catch a rim of the glass's light; a faint glow of the
// window's colour falls on the wall round it.
//
// The tile is clear window glass over the map's paper: reams (wavy refraction cords, a dark line with
// its lit side under it), elongated seeds, a fine grain, and a lead came here and there, fading out
// from a soldered joint: the corner of a quarry, never the lattice.
//
// Chosen against, without trying: a whole rose as a centred emblem (a sticker, and it crowds the
// text), a lattice of quarries across the window (a ruled page), and figure painting on the glass
// (grisaille faces read as kitsch at this size).

const TAU = 2 * Math.PI;
const PAPER = "#0d0b0e";
const GLASS = { cobalt: "#1b3a9a", ruby: "#a50f25", emerald: "#0b6238", amber: "#c8700c", murrey: "#5e2378", azure: "#1e78b0", white: "#b9c2b0" };
// The glass of each place, at k/6: field, border, medallion, jewel.
const SCHEMES = [
  ["cobalt", "ruby", "amber", "white"],
  ["murrey", "amber", "emerald", "white"],
  ["ruby", "cobalt", "amber", "white"],
  ["amber", "cobalt", "ruby", "white"],
  ["emerald", "ruby", "amber", "white"],
  ["azure", "amber", "ruby", "white"],
].map((s) => s.map((n) => GLASS[n]));

const FRAG = `precision highp float;
uniform vec2 u_res, u_c;
uniform float u_R, u_px, u_lead, u_seed, u_gk, u_sun, u_rot;
uniform float u_N, u_sw, u_bw, u_rf, u_kind, u_seg, u_chev;
uniform float u_r0, u_no, u_op, u_opr, u_oj, u_rb, u_xs, u_hs, u_ra;
uniform float u_rc, u_rg, u_fo, u_fr, u_foil, u_rs, u_rsp, u_r1, u_xs2, u_hs2, u_ra2;
uniform vec3 u_field, u_border, u_medal, u_jewel, u_paper, u_glow;
const float TAU = 6.2831853, PI = 3.14159265;
float h21(vec2 p){ p = fract(p * vec2(123.34, 456.21) + u_seed); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float vn(vec2 p){ vec2 i = floor(p), f = fract(p); vec2 u = f * f * (3. - 2. * f);
  return mix(mix(h21(i), h21(i + vec2(1., 0.)), u.x), mix(h21(i + vec2(0., 1.)), h21(i + vec2(1., 1.)), u.x), u.y); }
float fbm(vec2 p){ float s = 0., a = .5; for (int i = 0; i < 3; i++) { s += a * vn(p); p = p * 2.07 + vec2(5.1, 1.7); a *= .5; } return s / .875; }
// The plane folded into one of n mirrored sectors: (along its axis, off it (>= 0), its index, which side).
vec4 fold(vec2 p, float r, float n){
  float S = TAU / n, a = atan(p.y, p.x) - u_rot, k = floor(a / S + .5), al = a - k * S;
  return vec4(r * cos(al), r * abs(sin(al)), mod(k + 64. * n, n), al < 0. ? 0. : 1.);
}
// A lancet filling its sector of angle S, from base out to a head springing at xs (half-width hs,
// arc radius ra): signed distance, inside < 0.
float lancet(vec2 q, float r, float S, float base, float xs, float hs, float ra){
  float dW = q.y * cos(S * .5) - q.x * sin(S * .5) + u_sw;
  float dA = q.x > xs ? length(q - vec2(xs, hs - ra)) - ra : -1.;
  return max(max(dW, base - r), dA);
}
float seam(float t, float s){ return abs(fract(t / s + .5) - .5) * s; }
void main(){
  vec2 fc = vec2(gl_FragCoord.x, u_res.y - gl_FragCoord.y);
  vec2 p = (fc - u_c) / u_R;
  float r = length(p), px = 1. / u_R;
  if (r > 1.) {
    float x = (r - 1.) / u_gk;
    gl_FragColor = vec4(u_paper + .6 * u_glow * exp(-3. * x) * (1. - smoothstep(.45, 1., x)), 1.);
    return;
  }
  float S = TAU / u_N;
  vec4 f = fold(p, r, u_N), f2 = f;
  vec2 q = f.xy;
  // The light the point is in (or, in stone, the nearest): 0 oculus, 1 lancet, 2 roundel, 3 small oculus, 4 outer lancet.
  float d = r - u_r0, type = 0.;
  float dl = lancet(q, r, S, u_rb, u_xs, u_hs, u_ra);
  if (dl < d) { d = dl; type = 1.; }
  if (u_kind < .5) {
    float dr = length(q - vec2(u_rc, 0.)) - u_rg;
    if (dr < d) { d = dr; type = 2.; }
    float ds = length(q - u_rs * vec2(cos(S * .5), sin(S * .5))) - u_rsp;
    if (u_rsp > 0. && ds < d) { d = ds; type = 3.; }
  } else {
    f2 = fold(p, r, 2. * u_N);
    float d2 = lancet(f2.xy, r, S * .5, u_r1 + u_sw, u_xs2, u_hs2, u_ra2);
    if (d2 < d) { d = d2; type = 4.; }
  }
  d = max(d, r - u_rf);
  float e = -d, k = f.z;
  bool rim = e < u_bw, odd = mod(k, 2.) > .5;
  vec3 base = u_field;
  float lead = abs(e - u_bw), pid = 0.;
  if (type < .5) {
    vec4 fo = fold(p, r, u_no);
    float a = atan(p.y, p.x) - u_rot;
    if (rim) { base = u_border; lead = min(lead, seam(a * r, S * .5 * r)); pid = 1. + mod(floor(a / (S * .5) + .5), 2. * u_N); }
    else {
      float dj = r - u_oj, dp = length(fo.xy - vec2(u_op, 0.)) - u_opr;
      lead = min(lead, min(abs(dj), abs(dp)));
      if (dj < 0.) { base = u_jewel; pid = 40.; }
      else if (dp < 0.) { base = mod(fo.z, 2.) < .5 ? u_medal : u_jewel; pid = 41. + fo.z; }
      else { base = u_field; pid = 70. + fo.z; lead = min(lead, abs(fo.y * cos(PI / u_no) - fo.x * sin(PI / u_no))); }
    }
  } else if (type < 1.5 || type > 3.5) {
    bool outer = type > 3.5;
    vec4 g = outer ? f2 : f;
    float xs = outer ? u_xs2 : u_xs, hs = outer ? u_hs2 : u_hs, b0 = outer ? u_r1 + u_sw : u_rb;
    odd = mod(g.z, 2.) > .5;
    if (rim) {
      // Short pieces round the light, measured along it, and a joint at the apex.
      float t = g.x < xs ? r - b0 : xs - b0 + hs * (PI * .5 - atan(g.y, g.x - xs));
      base = u_border; lead = min(lead, seam(t, u_seg)); pid = 100. + floor(t / u_seg + .5) + 30. * g.w;
      if (g.x > xs) lead = min(lead, g.y);
    } else {
      // An inner lancet's quatrefoil medallion: a jewel at its heart, its lobes along the light in one
      // colour and across it in another.
      float mr = outer ? 0. : (hs - u_bw) * .72;
      vec2 v = g.xy - vec2(xs - .1 * hs, 0.);
      float o = .42 * mr, dq = mr > .02 ? min(min(length(v - vec2(o, 0.)), length(v + vec2(o, 0.))), length(v - vec2(0., o))) - .5 * mr : 1.;
      float dj = length(v) - .2 * mr, side = step(abs(v.x), v.y);
      lead = min(lead, abs(dq));
      if (dq < 0.) {
        if (dj < 0.) { base = u_jewel; pid = 140.; lead = min(lead, abs(dj)); }
        else { base = (side > .5) == odd ? u_medal : u_jewel; lead = min(lead, min(abs(dj), abs(abs(v.x) - v.y) * .7071)); pid = 141. + side + 2. * step(0., v.x); }
      } else {
        float c = dot(g.xy, vec2(.6, .8));
        lead = min(lead, seam(c, u_chev));
        base = u_field; pid = 150. + floor(c / u_chev + .5);
      }
    }
    k = g.z + (outer ? 50. : 0.);
  } else if (type < 2.5) {
    vec2 v = q - vec2(u_rc, 0.);
    float rv = length(v), b = atan(v.y, v.x), ri = u_rg - u_bw;
    if (rim) { base = u_border; lead = min(lead, seam(b * rv, PI / 7. * rv)); pid = 200. + floor(b / (PI / 7.) + .5) + 10. * f.w; }
    else {
      float df = 1e3;
      for (int j = 0; j < 4; j++) {
        float t = float(j) * TAU / u_foil;
        if (t < 3.2) df = min(df, length(v - u_fo * ri * vec2(cos(t), sin(t))) - u_fr * ri);
      }
      float spoke = rv * abs(sin(mod(b, TAU / u_foil) - PI / u_foil)), dj = rv - .26 * ri, j = floor((b + PI / u_foil) / (TAU / u_foil));
      if (dj < 0.) { base = u_jewel; pid = 220.; lead = min(lead, abs(dj)); }
      else if (df < 0.) { base = u_medal; pid = 221. + j; lead = min(lead, min(min(abs(df), abs(dj)), spoke)); }
      else { base = u_field; pid = 230. + j; lead = min(lead, min(abs(df), spoke)); }
    }
  } else {
    // A small oculus sits on a sector's edge: its colour by the edge, so both halves agree.
    float a = atan(p.y, p.x) - u_rot, b = mod(floor(a / S) + 64. * u_N, u_N);
    base = mod(b, 2.) < .5 ? u_border : u_medal; lead = 1e3; pid = 250.; k = b;
  }

  // The glass: each piece its own shade, streaks, mottled density and seeds, lit unevenly from behind.
  float id = pid + k * 131. + type * 17.;
  float h1 = h21(vec2(id, 1.7)), h2 = h21(vec2(id, 5.3)), h3 = h21(vec2(id, 9.1)), h4 = h21(vec2(id, 13.9));
  vec3 gl = base * (.8 + .4 * h1) * (1. + (vec3(h2, h3, h4) - .5) * .18);
  vec2 pp = fc / u_px, sd = vec2(cos(h2 * TAU), sin(h2 * TAU));
  float streak = vn(vec2(dot(pp, sd) * .04, dot(pp, vec2(-sd.y, sd.x)) * .55 + h3 * 97.));
  float dens = .9 + .3 * (fbm(pp * .02 + h4 * 37.) - .5) + .2 * (streak - .5);
  vec2 sc = pp / 8., si = floor(sc), sf = fract(sc);
  float sr = .06 + .13 * h21(si + 5.), sdist = length((sf - .25 - .5 * vec2(h21(si + 2.), h21(si + 9.))) * vec2(1., 1.6));
  float ring = smoothstep(sr * .5, sr, sdist);
  dens *= 1. + step(h21(si + 17.), .2) * (.5 * (1. - ring) - .35 * ring * (1. - smoothstep(sr, sr * 1.5, sdist)));
  float lit = .92 + .38 * dot(p, vec2(cos(u_sun), sin(u_sun))) + .4 * (vn(p * 3. + 3.) - .5);
  float near = min(lead, max(e, 0.)) / px / u_px;
  vec3 col = 1. - exp(-gl * dens * lit * (.6 + .4 * smoothstep(.5, 7., near)) * 2.6);
  // The leads, then the stone, which catches a rim of the glass's light.
  float lh = u_lead / u_R;
  col = mix(col, vec3(.018, .016, .02) + col * .1, 1. - smoothstep(lh - .7 * px, lh + .7 * px, lead));
  float into = max(d, 0.) / px / u_px;
  col = mix(col, u_paper * 1.1 + u_glow * .6 + col * .2 * exp(-into / 1.4), smoothstep(-.7 * px, .7 * px, d));
  gl_FragColor = vec4(col, 1.);
}`;

// The glass at place `at`: the six schemes round the circle, mixed between neighbours.
function glassAt(at, kit) {
  const t = (((at % 1) + 1) % 1) * SCHEMES.length, i = Math.floor(t), a = SCHEMES[i], b = SCHEMES[(i + 1) % SCHEMES.length];
  const [field, border, medal, jewel] = a.map((c, j) => kit.mix(c, b[j], t - i));
  return { field, border, medal, jewel };
}

// The tracery, from the agent's seed.
function design(ds) {
  const kind = ds.chance(0.5) ? 0 : 1;
  return { kind, N: kind ? ds.pick([8, 10, 12]) : ds.pick([8, 10, 12, 12, 16]), arch: ds.pick([1, 1.7, 2.2]), foil: ds.pick([3, 4, 4, 6]), turn: ds.chance(0.5) ? 0 : 0.5, sun: ds() * TAU };
}

// The tracery's measures for a rose of radius R (CSS px), in units of R, as the shader's uniforms.
function geometry({ kind, N, arch, foil }, R) {
  const S = TAU / N, sh = Math.sin(S / 2), ch = Math.cos(S / 2), k = Math.sqrt(2 * arch - 1);
  const sw = Math.max(2.4, 0.011 * R) / R, bw = Math.max(3.4, 0.026 * R) / R, rf = 0.93;
  // A lancet whose head's apex is at `apex`, in a sector of half-angle with sine s and cosine c.
  const spring = (apex, s, c) => { const xs = (apex + (sw * k) / c) / (1 + (s * k) / c), hs = (xs * s - sw) / c; return [xs, hs, hs * arch]; };
  const r0 = kind ? 0.17 : 0.2, ro = r0 - sw, no = N > 10 ? N / 2 : N, op = 0.58 * ro;
  const u = {
    u_N: N, u_sw: sw, u_bw: bw, u_rf: rf, u_kind: kind, u_seg: Math.max(0.06, 15 / R), u_chev: Math.max(0.075, 17 / R),
    u_r0: ro, u_no: no, u_op: op, u_opr: Math.max(0, Math.min(op * Math.sin(Math.PI / no) * 0.92, ro - bw - op - 0.012)), u_oj: 0.27 * ro, u_rb: r0 + sw,
    u_rc: 0, u_rg: 0, u_fo: foil === 6 ? 0.5 : 0.4, u_fr: foil === 6 ? 0.3 : 0.4, u_foil: foil, u_rs: 0, u_rsp: 0, u_r1: 0, u_xs2: 0, u_hs2: 0, u_ra2: 0,
  };
  if (!kind) {
    const xa = 0.6;
    [u.u_xs, u.u_hs, u.u_ra] = spring(xa, sh, ch);
    u.u_rc = (rf + xa + 2 * sw) / 2;
    u.u_rg = Math.min((rf - xa - 2 * sw) / 2, u.u_rc * sh - sw);
    for (let rsp = 0.1; rsp > 0.014; rsp -= 0.002) {
      const rs = rf - rsp;
      if (Math.hypot(rs * ch - u.u_rc, rs * sh) >= u.u_rg + rsp + 2 * sw) { u.u_rs = rs; u.u_rsp = rsp; break; }
    }
  } else {
    u.u_r1 = 0.56;
    [u.u_xs, u.u_hs, u.u_ra] = spring(u.u_r1 - sw, sh, ch);
    [u.u_xs2, u.u_hs2, u.u_ra2] = spring(rf, Math.sin(S / 4), Math.cos(S / 4));
  }
  return { S, u };
}

// Where the roses go: each { cx, cy, R, normal }, normal the direction from the edge into the window.
function place({ w, h, quiet, column, kit }, pl) {
  const tb = kit.textBox({ w, h, quiet, column });
  if (tb && tb.wide) {
    // Into a gutter's outer part from the side, the larger gutter if one is clearly larger; for some
    // agents a thinner arc of a second rose on the other side, at the other end of the height.
    const gL = column.x, gR = w - column.x - column.w;
    const left = gL > 1.25 * gR || (gR <= 1.25 * gL && pl.chance(0.5));
    const g1 = left ? gL : gR, g2 = left ? gR : gL;
    const D = Math.min(0.86 * g1, 0.5 * h), R = Math.max(D, Math.min(D / pl.range(0.32, 0.75), 0.62 * h));
    const cy = h * pl.range(0.22, 0.78);
    const roses = [{ cx: left ? D - R : w - D + R, cy, R, normal: left ? 0 : Math.PI }];
    if (pl.chance(0.6) && g2 >= 0.09 * w) {
      const D2 = 0.55 * Math.min(0.86 * g2, 0.5 * h), R2 = Math.max(D2, R * pl.range(0.7, 0.95));
      const cy2 = h * (cy < h / 2 ? pl.range(0.66, 0.9) : pl.range(0.1, 0.34));
      roses.push({ cx: left ? w - D2 + R2 : D2 - R2, cy: cy2, R: R2, normal: left ? Math.PI : 0 });
    }
    return roses;
  }
  // Up from the foot, under the last text (or a cover's lead).
  const top = tb ? tb.y + tb.h : quiet.y + quiet.h + 0.04 * h;
  const D = Math.max(0.12 * h, h - top), R = D / pl.range(0.55, 1);
  return [{ cx: w * pl.range(0.3, 0.7), cy: h + R - D, R, normal: -Math.PI / 2 }];
}

function drawRose(ctx, { w, h, dpr, kit }, { cx, cy, R, normal }, look, glass, seed) {
  const gk = 0.13, M = R * (1 + gk);
  const x0 = Math.max(0, Math.floor(cx - M)), x1 = Math.min(w, Math.ceil(cx + M));
  const y0 = Math.max(0, Math.floor(cy - M)), y1 = Math.min(h, Math.ceil(cy + M));
  if (x1 - x0 < 1 || y1 - y0 < 1) return;
  const { S, u } = geometry(look, R);
  const f = (hex) => kit.rgb(hex).map((v) => v / 255);
  const out = kit.shader(FRAG, (x1 - x0) * dpr, (y1 - y0) * dpr, {
    ...u, u_c: [(cx - x0) * dpr, (cy - y0) * dpr], u_R: R * dpr, u_px: dpr, u_lead: Math.min(1.6, Math.max(0.9, 0.0045 * R)) * dpr,
    u_seed: seed(), u_gk: gk, u_sun: look.sun, u_rot: normal + look.turn * S,
    u_field: f(glass.field), u_border: f(glass.border), u_medal: f(glass.medal), u_jewel: f(glass.jewel), u_paper: f(PAPER),
    u_glow: f(kit.mix(glass.field, glass.border, 0.3)).map((v) => v * 0.08),
  });
  if (out) ctx.drawImage(out, x0, y0, x1 - x0, y1 - y0);
}

export default {
  name: "leadlight",
  about: "A Gothic rose window glowing in a dark nave, rising from the window's edge.",
  display: { family: "Almendra", files: ["font-almendra.woff2"], weights: "400 700", bold: 700, axes: null },
  palette: {
    paper: PAPER, tint: "#17141a", ink: "#efe9e1", body: "#c3bab2", muted: "#8b827c", line: "#2a2530",
    accent: "#8fb0f2", figure: ["#e2b15a", "#e88a94", "#76c69c", "#9ab3f4"], cover_ink: "#efe9e1", cover_body: "#c3bab2",
  },
  // The glass's field: cobalt, amber, ruby, emerald, murrey, azure (glassAt).
  slots: [0, 1 / 2, 1 / 3, 2 / 3, 1 / 6, 5 / 6],
  paint(ctx, scene) {
    const { w, h, at, stream, kit } = scene;
    ctx.fillStyle = PAPER;
    ctx.fillRect(0, 0, w, h);
    const glass = glassAt(at, kit), look = design(stream("design"));
    place(scene, stream("place")).forEach((rose, i) => drawRose(ctx, scene, rose, look, glass, stream(`glass${i}`)));
    kit.grain(ctx, w, h, 0.035, "leadlight-grain");
  },
  tile(ctx, { size: S, stream, paper, kit }) {
    const [L] = kit.oklch(paper);
    // draw(dx, dy) only where a thing in the box (x0, y0)-(x1, y1) shows in the tile once moved.
    const around = (x0, y0, x1, y1, draw) => kit.around(S, (dx, dy) => { if (x1 + dx >= 0 && x0 + dx <= S && y1 + dy >= 0 && y0 + dy <= S) draw(dx, dy); });
    ctx.fillStyle = kit.fromOklch(L + 0.004, 0.006, 170);
    ctx.fillRect(0, 0, S, S);
    // The sheet's fine grain, on a 128 px tile that repeats four times across.
    const gr = stream("grain"), n = 128, g = kit.canvas(n, n), gx = g.getContext("2d"), img = gx.createImageData(n, n);
    for (let i = 0; i < img.data.length; i += 4) { img.data[i] = img.data[i + 1] = img.data[i + 2] = 128 + gr.gauss() * 40; img.data[i + 3] = 255; }
    gx.putImageData(img, 0, 0);
    ctx.save();
    ctx.globalCompositeOperation = "overlay";
    ctx.globalAlpha = 0.05;
    ctx.fillStyle = ctx.createPattern(g, "repeat");
    ctx.fillRect(0, 0, S, S);
    ctx.restore();
    // Reams: wavy cords across the sheet, each a dark line with its lit side under it, fading in and out.
    const rr = stream("reams"), dark = kit.fromOklch(L - 0.12, 0.01, 180), lit = kit.fromOklch(Math.min(0.995, L + 0.04), 0.004, 180);
    for (let i = 0; i < 38; i++) {
      const y0 = rr() * S, waves = [[rr.int(1, 2), rr.range(3, 12), rr() * TAU], [rr.int(2, 5), rr.range(1, 4), rr() * TAU], [rr.int(5, 9), rr.range(0.3, 1.2), rr() * TAU]];
      const yAt = (x) => y0 + waves.reduce((s, [m, a, ph]) => s + a * Math.sin((TAU * m * x) / S + ph), 0), A = waves.reduce((s, [, a]) => s + a, 0) + 3;
      for (let run = rr.int(1, 2); run > 0; run--) {
        const x0 = rr() * S, len = rr.range(90, 420), a = rr.range(0.06, 0.16), wd = rr.range(0.6, 1.3);
        const path = new Path2D();
        for (let j = 0, x = x0; x <= x0 + len; j++, x += 5) j ? path.lineTo(x, yAt(x)) : path.moveTo(x, yAt(x));
        const fade = (c, peak) => {
          const gd = ctx.createLinearGradient(x0, 0, x0 + len, 0);
          gd.addColorStop(0, kit.alpha(c, 0)); gd.addColorStop(0.3, kit.alpha(c, peak)); gd.addColorStop(0.7, kit.alpha(c, peak)); gd.addColorStop(1, kit.alpha(c, 0));
          return gd;
        };
        around(x0 - 2, y0 - A, x0 + len + 2, y0 + A, (dx, dy) => {
          ctx.save();
          ctx.translate(dx, dy);
          ctx.strokeStyle = fade(dark, a); ctx.lineWidth = wd; ctx.stroke(path);
          ctx.translate(0, wd * 0.9 + 0.4);
          ctx.strokeStyle = fade(lit, Math.min(0.9, a * 4)); ctx.lineWidth = 0.7; ctx.stroke(path);
          ctx.restore();
        });
      }
    }
    // Seeds: small bubbles drawn long along the reams, a grey rim and a bright catch-light.
    const sd = stream("seeds"), rim = kit.fromOklch(L - 0.14, 0.008, 180);
    for (let i = 0; i < 150; i++) {
      const x = sd() * S, y = sd() * S, rx = 0.5 + 2.4 * sd() ** 3, ry = rx * sd.range(0.35, 0.6), a = sd.range(0.25, 0.5);
      around(x - rx - 1, y - ry - 1, x + rx + 1, y + ry + 1, (dx, dy) => {
        ctx.beginPath(); ctx.ellipse(x + dx, y + dy, rx, ry, 0, 0, TAU);
        ctx.strokeStyle = kit.alpha(rim, a); ctx.lineWidth = 0.55; ctx.stroke();
        ctx.beginPath(); ctx.ellipse(x + dx - rx * 0.3, y + dy - ry * 0.35, rx * 0.35, ry * 0.3, 0, 0, TAU);
        ctx.fillStyle = "rgba(255,255,255,0.7)"; ctx.fill();
      });
    }
    // A lead came here and there: two or three arms of a diamond quarry's corner, out from a soldered
    // joint and fading away.
    const ld = stream("leads"), came = kit.fromOklch(L - 0.13, 0.008, 210), heart = kit.fromOklch(L - 0.03, 0.005, 210);
    for (const [jx, jy] of [[ld.range(0.08, 0.42), ld.range(0.08, 0.42)], [ld.range(0.58, 0.92), ld.range(0.58, 0.92)]]) {
      const X = jx * S, Y = jy * S, tilt = ld.range(-0.25, 0.25);
      const arms = [Math.PI / 2 - 0.55, Math.PI / 2 + 0.55, -Math.PI / 2 - 0.55, -Math.PI / 2 + 0.55].map((t) => [t + tilt, ld()]).sort((p, q) => p[1] - q[1]).slice(0, ld.int(2, 3));
      for (const [t] of arms) {
        const len = ld.range(60, 190), ex = X + Math.cos(t) * len, ey = Y + Math.sin(t) * len;
        around(Math.min(X, ex) - 3, Math.min(Y, ey) - 3, Math.max(X, ex) + 3, Math.max(Y, ey) + 3, (dx, dy) => {
          for (const [c, wd, a] of [[came, 2.2, 0.85], [heart, 0.7, 0.8]]) {
            const gd = ctx.createLinearGradient(X + dx, Y + dy, ex + dx, ey + dy);
            gd.addColorStop(0, kit.alpha(c, a)); gd.addColorStop(0.55, kit.alpha(c, a * 0.6)); gd.addColorStop(1, kit.alpha(c, 0));
            ctx.strokeStyle = gd; ctx.lineWidth = wd; ctx.lineCap = "round";
            ctx.beginPath(); ctx.moveTo(X + dx, Y + dy); ctx.lineTo(ex + dx, ey + dy); ctx.stroke();
          }
        });
      }
      around(X - 4, Y - 4, X + 4, Y + 4, (dx, dy) => {
        ctx.fillStyle = kit.alpha(came, 0.9); ctx.beginPath(); ctx.ellipse(X + dx, Y + dy, 3, 2.4, tilt, 0, TAU); ctx.fill();
        ctx.fillStyle = kit.alpha(heart, 0.8); ctx.beginPath(); ctx.ellipse(X + dx - 0.6, Y + dy - 0.6, 1.2, 0.9, tilt, 0, TAU); ctx.fill();
      });
    }
  },
};
