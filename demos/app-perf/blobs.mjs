#!/usr/bin/env node
// What the blobs cost while nothing happens and while agents work, and
// that they look the same.
//
//   node demos/app-perf/blobs.mjs [--base REF] [--bar REDRAWS] [--commit MS] [--live FRAMES] [--out DIR]
//
// One headless Chromium draws a page of blobs from the working tree's
// crates/face-web/src/page/blobs.js, and from REF's (default the merge
// base with origin/main), on a phone (390x844 at DPR 2, CPU 4x slower) and
// a desktop (1920x1080). The page is only blobs, in the states an idle map
// holds most: at work on the brain (wobbling), waiting on other agents and
// listening (wobbling, the gear a tooth every 2 s), on Max, done, some
// hollow, some with compactions, some too small for detail.
//
// Idle, on the real clock for 8 s: how often a blob canvas is drawn again
// (each draw costs the page a commit), and the main thread's CPU, a second
// and a frame. It fails if the working tree's phone redraws more than
// REDRAWS a second (default 20; each frame is 60), or its commit takes more
// than MS of the main thread a frame (default 2: composited on the GPU it
// takes 0.2; in software, reading the canvas back, 2.5 on this page and
// 40 for a full-screen canvas). Then, on a page of still blobs at rest,
// one gains compaction dots and nothing else changes: it fails if the
// working tree does not draw that.
//
// Agents at work, on the real clock for 8 s: twelve blobs at the map's
// 64 px, ten streaming, one running a tool and one waiting on its first
// token, and then with a card's 128 px spinner streaming beside them, fed
// a packet each 50 ms: the same counts, and animation frames a second. It
// fails if the working tree's desktop runs more than FRAMES a second for
// the map's blobs alone (default 12: their pace wants 9, the tool's).
//
// The look, on a clock that steps 1/60 s a frame: after 30, 90 and 240
// frames, the clock stops and the screen is taken, the same frames for
// both, idle and with the card; it prints how many pixels differ and by
// how much, and writes both screens over each other, then their
// difference four times over in red, cut to what they draw and at 3x, as
// PNGs into DIR (default demos/app-perf/blobs.ignore/).
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { DESKTOP, evaluate, launch, load, mainThread, PHONE, tabIn, traced, wait } from "./chromium.mjs";

const here = path.dirname(new URL(import.meta.url).pathname), repo = path.resolve(here, "../..");
const args = process.argv.slice(2);
const opt = (name, dflt) => { const i = args.indexOf(name); return i < 0 ? dflt : args[i + 1]; };
const git = (...a) => execFileSync("git", ["-C", repo, ...a], { encoding: "utf8" });
const base = opt("--base", null) ?? git("merge-base", "HEAD", "origin/main").trim();
const bar = +opt("--bar", 20), commitBar = +opt("--commit", 2), liveBar = +opt("--live", 12), out = path.resolve(opt("--out", path.join(here, "blobs.ignore")));
const FILE = "crates/face-web/src/page/blobs.js";
const versions = { tree: fs.readFileSync(path.join(repo, FILE), "utf8"), [base.slice(0, 10)]: git("show", `${base}:${FILE}`) };
fs.mkdirSync(out, { recursive: true });

