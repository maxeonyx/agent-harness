#!/usr/bin/env node
// The chat's docked blob under a mouse, before and after it showed what a
// click does.
//
//   node demos/blob-hover/sheet.mjs [--base REF] [--out DIR] [--no-cost]
//
// One headless Chromium draws the docked blob (96 px) from REF's
// crates/face-web/src/page/blobs.js (default the merge base with
// origin/main) and from the working tree's, in each state whose blob
// differs: waiting on Max (the microphone), streaming with Stop, a tool
// with Stop and Interrupt, paused, and held by the provider. Columns: main; the working tree
// with no mouse; then the mouse on each ball a click acts on, with the
// walls between their regions drawn (as built), and again without them;
// and the working tree with the walls drawn whatever the mouse does. The
// two wall variants are the working tree's blobs.js with its walls line
// changed, and the sheet fails if that line has moved.
//
// For each version it checks, through the layer's own `at` and `hover`
// and what the blob program sends the GPU: a point at the middle of each
// ball a click acts on resolves to that ball; a point on the model's ball,
// which no click acts on, resolves to the centre, whose region holds it;
// points just either side of the wall between the centre and the
// microphone resolve to each side; a point well off the blob to nothing;
// and hovering each ball swells it on the GPU, the centre's mark turning
// to the arrow. It fails if the working tree's version does not pass
// (main fails: it has no regions or hover).
//
// Then, on the real clock, its blobs at work wobbling with no mouse, for
// 6 s each, three times in turn: how often the canvas is drawn, and the
// CPU a second of the page's main thread and of the GPU process's main
// thread (SwiftShader, so the fragment shader's cost lands there).
//
// It writes DIR/sheet.png (default demos/blob-hover/shots.ignore/).
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { evaluate, launch, tabIn, traced, wait } from "../app-perf/chromium.mjs";

const here = path.dirname(new URL(import.meta.url).pathname), repo = path.resolve(here, "../..");
const args = process.argv.slice(2);
const opt = (name, dflt) => { const i = args.indexOf(name); return i < 0 ? dflt : args[i + 1]; };
const git = (...a) => execFileSync("git", ["-C", repo, ...a], { encoding: "utf8" });
const base = opt("--base", null) ?? git("merge-base", "HEAD", "origin/main").trim();
const out = path.resolve(opt("--out", path.join(here, "shots.ignore")));
const FILE = "crates/face-web/src/page/blobs.js";
const tree = fs.readFileSync(path.join(repo, FILE), "utf8");
// The working tree's walls, drawn while hovered, as one line the variants change.
const WALLS = `+s.offers.has("max") + (a.HOVER[i] ? 2 : 0)`;
if (!tree.includes(WALLS)) throw new Error(`blobs.js no longer draws its walls with \`${WALLS}\`: update the sheet's WALLS`);
const variant = (to) => tree.replace(WALLS, to);
const MAIN = `main ${base.slice(0, 7)}`;
const versions = { [MAIN]: git("show", `${base}:${FILE}`), branch: tree, "no walls": variant(`+s.offers.has("max")`), "walls always": variant(`+s.offers.has("max") + 2`) };
fs.mkdirSync(out, { recursive: true });

// The states whose docked blob differs, and the controls each offers.
const ROWS = [["max", "On Max", ["max"]], ["streaming", "Streaming", ["max", "stop"]], ["tools", "A tool, words unread", ["max", "stop", "interrupt"]], ["paused", "Paused", ["max"]], ["held", "Held", ["max"]]];
const BALLS = ["centre", "max", "stop", "interrupt"];
const COLS = [[MAIN, null, "Main"], ["branch", null, "No mouse"], ...BALLS.map((b) => ["branch", b, `Over ${b === "max" ? "the mic" : b}`]),
  ...BALLS.map((b) => ["no walls", b, `Over ${b === "max" ? "the mic" : b}, no walls`]), ["walls always", null, "Walls always"]];
const PX = 96;
const SHEET = { name: "sheet", w: 1800, h: 640, dpr: 2, touch: false, cpu: 1 };

