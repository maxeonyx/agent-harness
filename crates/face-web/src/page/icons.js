// ─── The blobs' icons, and their distances ─────────────────────────────────
// What the blobs draw their icons and marks from (blobs.js): signed distance
// fields. No page imports here, so the worker that works the icons' out as
// the page loads can use it too (icons-worker.js).

// Icons, 24x24, as Path2D. The Claude mark is Anthropic's (via Simple Icons);
// the gear, microphone and megaphone are Lucide's (ISC).
export const ICON = {
  model: { fill: true, path: "m4.7144 15.9555 4.7174-2.6471.079-.2307-.079-.1275h-.2307l-.7893-.0486-2.6956-.0729-2.3375-.0971-2.2646-.1214-.5707-.1215-.5343-.7042.0546-.3522.4797-.3218.686.0608 1.5179.1032 2.2767.1578 1.6514.0972 2.4468.255h.3886l.0546-.1579-.1336-.0971-.1032-.0972L6.973 9.8356l-2.55-1.6879-1.3356-.9714-.7225-.4918-.3643-.4614-.1578-1.0078.6557-.7225.8803.0607.2246.0607.8925.686 1.9064 1.4754 2.4893 1.8336.3643.3035.1457-.1032.0182-.0728-.164-.2733-1.3539-2.4467-1.445-2.4893-.6435-1.032-.17-.6194c-.0607-.255-.1032-.4674-.1032-.7285L6.287.1335 6.6997 0l.9957.1336.419.3642.6192 1.4147 1.0018 2.2282 1.5543 3.0296.4553.8985.2429.8318.091.255h.1579v-.1457l.1275-1.706.2368-2.0947.2307-2.6957.0789-.7589.3764-.9107.7468-.4918.5828.2793.4797.686-.0668.4433-.2853 1.8517-.5586 2.9021-.3643 1.9429h.2125l.2429-.2429.9835-1.3053 1.6514-2.0643.7286-.8196.85-.9046.5464-.4311h1.0321l.759 1.1293-.34 1.1657-1.0625 1.3478-.8804 1.1414-1.2628 1.7-.7893 1.36.0729.1093.1882-.0183 2.8535-.607 1.5421-.2794 1.8396-.3157.8318.3886.091.3946-.3278.8075-1.967.4857-2.3072.4614-3.4364.8136-.0425.0304.0486.0607 1.5482.1457.6618.0364h1.621l3.0175.2247.7892.522.4736.6376-.079.4857-1.2142.6193-1.6393-.3886-3.825-.9107-1.3113-.3279h-.1822v.1093l1.0929 1.0686 2.0035 1.8092 2.5075 2.3314.1275.5768-.3218.4554-.34-.0486-2.2039-1.6575-.85-.7468-1.9246-1.621h-.1275v.17l.4432.6496 2.3436 3.5214.1214 1.0807-.17.3521-.6071.2125-.6679-.1214-1.3721-1.9246L14.38 17.959l-1.1414-1.9428-.1397.079-.674 7.2552-.3156.3703-.7286.2793-.6071-.4614-.3218-.7468.3218-1.4753.3886-1.9246.3157-1.53.2853-1.9004.17-.6314-.0121-.0425-.1397.0182-1.4328 1.9672-2.1796 2.9446-1.7243 1.8456-.4128.164-.7164-.3704.0667-.6618.4008-.5889 2.386-3.0357 1.4389-1.882.929-1.0868-.0062-.1579h-.0546l-6.3385 4.1164-1.1293.1457-.4857-.4554.0608-.7467.2307-.2429 1.9064-1.3114Z" },
  tools: { fill: false, path: "M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0" },
  max: { fill: false, path: "M12 19v3M19 10v2a7 7 0 0 1-14 0v-2M9 5a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0z" },
  dictating: { fill: true, path: "M12 5a7 7 0 1 1 0 14 7 7 0 1 1 0-14z" },
  stopLoop: { fill: true, path: "M7 5h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z" },
  interrupt: { fill: false, path: "m3 11 18-5v12L3 14v-3zM11.6 16.8a3 3 0 1 1-5.8-1.6" },
};
// What a hovered centre shows instead of its mark: Lucide's arrow-down (ISC),
// drawn as a role's icon is.
export const BOTTOM = { fill: false, path: "M12 5v14M19 12l-7 7-7-7" };
// The roles' icons, for the centre ball, in the same 24x24 frame and stroke:
// Lucide 1.92's (ISC) message-circle, code-xml, drafting-compass, network,
// globe and scale. Every browser role is the globe: which profile it is in
// is in its name, and no mark that small could say it.
const GLOBE = { fill: false, path: "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20M2 12h20" };
export const ROLE = {
  chat: { fill: false, path: "M2.992 16.342a2 2 0 0 1 .094 1.167l-1.065 3.29a1 1 0 0 0 1.236 1.168l3.413-.998a2 2 0 0 1 1.099.092 10 10 0 1 0-4.777-4.719" },
  engineer: { fill: false, path: "M18 16l4-4-4-4M6 8l-4 4 4 4M14.5 4l-5 16" },
  designer: { fill: false, path: "M12.99 6.74l1.93 3.44M19.136 12a10 10 0 0 1-14.271 0M21 21l-2.16-3.84M3 21l8.02-14.26M14 5a2 2 0 1 1-4 0 2 2 0 0 1 4 0" },
  orchestrator: { fill: false, path: "M17 16h4a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1zM3 16h4a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1zM10 2h4a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1h-4a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1zM5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3M12 12V8" },
  browser: GLOBE, "browser-max": GLOBE, "browser-kibra": GLOBE,
  "max-advocate": { fill: false, path: "M12 3v18M19 8l3 8a5 5 0 0 1-6 0zV7M3 7h1a17 17 0 0 0 8-2 17 17 0 0 0 8 2h1M5 8l3 8a5 5 0 0 1-6 0zV7M7 21h10" },
};
// A satellite's icon is drawn in a stroke of 2, and a role's, or what the
// centre shows in its place, in one of ROLE_W: in a satellite's it was
// fainter than a letter there.
const ROLE_W = 2.75, SATELLITES = Object.values(ICON);