const ORIGIN = "https://blobs.test";
// Agents at work in view: ten streaming at the map's size, one running a
// tool, one waiting on its first token, and a card's spinner streaming.
const LIVE = JSON.stringify([...Array(10).fill(["streaming", "engineer"]), ["tools", "designer"], ["first", "chat"]]);
const PAGE = (px, small) => `<!doctype html><meta name="viewport" content="width=device-width">
<style>body { margin: 0; background: #faf9f5; --serif: Georgia, serif } #host { position: relative; display: flex; flex-wrap: wrap; gap: 8px; padding: 16px; align-content: start }</style>
<div id="host"></div>
<script type="module">
import { layer, session } from "./blobs.js";
const LIVE = ${LIVE};
const host = document.getElementById("host"), blobs = layer(host);
window.sessions = [];
// A version without session.dress has its fields set as they were.
window.dress = (s, ...d) => s.dress ? s.dress(...d) : ([s.letter, s.hollow, s.pips] = d);
window.blobs = blobs;
const still = location.search === "?still", live = location.search === "?live" || location.search === "?card";
const scene = still ? [["done", "E"], ["paused", "F"], ["max", "O"], ["held", "B"]] : live ? LIVE : [["brain", "O"], ["brain", "E", { pips: 3 }], ["brain", "F", { hollow: true }], ["children", "O"], ["children", "O", { pips: 6 }],
  ["children", "D", { hollow: true }], ["listening", "E"], ["listening", "B", { pips: 2 }], ["max", "O", { offers: ["max"] }], ["done", "E"], ["paused", "F"], ["brain", "E"]];
const make = ([state, letter, more = {}], size) => {
  const s = session(state);
  dress(s, letter, more.hollow ?? false, more.pips ?? 0);
  window.sessions.push(s);
  if (more.offers) s.offer(more.offers);
  host.append(blobs.add(size, s));
};
if (live) {
  for (const b of scene) make(b, 64);
} if (location.search === "?card") {
  // And a card's spinner, fed a packet each 50 ms (a frame in 3 on the stepped clock).
  make(["streaming", "engineer"], 128);
  const card = window.sessions.at(-1);
  if (window.__run === undefined) setInterval(() => card.packet(), 50);
  else { let n = 0; const tick = () => { if (window.__frames >= n + 3) { n = window.__frames; card.packet(); } requestAnimationFrame(tick); }; tick(); }
} else if (!live) {
  for (const b of scene) make(b, ${px});
  for (const b of scene) make(b, ${small});
}
window.ready = true;
</script>`;

// The clock, when stepped: 1/60 s a frame until __run frames have passed.
const STEPPED = `(() => {
  let t = 1000;
  const raf = window.requestAnimationFrame.bind(window);
  window.__frames = 0; window.__run = Infinity;
  performance.now = () => t;
  window.requestAnimationFrame = (cb) => raf(() => { if (window.__frames < window.__run) { t += 1000 / 60; window.__frames++; } cb(t); });
})()`;
const COUNT = `(() => {
  window.__gl = { clears: 0, frames: 0 };
  const raf = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = (cb) => raf((t) => { window.__gl.frames++; cb(t); });
  const G = WebGL2RenderingContext.prototype, clear = G.clear;
  G.clear = function (b) { window.__gl.clears++; return clear.call(this, b); };
})()`;

const browser = await launch(here);
const { send, listeners } = browser;
async function tab(dev, code, stepped, query = "") {
  const { browserContextId } = await send("Target.createBrowserContext", { disposeOnDetach: true });
  const t = await tabIn(browser, browserContextId, dev, stepped ? STEPPED + ";" + COUNT : COUNT);
  const px = dev.touch ? 72 : 120, small = 28;
  listeners.add((msg) => {
    if (msg.sessionId !== t.s || msg.method !== "Fetch.requestPaused") return;
    const { requestId, request } = msg.params, p = new URL(request.url).pathname;
    const [body, type] = p === "/blobs.js" ? [code, "text/javascript"] : /^\/icons[\w-]*\.js$/.test(p) ? [fs.readFileSync(path.join(repo, path.dirname(FILE), p), "utf8"), "text/javascript"] : [PAGE(px, small), "text/html"];
    t.S("Fetch.fulfillRequest", { requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: type }], body: Buffer.from(body).toString("base64") });
  });
  await t.S("Fetch.enable", { patterns: [{ urlPattern: `${ORIGIN}/*` }] });
  await t.S("Page.navigate", { url: `${ORIGIN}/${query}` });
  while (!(await evaluate(t.S, "!!window.ready").catch(() => false))) await wait(100);
  return t;
}

// Idle on the real clock: redraws and main-thread CPU a second.
async function idle(dev, code, query = "") {
  const t = await tab(dev, code, false, query);
  await wait(2000);
  const t0 = await evaluate(t.S, "__gl.clears = __gl.frames = 0; performance.now()");
  const { events } = await traced(browser, t, () => wait(8000));
  const { clears, frames, t1 } = await evaluate(t.S, "({ clears: __gl.clears, frames: __gl.frames, t1: performance.now() })");
  const secs = (t1 - t0) / 1000, { xs, tops } = mainThread(events);
  const self = (n) => xs.filter((e) => e.name === n).reduce((a, e) => a + (e.tdur ?? e.dur) / 1000, 0) / secs;
  for (const e of t.errors) console.log(`    page error: ${e}`);
  await send("Target.closeTarget", { targetId: t.targetId });
  const n = xs.filter((e) => e.name === "Commit").length, main = tops.reduce((a, x) => a + x.cpu, 0) / secs;
  return { redraws: clears / secs, main, fps: frames / secs, frames: self("FireAnimationFrame"), commits: self("Commit"), commit: n ? self("Commit") * secs / n : 0, frame: n ? main * secs / n : 0 };
}