const ORIGIN = "https://sheet.test";
const PAGE = (version) => `<!doctype html>
<style>
  body { margin: 0; background: #faf9f5; font: 13px system-ui, sans-serif; color: #141413; --serif: Georgia, serif }
  #host { position: relative; display: grid; grid-template-columns: 150px repeat(${COLS.length}, 118px); gap: 6px 0; padding: 12px; align-items: center; justify-items: center }
  .name { justify-self: start }
  .head { font-size: 12px; color: #6b6a64; text-align: center; height: 32px }
</style>
<div id="host"></div>
<script type="module">
import * as m from "./blobs.js";
const host = document.getElementById("host"), blobs = m.layer(host), cell = (cls, text) => { const d = document.createElement("div"); d.className = cls; d.textContent = text; host.append(d); };
window.layer = blobs; window.blobs = [];
cell("head", "");
for (const [, , label] of ${JSON.stringify(COLS)}) cell("head", label);
for (const [state, label, offers] of ${JSON.stringify(ROWS)}) {
  cell("name", label);
  for (const [v, ball] of ${JSON.stringify(COLS)}) {
    if (v !== ${JSON.stringify(version)} || (ball !== null && ball !== "centre" && !offers.includes(ball))) { cell("", ""); continue; }
    const s = m.session(state);
    s.dress("chat", false, 0); s.offer(offers);
    const box = blobs.add(${PX}, s);
    host.append(box);
    window.blobs.push({ state, ball, offers, box });
  }
}
window.ready = true;
</script>`;

// The clock, when stepped: 1/60 s a frame until __run frames have passed.
// What the blob program last sent as its instances.
const INIT = (stepped) => `(() => {
  ${stepped ? `let t = 1000;
  const raf = window.requestAnimationFrame.bind(window);
  window.__frames = 0; window.__run = Infinity;
  performance.now = () => t;
  window.requestAnimationFrame = (cb) => raf(() => { if (window.__frames < window.__run) { t += 1000 / 60; window.__frames++; } cb(t); });` : ""}
  window.__gl = { clears: 0, inst: null };
  const G = WebGL2RenderingContext.prototype, use = G.useProgram, data = G.bufferData, clear = G.clear;
  G.clear = function (b) { window.__gl.clears++; return clear.call(this, b); };
  G.useProgram = function (p) { this.__prog = p; return use.call(this, p); };
  G.bufferData = function (t, d, u) {
    if (d instanceof Float32Array && u === this.STREAM_DRAW && this.__prog && this.getAttribLocation(this.__prog, "a13") >= 0) window.__gl.inst = d.slice();
    return data.call(this, t, d, u);
  };
})()`;

const browser = await launch(here);
const { send, listeners } = browser;
// A tab of the sheet with `code` as blobs.js, drawing only `version`'s columns.
async function tab(code, version, stepped) {
  const { browserContextId } = await send("Target.createBrowserContext", { disposeOnDetach: true });
  const t = await tabIn(browser, browserContextId, SHEET, INIT(stepped));
  listeners.add((msg) => {
    if (msg.sessionId !== t.s || msg.method !== "Fetch.requestPaused") return;
    const { requestId, request } = msg.params, p = new URL(request.url).pathname;
    const [body, type] = p === "/blobs.js" ? [code, "text/javascript"] : /^\/icons[\w-]*\.js$/.test(p) ? [fs.readFileSync(path.join(repo, path.dirname(FILE), p), "utf8"), "text/javascript"] : [PAGE(version), "text/html"];
    t.S("Fetch.fulfillRequest", { requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: type }], body: Buffer.from(body).toString("base64") });
  });
  await t.S("Fetch.enable", { patterns: [{ urlPattern: `${ORIGIN}/*` }] });
  await t.S("Page.navigate", { url: `${ORIGIN}/` });
  while (!(await evaluate(t.S, "!!window.ready").catch(() => false))) await wait(100);
  return t;
}
const frames = async (t, n) => {
  await evaluate(t.S, `window.__run = __frames + ${n}; 1`);
  while ((await evaluate(t.S, "window.__run - window.__frames")) > 0) await wait(20);
  await wait(200);
};

