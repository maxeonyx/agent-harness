#!/usr/bin/env node
// How smoothly the map pans and zooms, measured on the home brain's map.
//
//   node demos/map-smooth/frames.mjs [--page DIR] [--view FILE] [--out FILE] [--only NAME] [--check] [--blobs] [--shots DIR]
//
// It needs a brain answering at $BRAIN (default https://localhost:4320,
// the home brain), read-only: its /view once (saved beside this file as
// view.ignore.json and reused; --view FILE draws another), and its tab's
// wasm, by its build. And Playwright's Chromium (~/.cache/ms-playwright),
// or $CHROME.
//
// It draws the view on the page in DIR (default: this clone's
// crates/face-web/src/page) in one headless Chromium: the document and
// modules come from DIR, the websocket never opens, and every request but
// a GET is refused. Then it drives the map as a finger or a mouse does,
// through Chromium's input (so the page's own handlers run): a drag, a
// fling that coasts, a pinch (phone) or the wheel (desktop), at the zoom
// that shows the whole map and zoomed in, on a phone (390x844 at DPR 2,
// touch, its CPU slowed 4x and 6x) and a desktop (1920x1080); and on the
// phone a zoom out from close in, for the tiles kept once it rests. For
// each it prints the frames' intervals (median, 95th percentile, longest,
// and how many frames a 60 Hz screen dropped), the main thread's work per
// frame by kind and its long tasks, from a trace. With --check it fails
// unless every gesture holds the bars in "The bars" below. --out writes
// every frame's interval as JSON, for a chart. --shots DIR measures nothing
// and saves each gesture's screen at rest before it and after it.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const here = path.dirname(new URL(import.meta.url).pathname);
const repo = path.resolve(here, "../..");
const args = process.argv.slice(2);
const opt = (name, dflt) => { const i = args.indexOf(name); return i < 0 ? dflt : args[i + 1]; };
const pageDir = path.resolve(opt("--page", path.join(repo, "crates/face-web/src/page")));
const viewFile = opt("--view", path.join(here, "view.ignore.json"));
const shots = opt("--shots", null), out = opt("--out", null), only = opt("--only", null), check = args.includes("--check"), blobs = args.includes("--blobs");
const HOME = process.env.BRAIN ?? "https://localhost:4320";

if (!fs.existsSync(viewFile)) {
  process.env.NODE_TLS_REJECT_UNAUTHORIZED = "0";
  const r = await fetch(`${HOME}/view`);
  if (!r.ok) throw new Error(`GET ${HOME}/view: ${r.status}`);
  fs.writeFileSync(viewFile, await r.text());
}
const view = fs.readFileSync(viewFile, "utf8");

// The document as the face joins it (crates/face-web/src/lib.rs, DOCUMENT).
const DOCUMENT = ["head.html", "base.css", "chrome.css", "map.css", "overlays.css", "card.css", "sheet.css", "compose.css", "phone.css", "body.html", "tail.html"];
const BUILD = "0000000000000000";
const documentHtml = DOCUMENT.map((f) => fs.readFileSync(path.join(pageDir, f), "utf8")).join("").replaceAll("{build}", BUILD).replace("</body>", `<style>${opt("--css", "")}</style></body>`);

// ─── Chromium, over the DevTools protocol ──────────────────────────────────
function chrome() {
  if (process.env.CHROME) return process.env.CHROME;
  const cache = path.join(os.homedir(), ".cache/ms-playwright");
  const b = fs.readdirSync(cache).filter((d) => /^chromium-\d+$/.test(d)).sort((a, c) => c.split("-")[1] - a.split("-")[1]);
  return path.join(cache, b[0], "chrome-linux64/chrome");
}
const profile = fs.mkdtempSync(path.join(here, "chrome-profile.ignore-"));
const proc = spawn(chrome(), ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--ignore-certificate-errors",
  "--no-first-run", "--hide-scrollbars", "--password-store=basic", ...(process.env.CHROME_FLAGS ?? "--disable-gpu --enable-unsafe-swiftshader").split(" ").filter(Boolean), "about:blank"], { stdio: "ignore" });