// Still blobs only, at rest: redraws in a second with nothing changing,
// then in half a second after one blob gains compaction dots and nothing
// else changes.
async function dots(dev, code) {
  const t = await tab(dev, code, false, "?still");
  await wait(2500);
  const quiet = await evaluate(t.S, "__gl.clears = 0; new Promise((r) => setTimeout(() => r(__gl.clears), 1000))");
  const after = await evaluate(t.S, `(() => { const s = sessions[0]; __gl.clears = 0; dress(s, s.mark ?? s.letter, s.hollow, 4);
    return new Promise((r) => setTimeout(() => r(__gl.clears), 500)); })()`);
  await send("Target.closeTarget", { targetId: t.targetId });
  return { quiet, after };
}

// The screen after each of `at` frames on the stepped clock, as PNG base64.
async function screens(dev, code, at, query = "") {
  const t = await tab(dev, code, true, query), shots = [];
  for (const n of at) {
    await evaluate(t.S, `window.__run = ${n}; 1`);
    while ((await evaluate(t.S, "window.__frames")) < n) await wait(20);
    // Frames on a stopped clock: nothing moves; a moved box draws them as of it.
    await evaluate(t.S, "blobs.moved(); 1");
    await wait(300);
    shots.push((await t.S("Page.captureScreenshot", { format: "png" })).data);
  }
  await send("Target.closeTarget", { targetId: t.targetId });
  return shots;
}

// Pixels differing between two PNGs, and the most a channel differs; and
// the two over each other with their difference, cut to what they draw, as
// PNG base64. Done in a page, which decodes PNGs.
async function compare(a, b) {
  const t = await tabIn(browser, (await send("Target.createBrowserContext", { disposeOnDetach: true })).browserContextId, DESKTOP, "");
  const r = await evaluate(t.S, `(async () => {
    const img = async (d) => { const i = new Image(); i.src = "data:image/png;base64," + d; await i.decode(); return i; };
    const [x, y] = [await img(${JSON.stringify(a)}), await img(${JSON.stringify(b)})], w = x.width, h = x.height;
    const g0 = new OffscreenCanvas(w, 2 * h).getContext("2d");
    g0.drawImage(x, 0, 0); g0.drawImage(y, 0, h);
    const p = g0.getImageData(0, 0, w, h).data, q = g0.getImageData(0, h, w, h).data, diff = new ImageData(w, h);
    // The box of what either draws on the page's background, a pixel's margin round it.
    let n = 0, n8 = 0, most = 0, l = w, t = h, r = 0, bt = 0;
    for (let i = 0; i < p.length; i += 4) {
      let m = 0, ink = false;
      for (let k = 0; k < 3; k++) { m = Math.max(m, Math.abs(p[i + k] - q[i + k])); if (p[i + k] !== p[k] || q[i + k] !== q[k]) ink = true; }
      if (m > 0) n++; if (m > 8) n8++; most = Math.max(most, m);
      if (ink) { const j = i / 4, px = j % w, py = (j - px) / w; l = Math.min(l, px); r = Math.max(r, px); t = Math.min(t, py); bt = Math.max(bt, py); }
      diff.data[i] = 255; diff.data[i + 1] = diff.data[i + 2] = 255 - Math.min(255, 4 * m); diff.data[i + 3] = 255;
    }
    // The two over each other, then their difference, cut to that box and
    // shown at 3x.
    if (r < l) { l = t = 0; r = w - 1; bt = h - 1; }
    l = Math.max(0, l - 8); t = Math.max(0, t - 8); r = Math.min(w - 1, r + 8); bt = Math.min(h - 1, bt + 8);
    const cw = r - l + 1, ch = bt - t + 1, Z = 3, c = new OffscreenCanvas(cw * Z, 3 * ch * Z), g = c.getContext("2d");
    const d = new OffscreenCanvas(w, h); d.getContext("2d").putImageData(diff, 0, 0);
    g.imageSmoothingEnabled = false;
    g.drawImage(x, l, t, cw, ch, 0, 0, cw * Z, ch * Z); g.drawImage(y, l, t, cw, ch, 0, ch * Z, cw * Z, ch * Z); g.drawImage(d, l, t, cw, ch, 0, 2 * ch * Z, cw * Z, ch * Z);
    const blob = await c.convertToBlob({ type: "image/png" }), bytes = new Uint8Array(await blob.arrayBuffer());
    let s = ""; for (let i = 0; i < bytes.length; i += 32768) s += String.fromCharCode(...bytes.subarray(i, i + 32768));
    return { n, n8, most, px: w * h, png: btoa(s) };
  })()`);
  await send("Target.closeTarget", { targetId: t.targetId });
  return r;
}