// Where a blob's balls are, as last sent to the GPU, in client px: by name,
// x, y and radius; and its centre's mark cell. Instance o is blob o.
const READ = `const SPAN = 1.45, I = 56, read = (o) => {
  const g = __gl.inst, b = I * o, size = g[b + 2], k = size / (2 * SPAN), dpr = devicePixelRatio, x0 = (g[b] + size / 2) / dpr, y0 = (g[b + 1] + size / 2) / dpr;
  const at = (j) => ({ x: x0 + g[b + j] * k / dpr, y: y0 + g[b + j + 1] * k / dpr, r: g[b + j + 2] * k / dpr });
  return { centre: { x: x0, y: y0, r: g[b + 4] * k / dpr }, model: at(8), max: at(16), stop: at(48), interrupt: at(52), cell: g[b + 6] };
};`;

// A version's checks, as failures; the hovered blobs are left hovered.
async function check(t) {
  return evaluate(t.S, `(async () => {
    ${READ}
    const L = window.layer, bad = [], step = (n) => new Promise((ok) => { const go = () => (--n > 0 ? requestAnimationFrame(go) : ok()); requestAnimationFrame(go); });
    const before = window.blobs.map((_, o) => read(o));
    window.blobs.forEach((b, o) => {
      const r = before[o], name = b.state + (b.ball ? " over " + b.ball : "");
      for (const ball of ["centre", ...b.offers]) { const got = L.at(b.box, r[ball].x, r[ball].y); if (got !== ball) bad.push(name + ": the middle of " + ball + " resolves to " + got); }
      const md = L.at(b.box, r.model.x, r.model.y);
      if (md !== "centre") bad.push(name + ": the model's ball resolves to " + md + ", not the centre");
      // Along the line from the centre to the microphone, to the straight wall between their cells (HIT).
      const c = r.centre, mc = r.max, d = Math.hypot(mc.x - c.x, mc.y - c.y), w = (d + (c.r * c.r - mc.r * mc.r) / d) / 2, ux = (mc.x - c.x) / d, uy = (mc.y - c.y) / d;
      for (const [off, want] of [[-1.5, "centre"], [1.5, "max"]]) { const got = L.at(b.box, c.x + ux * (w + off), c.y + uy * (w + off)); if (got !== want) bad.push(name + ": " + off + " px across the centre's wall with the mic resolves to " + got); }
      const far = L.at(b.box, c.x + 200, c.y - 200);
      if (far !== null) bad.push(name + ": a point 280 px off resolves to " + far);
    });
    if (typeof L.hover !== "function") return [...bad, "the layer has no hover"];
    window.blobs.forEach((b) => { if (b.ball) L.hover(b.box, b.ball); });
    window.__run = window.__frames + 90;
    await step(95);
    window.blobs.forEach((b, o) => {
      if (!b.ball) return;
      const was = before[o], now = read(o), name = b.state + " over " + b.ball;
      if (!(now[b.ball].r > was[b.ball].r + 2)) bad.push(name + ": it swells " + (now[b.ball].r - was[b.ball].r).toFixed(1) + " px, not more than 2");
      if (b.ball === "centre" && now.cell === was.cell) bad.push(name + ": the centre's mark stays " + was.cell + ", not the arrow");
      if (b.ball !== "centre" && now.cell !== was.cell) bad.push(name + ": the centre's mark changes");
    });
    return bad;
  })()`);
}

// The columns a version draws, as a screenshot of the whole sheet.
async function shoot(code, version) {
  const t = await tab(code, version, true);
  await frames(t, 120);
  const bad = version === MAIN || version === "branch" ? await check(t) : [];
  if (version !== MAIN && version !== "branch") await evaluate(t.S, `window.blobs.forEach((b) => b.ball && window.layer.hover(b.box, b.ball)); 1`);
  await frames(t, 90);
  const png = (await t.S("Page.captureScreenshot", { format: "png" })).data;
  for (const e of t.errors) console.log(`    page error: ${e}`);
  await send("Target.closeTarget", { targetId: t.targetId });
  return { png, bad };
}