const cleanup = () => { try { proc.kill("SIGKILL"); } catch { /* gone */ } fs.rmSync(profile, { recursive: true, force: true }); };
process.on("exit", cleanup);
let port;
for (let i = 0; i < 600 && !port; i++) {
  await new Promise((r) => setTimeout(r, 100));
  try { port = fs.readFileSync(path.join(profile, "DevToolsActivePort"), "utf8").split("\n")[0]; } catch { /* not yet */ }
}
if (!port) throw new Error(`Chromium (${chrome()}) did not open its DevTools port within a minute`);
const { webSocketDebuggerUrl } = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
const ws = new WebSocket(webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r, { once: true }));
let nextId = 0;
const pending = new Map(), listeners = new Set();
ws.addEventListener("message", (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id !== undefined) { const p = pending.get(msg.id); pending.delete(msg.id); msg.error ? p.no(new Error(`${p.method}: ${msg.error.message}`)) : p.ok(msg.result); }
  else for (const l of listeners) l(msg);
});
const send = (method, params = {}, sessionId) => new Promise((ok, no) => {
  const id = ++nextId;
  pending.set(id, { ok, no, method });
  ws.send(JSON.stringify({ id, method, params, sessionId }));
});

// A tab at a size, on the page in DIR, with the view drawn.
async function open(dev) {
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  const { sessionId: s } = await send("Target.attachToTarget", { targetId, flatten: true });
  const S = (m, p) => send(m, p, s);
  listeners.add(async (msg) => {
    if (msg.sessionId !== s || msg.method !== "Fetch.requestPaused") return;
    const { requestId, request } = msg.params, url = new URL(request.url);
    const file = url.pathname.startsWith(`/page/${BUILD}/`) && path.join(pageDir, url.pathname.slice(`/page/${BUILD}/`.length));
    const body = (text, type) => S("Fetch.fulfillRequest", { requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: type }], body: Buffer.from(text).toString("base64") });
    if (request.method !== "GET" || url.pathname === "/view") return S("Fetch.failRequest", { requestId, errorReason: "BlockedByClient" });
    if (url.pathname === "/") return body(documentHtml, "text/html");
    if (file && fs.existsSync(file)) return body(fs.readFileSync(file), file.endsWith(".js") ? "text/javascript" : "application/octet-stream");
    // The tab's wasm, and whatever else the page has not got: the home brain's, by its build.
    if (url.pathname.startsWith(`/page/${BUILD}/`)) return S("Fetch.continueRequest", { requestId, url: `${HOME}/page/${await liveBuild()}/${url.pathname.slice(`/page/${BUILD}/`.length)}` });
    return S("Fetch.continueRequest", { requestId });
  });
  await S("Fetch.enable", { patterns: [{ urlPattern: "*" }] });
  // No link to the brain: a websocket that never opens.
  await S("Page.addScriptToEvaluateOnNewDocument", { source: "window.WebSocket = class extends EventTarget { static OPEN = 1; readyState = 0; send() {} close() {} };" });
  // Without --blobs, no WebGL, so the page draws no session blobs: here their
  // canvas is drawn in software and read back every frame, which a real GPU
  // never does, and it would hide the page's own frame time.
  if (!blobs) await S("Page.addScriptToEvaluateOnNewDocument", { source: "{ const get = HTMLCanvasElement.prototype.getContext; HTMLCanvasElement.prototype.getContext = function (t, ...a) { return t === 'webgl2' ? null : get.call(this, t, ...a); }; }" });
  await S("Emulation.setDeviceMetricsOverride", { width: dev.w, height: dev.h, deviceScaleFactor: dev.dpr, mobile: dev.touch });
  if (dev.touch) await S("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
  await S("Page.enable");
  await S("Page.bringToFront");
  await S("Runtime.enable");
  listeners.add((msg) => { if (msg.sessionId === s && msg.method === "Runtime.exceptionThrown") console.log("page error:", msg.params.exceptionDetails.exception?.description?.split("\n")[0]); });
  await S("Page.navigate", { url: `${HOME}/` });
  await new Promise((r) => setTimeout(r, 2500));
  await evaluate(S, `(async () => {
    const M = await import("/page/${BUILD}/map.js"), D = await import("/page/${BUILD}/draw.js"), C = await import("/page/${BUILD}/camera.js");
    Object.assign(window, { M, D, C });
    { const v = ${view.trim()}; M.forgetRows(); M.takeChange({ as_of: v.as_of, set: Object.entries(v.rows), gone: [] }); }
    await D.refresh();
    await new Promise((r) => setTimeout(r, 3000));
  })()`);
  return { S, targetId };
}
let live = null;
async function liveBuild() {
  process.env.NODE_TLS_REJECT_UNAUTHORIZED = "0";
  return live ??= (await (await fetch(`${HOME}/`)).text()).match(/\/page\/([0-9a-f]{16})\//)[1];
}
async function evaluate(S, expression) {
  const r = await S("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
  return r.result.value;
}

// ─── The gestures ──────────────────────────────────────────────────────────
const tick = () => new Promise((r) => setTimeout(r, 16));
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
// A finger's or a mouse's path: `at(u)` for u from 0 to 1 over `n` steps.
async function touch(S, n, at, { hold = 150, after = 300 } = {}) {
  const pts = (u) => at(u).map(([x, y], id) => ({ x, y, id, radiusX: 4, radiusY: 4, force: 1 }));
  await S("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: pts(0) });
  for (let i = 1; i <= n; i++) { await tick(); await S("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: pts(i / n) }); }
  await wait(hold);
  await S("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await wait(after);
}
async function mouse(S, n, at, { hold = 150, after = 300 } = {}) {
  const [[x0, y0]] = at(0);
  await S("Input.dispatchMouseEvent", { type: "mouseMoved", x: x0, y: y0 });
  await S("Input.dispatchMouseEvent", { type: "mousePressed", x: x0, y: y0, button: "left", buttons: 1, clickCount: 1 });
  let x = x0, y = y0;
  for (let i = 1; i <= n; i++) { await tick(); [[x, y]] = at(i / n); await S("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, button: "left", buttons: 1 }); }
  await wait(hold);
  await S("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", buttons: 0, clickCount: 1 });
  await wait(after);
}
// A drag of 400 px over a second, held still before it lets go: no coast.
// A fling: 300 px in 100 ms and let go, then its coast.
// Zoom: in by about 3x and back out, about the middle.
function gestures(dev) {
  const cx = dev.w / 2, cy = dev.h / 2, input = dev.touch ? touch : mouse;
  return {
    pan: (S) => input(S, 60, (u) => [[cx - 200 + 400 * u, cy - 100 + 200 * u]]),
    fling: (S) => input(S, 6, (u) => [[cx - 150 + 300 * u, cy]], { hold: 0, after: 1800 }),
    zoom: dev.touch
      ? (S) => touch(S, 60, (u) => { const d = 40 + 120 * Math.sin(Math.PI * u); return [[cx - d, cy - d], [cx + d, cy + d]]; })
      : async (S) => {
        for (let i = 0; i < 60; i++) { await tick(); await S("Input.dispatchMouseEvent", { type: "mouseWheel", x: cx, y: cy, deltaX: 0, deltaY: (i < 30 ? -25 : 25) }); }
        await wait(300);
      },
  };
}

// ─── One gesture, measured ─────────────────────────────────────────────────
// Every frame's interval from requestAnimationFrame, the long tasks, and a
// trace of the renderer's main thread.
const CATEGORIES = ["devtools.timeline", "disabled-by-default-devtools.timeline", "toplevel", "gpu", ...(process.env.DEBUG ? ["viz", "cc", "skia"] : [])];
async function measure(S, gesture) {
  await evaluate(S, `window.__f = { t: [] };
    (function f(t) { if (!window.__f.stop) { window.__f.t.push(t); requestAnimationFrame(f); } })(performance.now()); 1`);
  const events = [];
  const collect = (msg) => { if (msg.method === "Tracing.dataCollected") events.push(...msg.params.value); };
  listeners.add(collect);
  await send("Tracing.start", { traceConfig: { includedCategories: CATEGORIES, recordMode: "recordAsMuchAsPossible" }, transferMode: "ReportEvents" });
  await wait(100);
  const t0 = await evaluate(S, "performance.now()");
  await gesture(S);
  const f = await evaluate(S, "window.__f.stop = true; window.__f");
  const done = new Promise((r) => listeners.add(function l(m) { if (m.method === "Tracing.tracingComplete") { listeners.delete(l); r(); } }));
  await send("Tracing.end");
  await done;
  listeners.delete(collect);
  const ts = f.t.filter((t) => t >= t0);
  const dt = ts.slice(1).map((t, i) => t - ts[i]);
  return { dt, ...breakdown(events, ts.length - 1) };
}
// The renderer main thread's time, by kind, per frame: each event's own
// time, not its children's, so a layout a script forced counts as layout.
// It is the thread's CPU time, slowed as the device is: what the work takes
// on that device, which the box's load from other work leaves alone, as the
// frames' intervals it does not. So is a long task: one of 50 ms.
const KIND = {
  script: ["FunctionCall", "EvaluateScript", "EventDispatch", "FireAnimationFrame", "TimerFire", "v8.compile", "V8.Execute", "RunMicrotasks", "v8.callFunction", "v8.run"],
  style: ["UpdateLayoutTree", "RecalculateStyles", "ScheduleStyleRecalculation"],
  layout: ["Layout", "UpdateLayerTree", "HitTest"],
  paint: ["Paint", "PrePaint", "PaintImage", "Layerize"],
  composite: ["CompositeLayers", "Commit", "UpdateLayer"],
  // Waiting on another thread: the GPU process for the blobs' WebGL canvas
  // (software GL here, a phone's GPU there), or the compositor for a commit.
  // Counted apart from the page's own work, and no part of a long task.
  wait: ["CommandBufferProxyImpl::WaitForGetOffset", "CommandBufferProxyImpl::WaitForToken", "GLES2::ReadPixels", "LayerTreeHost::WaitForCommitCompletion"],
  gc: ["MinorGC", "MajorGC", "BlinkGC.AtomicPhase", "V8.GC_SCAVENGER", "V8.GC_MC_BACKGROUND_MARKING"],
};
const kindOf = new Map(Object.entries(KIND).flatMap(([k, ns]) => ns.map((n) => [n, k])));
function breakdown(events, frames) {
  const names = new Map();
  for (const e of events) if (e.ph === "M" && e.name === "thread_name") names.set(`${e.pid}:${e.tid}`, e.args.name);
  const main = [...names].filter(([, n]) => n === "CrRendererMain").map(([k]) => k);
  // The busiest renderer main thread is this tab's.
  const busy = (k) => events.filter((e) => `${e.pid}:${e.tid}` === k && e.ph === "X").reduce((s, e) => s + (e.dur || 0), 0);
  const tid = main.sort((a, b) => busy(b) - busy(a))[0];
  const xs = events.filter((e) => `${e.pid}:${e.tid}` === tid && e.ph === "X" && e.dur !== undefined).sort((a, b) => a.ts - b.ts || b.dur - a.dur);
  if (process.env.DEBUG) {
    const top = xs.filter((e) => (e.tdur ?? e.dur) > 40000);
    for (const t of top) console.log("  · long:", ((t.tdur ?? t.dur) / 1000).toFixed(0), t.name, xs.filter((e) => e.ts >= t.ts && e.ts < t.ts + t.dur && (e.tdur ?? e.dur) > 4000 && e !== t).map((e) => `${e.name} ${((e.tdur ?? e.dur) / 1000).toFixed(0)}${e.args?.data?.functionName ? " " + e.args.data.functionName : ""}${e.args?.data?.url ? " " + e.args.data.url.split("/").pop() + ":" + e.args.data.lineNumber : ""}`).join(", "));
  }
  const total = Object.fromEntries([...Object.keys(KIND), "other"].map((k) => [k, 0]));
  const raster = events.filter((e) => e.ph === "X" && e.name === "RasterTask").reduce((s, e) => s + (e.tdur ?? e.dur), 0);
  // Walk the nesting: each event's own time goes to its kind, or its parent's.
  const stack = [], selfs = new Map();
  const tops = [];
  for (const e of xs) {
    while (stack.length && stack.at(-1).end <= e.ts) stack.pop();
    const parent = stack.at(-1), kind = kindOf.get(e.name) ?? (parent ? parent.kind : e.name === "RunTask" ? "other" : null);
    if (!kind) continue;
    const t = (e.tdur ?? e.dur) / 1000, node = { end: e.ts + e.dur, kind, work: t };
    node.top = parent ? parent.top : node;
    if (kind === "wait" && parent?.kind !== "wait") node.top.work -= t;
    if (!parent) tops.push(node);
    if (process.env.DEBUG) { selfs.set(e.name, (selfs.get(e.name) ?? 0) + t); if (parent) selfs.set(parent.name, selfs.get(parent.name) - t); node.name = e.name; }
    if (parent) total[parent.kind] -= t;
    total[kind] += t;
    stack.push(node);
  }
  // Every thread's busy time, by its tasks: where a frame waits off the main thread.
  const threads = {};
  for (const e of events) if (e.ph === "X" && (e.name === "ThreadControllerImpl::RunTask" || e.name === "RunTask") && e.dur) {
    const n = names.get(`${e.pid}:${e.tid}`) ?? "?";
    threads[n] = (threads[n] ?? 0) + e.dur / 1000 / Math.max(1, frames);
  }
  if (process.env.DEBUG) {
    const ul = xs.filter((e) => e.name === "UpdateLayoutTree"), pt = xs.filter((e) => e.name === "Paint");
    console.log("  · restyles", ul.length, "elements each", (ul.reduce((s, e) => s + (e.args?.elementCount ?? 0), 0) / Math.max(1, ul.length)).toFixed(1), "; paints", pt.length, JSON.stringify([...new Set(pt.map((e) => JSON.stringify(e.args?.data?.clip ? { node: e.args.data.nodeId, layer: e.args.data.layerId } : e.args)))].slice(0, 6)));
  }
  if (process.env.DEBUG) console.log("  · main thread's own time, ms per frame:", [...selfs].sort((a, b) => b[1] - a[1]).slice(0, 12).map(([k, v]) => `${k} ${(v / Math.max(1, frames)).toFixed(1)}`).join(", "));
  if (process.env.DEBUG) {
    const gpu = new Map();
    for (const e of events) if (e.ph === "X" && e.dur && names.get(`${e.pid}:${e.tid}`) === "CrGpuMain") gpu.set(e.name, (gpu.get(e.name) ?? 0) + e.dur / 1000 / Math.max(1, frames));
    console.log("  · gpu events, ms per frame:", [...gpu].sort((a, b) => b[1] - a[1]).slice(0, 14).map(([k, v]) => `${k} ${v.toFixed(1)}`).join(", "));
  }
  if (process.env.DEBUG) console.log("  · threads, ms per frame:", Object.entries(threads).sort((a, b) => b[1] - a[1]).slice(0, 8).map(([k, v]) => `${k} ${v.toFixed(1)}`).join(", "));
  const per = Object.fromEntries(Object.entries({ ...total, raster: raster / 1000 }).map(([k, v]) => [k, Math.max(0, v) / Math.max(1, frames)]));
  return { per, long: tops.filter((n) => n.work >= 50).length };
}

// The tiles the browser holds for the page, in MB, from a memory dump.
async function tiles() {
  const events = [];
  const collect = (msg) => { if (msg.method === "Tracing.dataCollected") events.push(...msg.params.value); };
  listeners.add(collect);
  const done = new Promise((r) => listeners.add(function l(m) { if (m.method === "Tracing.tracingComplete") { listeners.delete(l); r(); } }));
  await send("Tracing.start", { traceConfig: { includedCategories: ["disabled-by-default-memory-infra"], memoryDumpConfig: { triggers: [] } }, transferMode: "ReportEvents" });
  await send("Tracing.requestMemoryDump", { deterministic: true, levelOfDetail: "detailed" });
  await send("Tracing.end");
  await done;
  listeners.delete(collect);
  return events.filter((e) => e.ph === "v").reduce((s, e) => s + parseInt(e.args?.dumps?.allocators?.["cc/tile_memory"]?.attrs?.size?.value ?? "0", 16), 0) / 1e6;
}

// ─── The bars ──────────────────────────────────────────────────────────────
// Each fails on a map that does work the camera need not, with the numbers
// it was set from (the PR that set them; no blobs, see --blobs). Each is in
// CPU time, which the box's load leaves alone, as it does not the frames'
// intervals, so none is on dropped frames.
// - A pan, a fling or a pinch starts and ends as a frame like any other: no
//   long task on a phone slowed 4x (main had one at its start or its rest).
// - A pinch on that phone keeps its frame's work small: at most 12 ms of
//   the main thread's a frame (it does 6 to 9, the pans 3 to 6).
// - The wheel moves the camera and nothing else: at most 1 ms of script a
//   frame (main's was 2.5, redrawing every line each step).
// - A pan or a fling draws nothing again: at most 2 ms of raster a frame
//   (main's was 2.5 to 6, as the map was drawn again once it rested).
// - Once a zoom out from close in has rested, the pictures drawn for the
//   close zoom are freed: at most 60 MB of tiles (main's 6).
const mainThread = (r) => Object.entries(r.work).reduce((s, [k, v]) => s + (["raster", "wait", "gc"].includes(k) ? 0 : v), 0);
const BARS = [
  { what: "long tasks", on: (r) => r.device === "phone 4x" && ["pan", "fling", "zoom"].includes(r.gesture), value: (r) => r.long, max: 0 },
  { what: "main thread ms a frame", on: (r) => r.device === "phone 4x" && r.gesture === "zoom", value: mainThread, max: 12 },
  { what: "script ms a frame", on: (r) => r.device === "desktop" && r.gesture === "zoom", value: (r) => r.work.script, max: 1 },
  { what: "raster ms a frame", on: (r) => r.device === "desktop" && ["pan", "fling"].includes(r.gesture), value: (r) => r.work.raster, max: 2 },
  { what: "MB of tiles", on: (r) => r.gesture === "zoom out", value: (r) => r.tileMB, max: 60 },
];
// The box's load only ever adds time, so with --check a gesture over a bar
// is measured again, up to three times, and each bar takes its best try.
const over = (tries) => BARS.filter((b) => b.on(tries[0]) && Math.min(...tries.map(b.value)) > b.max);

// ─── The runs ──────────────────────────────────────────────────────────────
const DEVICES = [
  { name: "phone 4x", w: 390, h: 844, dpr: 2, touch: true, cpu: 4 },
  { name: "phone 6x", w: 390, h: 844, dpr: 2, touch: true, cpu: 6 },
  { name: "desktop", w: 1920, h: 1080, dpr: 1, touch: false, cpu: 1 },
];
// The whole map in view, and zoomed in at the framing.
const ZOOMS = {
  overview: `(() => { const P = [...M.positions.values()]; const x0 = Math.min(...P.map((p) => p.x)), x1 = Math.max(...P.map((p) => p.x + p.w)), y0 = Math.min(...P.map((p) => p.y)), y1 = Math.max(...P.map((p) => p.y + p.h));
    const k = Math.max(.15, Math.min(1, innerWidth / (x1 - x0), innerHeight / (y1 - y0))); return { k, x: innerWidth / 2 - (x0 + x1) / 2 * k, y: innerHeight / 2 - (y0 + y1) / 2 * k }; })()`,
  "zoomed in": `(() => { const c = C.framing(); const k = 1.6; return { k, x: innerWidth / 2 - (innerWidth / 2 - c.x) * k, y: innerHeight / 2 - (innerHeight / 2 - c.y) * k }; })()`,
};
const SETTLE = +(process.env.SETTLE ?? 1500);
const results = [];
const pct = (a, p) => { const s = [...a].sort((x, y) => x - y); return s.length ? s[Math.min(s.length - 1, Math.floor(p * s.length))] : NaN; };
function show(r) {
  const w = Object.entries(r.work).filter(([, v]) => v >= .05).map(([k, v]) => `${k} ${v.toFixed(1)}`).join(", ");
  console.log(`  ${r.gesture.padEnd(5)} ${r.zoom.padEnd(9)}  frames ${String(r.frames).padStart(3)}  median ${r.median.toFixed(1).padStart(5)} ms  p95 ${r.p95.toFixed(1).padStart(5)}  max ${r.max.toFixed(0).padStart(4)}  dropped ${String(r.dropped).padStart(3)}  long tasks ${r.long}  per frame, ms: ${w}`);
}
for (const dev of DEVICES) {
  if (only && ![...Object.keys(ZOOMS).flatMap((z) => ["pan", "fling", "zoom"].map((g) => `${dev.name}, ${g}, ${z}`)), `${dev.name}, zoom out`].some((n) => n.includes(only))) continue;
  const { S, targetId } = await open(dev);
  const counts = await evaluate(S, `({ dom: document.querySelectorAll("*").length, svg: document.querySelectorAll("#edges *").length, nodes: M.positions.size, pathBytes: [...document.querySelectorAll("#edges path")].reduce((s, p) => s + (p.getAttribute("d") || "").length, 0) })`);
  console.log(`${dev.name}: ${counts.nodes} nodes on the map; ${counts.dom} elements, ${counts.svg} of them in the lines' SVG, whose paths hold ${(counts.pathBytes / 1e6).toFixed(2)} MB of path data`);
  await S("Emulation.setCPUThrottlingRate", { rate: dev.cpu });
  for (const [zoom, cam] of Object.entries(ZOOMS)) for (const [g, run] of Object.entries(gestures(dev))) {
    const name = `${dev.name}, ${g}, ${zoom}`;
    if (only && !name.includes(only)) continue;
    await evaluate(S, `(async () => { C.setFramed(false); await C.glide(${cam}, { T: 0 }); await new Promise((r) => setTimeout(r, ${SETTLE})); })()`);
    if (shots) {
      // The map at rest, and again once this gesture has come back to the same camera and rested.
      const shot = async (as) => fs.writeFileSync(path.join(shots, `${name.replaceAll(", ", "-").replaceAll(" ", "")}-${as}.png`), Buffer.from((await S("Page.captureScreenshot", { format: "png" })).data, "base64"));
      await shot("rest");
      await run(S);
      await wait(1000);
      await shot("after");
      continue;
    }
    const tries = [];
    do {
      if (tries.length) { console.log(`  (over ${over(tries).map((b) => b.what).join(", ")}: again)`); await evaluate(S, `(async () => { await C.glide(${cam}, { T: 0 }); await new Promise((r) => setTimeout(r, ${SETTLE})); })()`); }
      const m = await measure(S, run);
      const r = { name, device: dev.name, gesture: g, zoom, frames: m.dt.length, median: pct(m.dt, .5), p95: pct(m.dt, .95), max: Math.max(...m.dt),
        dropped: m.dt.reduce((s, d) => s + Math.max(0, Math.round(d / (1000 / 60)) - 1), 0), long: m.long, work: m.per, dt: m.dt };
      tries.push(r);
      show(r);
    } while (check && tries.length < 3 && over(tries).length);
    results.push({ ...tries.at(-1), tries });
  }
  // A pinch out from close in, a finger held so it rests only when let go:
  // once it has rested, the tiles the browser holds (it frees old ones a
  // few seconds late).
  if (dev.touch && !shots && (!only || `${dev.name}, zoom out`.includes(only))) {
    const to = (k) => `(async () => { const f = C.framing(); await C.glide({ k: ${k}, x: innerWidth / 2 - (innerWidth / 2 - f.x) * ${k} / f.k, y: innerHeight / 2 - (innerHeight / 2 - f.y) * ${k} / f.k }, { T: 0 }); })()`;
    await evaluate(S, to(3)); await wait(1500);
    await S("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: 30, y: dev.h - 150, id: 0 }] });
    for (const k of [2, 1.2, .6, .3, .15]) { await evaluate(S, to(k)); await wait(80); }
    await wait(500);
    await S("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    await wait(6000);
    const tileMB = await tiles();
    const r = { name: `${dev.name}, zoom out`, device: dev.name, gesture: "zoom out", zoom: "3 to .15", tileMB };
    results.push({ ...r, tries: [r] });
    console.log(`  zoom out from 3 to .15, 6 s after it rests: ${tileMB.toFixed(1)} MB of tiles`);
  }
  await send("Target.closeTarget", { targetId });
}
if (out) fs.writeFileSync(out, JSON.stringify(results));

let failed = 0;
if (check) for (const bar of BARS) for (const r of results.filter(bar.on)) {
  const v = Math.min(...r.tries.map(bar.value)), ok = v <= bar.max;
  if (!ok) failed++;
  console.log(`${ok ? "pass" : "FAIL"}  ${r.name}: ${bar.what} ${+v.toFixed(1)}, at most ${bar.max}`);
}
if (check) console.log(failed ? `${failed} over their bars` : "every gesture holds its bars");
ws.close();
cleanup();
process.exit(failed ? 1 : 0);