const AT = [30, 90, 240];
let failed = false;
for (const dev of [PHONE, DESKTOP]) {
  console.log(`${dev.name} (load ${load()})`);
  const shots = {};
  for (const [name, code] of Object.entries(versions)) {
    const r = await idle(dev, code);
    console.log(`  ${name}: idle, blob canvas redrawn ${r.redraws.toFixed(1)} a second; main thread ${r.main.toFixed(0)} ms CPU a second (animation frames ${r.frames.toFixed(0)}, commits ${r.commits.toFixed(0)}); a frame, ${r.frame.toFixed(1)} ms of main thread, ${r.commit.toFixed(1)} of it the commit`);
    if (name === "tree" && dev === PHONE) {
      const over = r.redraws > bar, heavy = r.commit > commitBar;
      if (over || heavy) failed = true;
      console.log(`  ${over ? "FAIL" : "PASS"}: the working tree's phone redraws ${r.redraws.toFixed(1)} a second, bar ${bar}`);
      console.log(`  ${heavy ? "FAIL" : "PASS"}: its commit takes ${r.commit.toFixed(1)} ms of the main thread a frame, bar ${commitBar}`);
    }
    const d = await dots(dev, code), drawn = d.after > 0;
    console.log(`  ${name}: still blobs redrawn ${d.quiet} times in a second at rest; ${d.after} in half a second after one gains dots${drawn ? "" : ": its dots are never drawn"}`);
    if (name === "tree" && !drawn) { failed = true; console.log("  FAIL: the working tree never draws a change in compaction dots alone"); }
    for (const [query, what] of [["?live", "agents at work in view"], ["?card", "and a card streaming"]]) {
      const l = await idle(dev, code, query);
      if (name === "tree" && dev === DESKTOP && query === "?live") {
        const over = l.fps > liveBar;
        if (over) failed = true;
        console.log(`  ${over ? "FAIL" : "PASS"}: the working tree's map of agents at work runs ${l.fps.toFixed(1)} animation frames a second, bar ${liveBar}`);
      }
      console.log(`  ${name}: ${what}, ${l.fps.toFixed(1)} animation frames a second, blob canvas redrawn ${l.redraws.toFixed(1)} a second; main thread ${l.main.toFixed(1)} ms CPU a second (animation frames ${l.frames.toFixed(1)}, commits ${l.commits.toFixed(1)}); a frame, ${l.frame.toFixed(2)} ms of main thread`);
    }
    shots[name] = { idle: await screens(dev, code, AT), card: await screens(dev, code, AT, "?card") };
  }
  const [x, y] = Object.keys(versions);
  for (const scene of ["idle", "card"]) for (const [j, n] of AT.entries()) {
    const d = await compare(shots[x][scene][j], shots[y][scene][j]);
    const file = path.join(out, `${dev.name}-${scene}-${n}-${x}-vs-${y}.png`);
    fs.writeFileSync(file, Buffer.from(d.png, "base64"));
    console.log(`  ${scene}, frame ${n}: ${x} vs ${y}: ${d.n} of ${d.px} pixels differ, ${d.n8} by more than 8 of 255, at most ${d.most}; ${path.relative(process.cwd(), file)}`);
  }
}
browser.close();
process.exit(failed ? 1 : 0);