// CPU a second of the threads named `name`, from their top-level tasks.
function threadCpu(events, name, secs) {
  const tids = new Set(events.filter((e) => e.ph === "M" && e.name === "thread_name" && e.args.name === name).map((e) => `${e.pid}:${e.tid}`));
  const tops = events.filter((e) => tids.has(`${e.pid}:${e.tid}`) && e.ph === "X" && (e.name === "ThreadControllerImpl::RunTask" || e.name === "RunTask"));
  tops.sort((a, b) => a.ts - b.ts);
  let cpu = 0, end = -1;
  for (const e of tops) if (e.ts >= end) { cpu += (e.tdur ?? e.dur) / 1000; end = e.ts + e.dur; }
  return cpu / secs;
}
// On the real clock, the branch's columns with no mouse, wobbling, drawn
// by `code`: redraws, and main-thread and GPU-thread CPU a second.
async function cost(code) {
  const t = await tab(code, "branch", false);
  await wait(2000);
  const t0 = await evaluate(t.S, "__gl.clears = 0; performance.now()");
  const { events } = await traced(browser, t, () => wait(6000));
  const { clears, t1 } = await evaluate(t.S, "({ clears: __gl.clears, t1: performance.now() })");
  const secs = (t1 - t0) / 1000;
  await send("Target.closeTarget", { targetId: t.targetId });
  return { redraws: clears / secs, main: threadCpu(events, "CrRendererMain", secs), gpu: threadCpu(events, "CrGpuMain", secs) };
}

let failed = false;
const shots = [];
for (const [name, code] of Object.entries(versions)) {
  const { png, bad } = await shoot(code, name);
  shots.push(png);
  if (name === MAIN || name === "branch") {
    console.log(`${name}: ${bad.length ? "FAIL" : "PASS"}${bad.length ? `: ${bad.length} wrong:\n    ${bad.join("\n    ")}` : ": each region resolves to its ball, the model's ball to the centre, the wall splits centre and mic, off the blob is nothing, and a hovered ball swells (the centre to the arrow)"}`);
    if (name === "branch" && bad.length) failed = true;
  }
}

// Three runs each, taking turns, so the box's load falls on both alike.
const costVersions = { [MAIN]: versions[MAIN], branch: versions.branch };
const runs = Object.fromEntries(Object.keys(costVersions).map((n) => [n, []]));
if (!args.includes("--no-cost")) for (let k = 0; k < 3; k++) for (const [name, code] of Object.entries(costVersions)) runs[name].push(await cost(code));
const median = (xs) => xs.toSorted((a, b) => a - b)[1];
for (const [name, rs] of Object.entries(runs)) if (rs.length) {
  const m = (f) => median(rs.map(f));
  console.log(`${name}: no mouse, real clock, median of 3: canvas drawn ${m((r) => r.redraws).toFixed(1)} a second; main thread ${m((r) => r.main).toFixed(1)} ms CPU a second; GPU thread ${m((r) => r.gpu).toFixed(1)} ms CPU a second (${m((r) => r.gpu / Math.max(r.redraws, 1e-9)).toFixed(2)} ms a draw); runs: ${rs.map((r) => `${r.main.toFixed(0)}/${r.gpu.toFixed(0)}`).join(", ")} ms main/GPU`);
}

// Every version's columns are in their own place on the sheet, so the
// sheets overlay: each pixel from the sheet that drew it.
const t = await tabIn(browser, (await send("Target.createBrowserContext", { disposeOnDetach: true })).browserContextId, SHEET, "");
const png = await evaluate(t.S, `(async () => {
  const shots = ${JSON.stringify(shots)}, img = async (d) => { const i = new Image(); i.src = "data:image/png;base64," + d; await i.decode(); return i; };
  const imgs = await Promise.all(shots.map(img)), w = imgs[0].width, h = imgs[0].height;
  const c = new OffscreenCanvas(w, h), g = c.getContext("2d");
  g.drawImage(imgs[0], 0, 0);
  g.globalCompositeOperation = "darken";
  for (const i of imgs.slice(1)) g.drawImage(i, 0, 0);
  const bytes = new Uint8Array(await (await c.convertToBlob({ type: "image/png" })).arrayBuffer());
  let s = ""; for (let i = 0; i < bytes.length; i += 32768) s += String.fromCharCode(...bytes.subarray(i, i + 32768));
  return btoa(s);
})()`);
fs.writeFileSync(path.join(out, "sheet.png"), Buffer.from(png, "base64"));
console.log(`the sheet: ${path.join(out, "sheet.png")}`);
browser.close();
process.exit(failed ? 1 : 0);