// A cell of CELL px drawn by `draw` on a 2D canvas, turned into distances by
// the Felzenszwalb transform, with the edge pixels' coverage kept as
// sub-pixel distance (as Mapbox's tiny-sdf does).
export const CELL = 128;
let pen = null; // the canvas each cell is drawn on
export function fieldOf(draw) {
  pen ??= new OffscreenCanvas(CELL, CELL).getContext("2d", { willReadFrequently: true });
  pen.canvas.width = pen.canvas.height = CELL; // cleared, its state as new
  draw(pen);
  const a = pen.getImageData(0, 0, CELL, CELL).data, N = CELL * CELL, out = new Float64Array(N), inn = new Float64Array(N);
  for (let j = 0; j < N; j++) {
    const v = a[4 * j + 3] / 255, e = v - .5;
    out[j] = v === 0 ? FAR : e < 0 ? e * e : 0;
    inn[j] = v === 1 ? FAR : e > 0 ? e * e : 0;
  }
  edt(out); edt(inn);
  const field = new Float32Array(N);
  for (let j = 0; j < N; j++) field[j] = Math.sqrt(out[j]) - Math.sqrt(inn[j]);
  return field;
}
export const iconField = (ic) => fieldOf((g) => {
  const path = new Path2D(ic.path);
  g.setTransform(4, 0, 0, 4, 16, 16);
  if (ic.fill) g.fill(path);
  else { g.lineWidth = SATELLITES.includes(ic) ? 2 : ROLE_W; g.lineCap = g.lineJoin = "round"; g.stroke(path); }
});
// Squared Euclidean distance transform, in place, of a CELL x CELL grid: its
// columns, then its rows, each the lowest of the parabolas standing on its
// points, but for those FAR from anything.
const FAR = 1e20, eF = new Float64Array(CELL), eV = new Int32Array(CELL), eZ = new Float64Array(CELL + 1);
function edt(grid) {
  for (const [step, next] of [[CELL, 1], [1, CELL]]) for (let a = 0; a < CELL; a++) {
    const o = a * next;
    let k = -1;
    for (let q = 0; q < CELL; q++) {
      const f = eF[q] = grid[o + q * step];
      if (f === FAR) continue;
      let s = -FAR;
      while (k >= 0 && (s = (f - eF[eV[k]] + q * q - eV[k] * eV[k]) / (2 * (q - eV[k]))) <= eZ[k]) k--;
      eV[++k] = q; eZ[k] = k ? s : -FAR;
    }
    if (k < 0) continue;
    eZ[k + 1] = FAR;
    for (let q = 0, j = 0; q < CELL; q++) { while (eZ[j + 1] < q) j++; grid[o + q * step] = (q - eV[j]) ** 2 + eF[eV[j]]; }
  }
}
