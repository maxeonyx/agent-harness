// Spike: the map's art wired to the map. Each project's territory is its column, split from its
// neighbours halfway across the gap; its picture is its area's theme painted at the territory's
// width (snapped, so a column that grows by one agent rarely repaints) and a fixed height, standing
// on the present row. Pictures are painted one at a time while the map is still, and kept.
// ?art=0 turns it off; ?mapstyle=NAME picks the style; ?mapthemes=a,b,c dresses the projects in order.
import { $ } from "./base.js";
import { graph, positions } from "./map.js";
import { load } from "./theme.js";
import { artLayer, fieldOf } from "./mapart.js";

const q = new URLSearchParams(location.search);
const on = q.get("art") !== "0";
// The picture has the phone window's shape, so it is the composition the theme already makes for a
// tall window, at the territory's width.
const ASPECT = +(q.get('aspect') || 2.16), STEP = 1.25, MIN = 240, WINDOW = q.get('window') === '1';
let layer = null, areas = [], cam = { x: 0, y: 0, k: 1 }, frame = 0, rest = 0;
const fields = new Map();
export const artLog = [];

// The canvas reaches M css px past every edge of the screen. It is drawn only when the map is
// still; while it moves, the compositor moves the last drawing as it moves the lines.
const M = Math.round(0.25 * Math.max(innerWidth, innerHeight)), PERFRAME = q.get("perframe") === "1";
let canvas = null, drawn = null;
function ensure() {
  if (layer || !on) return layer;
  canvas = document.createElement("canvas");
  canvas.id = "art";
  canvas.style.cssText = `position:absolute;left:${-M}px;top:${-M}px;width:calc(100% + ${2 * M}px);height:calc(100% + ${2 * M}px);pointer-events:none;transform-origin:0 0`;
  $("#map").prepend(canvas);
  layer = artLayer(canvas, q.get("mapstyle") || "watercolour", Math.min(1.5, devicePixelRatio || 1));
  return layer;
}
function drawNow() {
  const t0 = performance.now();
  layer.camera(cam.x + M, cam.y + M, cam.k);
  layer.draw();
  drawn = { ...cam };
  canvas.style.transform = "";
  artLog.push(performance.now() - t0);
  if (artLog.length > 2000) artLog.splice(0, 1000);
}
function schedule() {
  if (!frame) frame = requestAnimationFrame(() => { frame = 0; drawNow(); });
}
export function artCamera(x, y, k) {
  if (!ensure()) return;
  cam = { x, y, k };
  if (PERFRAME || !drawn) schedule();
  else {
    const r = k / drawn.k;
    canvas.style.transform = `translate(${x + M - r * (drawn.x + M)}px, ${y + M - r * (drawn.y + M)}px) scale(${r})`;
  }
  restSoon();
}
const snapDown = (w) => Math.max(MIN, Math.round(MIN * STEP ** Math.floor(Math.log(w / MIN) / Math.log(STEP))));
export function artLayout() {
  if (!ensure()) return;
  const override = (q.get("mapthemes") || "").split(",").filter(Boolean);
  const cols = [];
  graph.comps.forEach((c, i) => {
    if (c.folded) return;
    let x0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (const n of c.nodes) { const p = positions.get(n.id); if (!p) continue; x0 = Math.min(x0, p.x); x1 = Math.max(x1, p.x + p.w); y1 = Math.max(y1, p.y + p.h); }
    if (x0 !== Infinity) cols.push({ c, i, x0, x1, y1 });
  });
  cols.sort((a, b) => a.x0 - b.x0);
  areas = cols.map((col, j) => {
    const left = j ? (cols[j - 1].x1 + col.x0) / 2 : col.x0 - 120, right = j < cols.length - 1 ? (col.x1 + cols[j + 1].x0) / 2 : col.x1 + 120;
    const look = col.c.root.look;
    const theme = override.length ? override[j % override.length] : look?.theme;
    const who = q.get('mapwho') ? { slot: 0, seed: q.get('mapwho'), line: [] } : look ? { slot: look.slot ?? 0, seed: look.seed ?? col.c.root.id, root: look.root, line: [] } : { slot: 0, seed: col.c.root.id };
    const w = snapDown(right - left), H = Math.round(w * ASPECT), cx = (left + right) / 2, bottom = col.y1 + (WINDOW ? +(q.get('foot') || 260) : +(q.get('foot') || 200));
    // As its window: the streams are the text, so the art keeps their column open.
    const column = WINDOW ? { x: Math.max(0, col.x0 - (cx - w / 2)), w: Math.min(w, col.x1 - col.x0) } : null;
    const key = `${theme}|${who.seed}|${who.slot}|${w}|${column ? Math.round(column.x / 8) + ',' + Math.round(column.w / 8) : ''}`;
    return { name: col.c.root.name, key, theme, who, w, h: H, column, rect: [cx - w / 2, bottom - H, cx + w / 2, bottom], seed: (j * 1.37) % 9, field: fields.get(key)?.A ? fields.get(key) : null };
  }).filter((a) => a.theme);
  layer.set(areas);
  schedule();
  restSoon();
}
function restSoon() { clearTimeout(rest); rest = setTimeout(atRest, 160); }
function atRest() {
  if ($("#map").classList.contains("moving")) return restSoon();
  if (!drawn || drawn.x !== cam.x || drawn.y !== cam.y || drawn.k !== cam.k) schedule();
  rest = setTimeout(paintOne, 250);
}
async function paintOne() {
  if ($("#map").classList.contains("moving")) return restSoon();
  const a = areas.find((a) => !fields.has(a.key));
  if (!a) return;
  fields.set(a.key, "painting");
  try {
    const f = fieldOf(await load(a.theme), a.who, a.w, a.h, +(q.get("fd") || 1), a.column);
    fields.set(a.key, f);
    console.log(`map art ${a.theme} ${a.w}x${a.h}: paint ${Math.round(f.paintMs)} ms, fields ${Math.round(f.deriveMs)} ms`);
  } catch (e) {
    fields.set(a.key, e);
    console.error(e);
  }
  for (const b of areas) if (b.key === a.key && fields.get(a.key)?.A) b.field = fields.get(a.key);
  schedule();
  rest = setTimeout(paintOne, 30);
}
export const artReady = () => areas.length > 0 && areas.every((a) => a.field || fields.get(a.key) instanceof Error);
window.artReady = artReady;
window.artLog = artLog;
window.artAreas = () => areas.map((a) => ({ name: a.name, theme: a.theme, rect: a.rect }));
