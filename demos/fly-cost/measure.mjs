#!/usr/bin/env node
// What a node tap costs the page's main thread on a phone: the card opening
// and the map's fly around it, on the home brain's map, read-only.
//
//   node demos/fly-cost/measure.mjs [--page DIR] [--view FILE] [--taps N] [--check] [--shots DIR]
//
// One headless Chromium, as a phone (390x844 at DPR 2, touch, its CPU
// slowed 4x), draws a view on the page in DIR (default: this clone's
// crates/face-web/src/page): the document and modules from DIR, the tab's
// wasm from the brain at $BRAIN (default https://localhost:4320) by its
// build, no websocket (one that never opens), and every request but a GET
// refused. The view is the brain's /view, fetched once and kept beside this
// file as view.ignore.json; --view FILE draws another.
//
// It taps N (default 6) nodes on screen in turn, as a finger does, each
// opening its card and closing it again. For each tap it prints, in
// main-thread CPU (the thread's own clock, which the box's load leaves
// alone): the longest task (the tap's own, which builds the card, or a
// frame's); the longest frame callback (the map's own work each frame of
// the fly: the nodes, the card and the lines moved); the longest frame's
// task, and where its time went; the map's lines in all (drawEdges). Then
// the frames' longest interval, how many a 60 Hz screen dropped, and the
// JS functions that took the most of the tap's CPU. --check fails unless
// every tap opened its card and every frame callback fits one 60 Hz frame
// of the CPU unslowed (67 ms slowed 4x).
// --shots DIR saves the map at rest, and after each card's fly open and
// its close.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const here = path.dirname(new URL(import.meta.url).pathname);
const args = process.argv.slice(2);
const opt = (name, dflt) => { const i = args.indexOf(name); return i < 0 ? dflt : args[i + 1]; };
const pageDir = path.resolve(opt("--page", path.join(here, "../../crates/face-web/src/page")));
const viewFile = opt("--view", path.join(here, "view.ignore.json"));
const taps = +opt("--taps", 6), check = args.includes("--check"), shots = opt("--shots", null);
const HOME = process.env.BRAIN ?? "https://localhost:4320";
// A frame callback at 4x slowed has to fit one 60 Hz frame of the CPU unslowed.
const CALLBACK = 4 * 1000 / 60;
process.env.NODE_TLS_REJECT_UNAUTHORIZED = "0";

if (!fs.existsSync(viewFile)) {
  const r = await fetch(`${HOME}/view`);
  if (!r.ok) throw new Error(`GET ${HOME}/view: ${r.status}`);
  fs.writeFileSync(viewFile, await r.text());
}
const view = fs.readFileSync(viewFile, "utf8");
// The document as the face joins it (crates/face-web/src/lib.rs, DOCUMENT).
const DOCUMENT = ["head.html", "base.css", "chrome.css", "map.css", "overlays.css", "card.css", "sheet.css", "compose.css", "phone.css", "body.html", "tail.html"];
const BUILD = "0000000000000000";
const documentHtml = DOCUMENT.map((f) => fs.readFileSync(path.join(pageDir, f), "utf8")).join("").replaceAll("{build}", BUILD);
const liveBuild = (await (await fetch(`${HOME}/`)).text()).match(/\/page\/([0-9a-f]{16})\//)[1];

// ─── Chromium, over the DevTools protocol ──────────────────────────────────
function chrome() {
  if (process.env.CHROME) return process.env.CHROME;
  const cache = path.join(os.homedir(), ".cache/ms-playwright");
  const b = fs.readdirSync(cache).filter((d) => /^chromium-\d+$/.test(d)).sort((a, c) => c.split("-")[1] - a.split("-")[1]);
  return path.join(cache, b[0], "chrome-linux64/chrome");
}
const profile = fs.mkdtempSync(path.join(here, "chrome-profile.ignore-"));
const proc = spawn(chrome(), ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--ignore-certificate-errors",
  "--no-first-run", "--hide-scrollbars", "--password-store=basic", "--disable-gpu", "--enable-unsafe-swiftshader",
  "--disable-features=LocalNetworkAccessChecks", "about:blank"], { stdio: "ignore" });
const cleanup = () => { try { proc.kill("SIGKILL"); } catch { /* gone */ } fs.rmSync(profile, { recursive: true, force: true }); };
process.on("exit", cleanup);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
let port;
for (let i = 0; i < 600 && !port; i++) {
  await wait(100);
  try { port = +fs.readFileSync(path.join(profile, "DevToolsActivePort"), "utf8").split("\n")[0]; } catch { /* not yet */ }
}
if (!port) throw new Error(`Chromium (${chrome()}) did not open its DevTools port within a minute`);
const ws = new WebSocket((await (await fetch(`http://127.0.0.1:${port}/json/version`)).json()).webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r, { once: true }));
let nextId = 0;
const pending = new Map(), listeners = new Set();
ws.addEventListener("message", (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id !== undefined) { const p = pending.get(msg.id); pending.delete(msg.id); msg.error ? p.no(new Error(`${p.method}: ${msg.error.message}`)) : p.ok(msg.result); }
  else for (const l of listeners) l(msg);
});
const send = (method, params = {}, sessionId) => new Promise((ok, no) => { const id = nextId++; pending.set(id, { ok, no, method }); ws.send(JSON.stringify({ id, method, params, sessionId })); });

const { targetId } = await send("Target.createTarget", { url: "about:blank" });
const { sessionId: s } = await send("Target.attachToTarget", { targetId, flatten: true });
const S = (m, p) => send(m, p, s);
async function evaluate(expression) {
  const r = await S("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
  return r.result.value;
}
listeners.add(async (msg) => {
  if (msg.sessionId !== s || msg.method !== "Fetch.requestPaused") return;
  const { requestId, request } = msg.params, url = new URL(request.url), prefix = `/page/${BUILD}/`;
  const file = url.pathname.startsWith(prefix) && path.join(pageDir, url.pathname.slice(prefix.length));
  const body = (bytes, type) => S("Fetch.fulfillRequest", { requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: type }], body: Buffer.from(bytes).toString("base64") });
  if (request.method !== "GET" || url.pathname === "/view") return S("Fetch.failRequest", { requestId, errorReason: "BlockedByClient" });
  if (url.pathname === "/") return body(documentHtml, "text/html");
  if (file && fs.existsSync(file)) return body(fs.readFileSync(file), file.endsWith(".js") ? "text/javascript" : "application/octet-stream");
  if (url.pathname.startsWith(prefix)) return S("Fetch.continueRequest", { requestId, url: `${HOME}/page/${liveBuild}/${url.pathname.slice(prefix.length)}` });
  return S("Fetch.continueRequest", { requestId });
});
listeners.add((msg) => { if (msg.sessionId === s && msg.method === "Runtime.exceptionThrown") console.log("page error:", msg.params.exceptionDetails.exception?.description?.split("\n")[0]); });
await S("Fetch.enable", { patterns: [{ urlPattern: "*" }] });
await S("Page.addScriptToEvaluateOnNewDocument", { source: "window.WebSocket = class extends EventTarget { static OPEN = 1; readyState = 0; send() {} close() {} };" });
// No WebGL, so no session blobs: headless draws their canvas in software
// and reads it back each frame, which a phone's GPU never does.
await S("Page.addScriptToEvaluateOnNewDocument", { source: "{ const get = HTMLCanvasElement.prototype.getContext; HTMLCanvasElement.prototype.getContext = function (t, ...a) { return t === 'webgl2' ? null : get.call(this, t, ...a); }; }" });
await S("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
await S("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
await S("Page.enable");
await S("Runtime.enable");
await S("Profiler.enable");
await S("Page.navigate", { url: `${HOME}/` });
await wait(2500);
await evaluate(`(async () => {
  const M = await import("/page/${BUILD}/map.js"), D = await import("/page/${BUILD}/draw.js"), K = await import("/page/${BUILD}/card.js");
  Object.assign(window, { M, D, K });
  { const v = ${view.trim()}; M.forgetRows(); M.takeChange({ as_of: v.as_of, set: Object.entries(v.rows), gone: [] }); }
  await D.refresh();
  await new Promise((r) => setTimeout(r, 2000));
})()`);
await S("Emulation.setCPUThrottlingRate", { rate: 4 });

// ─── The taps ──────────────────────────────────────────────────────────────
// Nodes wholly on screen, away from its edges, spread over it: their centres.
const targets = await evaluate(`[...D.nodeEls].map(([id, a]) => [id, a.querySelector(".hit") ? a.querySelector(".hit").getBoundingClientRect() : null])
  .filter(([, r]) => r && r.width && r.left > 20 && r.right < innerWidth - 20 && r.top > 80 && r.bottom < innerHeight - 80)
  .map(([id, r]) => ({ id, x: r.left + r.width / 2, y: r.top + r.height / 2 }))`);
const step = Math.max(1, Math.floor(targets.length / taps)), chosen = targets.filter((_, i) => i % step === 0).slice(0, taps);
if (!chosen.length) throw new Error("no node on screen to tap");

// A node's centre on screen once the map has settled from the last close
// (the camera may have moved it), or null if it is gone.
async function settled(id) {
  let was = null;
  for (let i = 0; i < 50; i++) {
    const r = await evaluate(`location.hash ? null : D.nodeEls.get(${JSON.stringify(id)})?.querySelector(".hit")?.getBoundingClientRect().toJSON() ?? null`);
    if (r && was && r.x === was.x && r.y === was.y) return { x: r.x + r.width / 2, y: r.y + r.height / 2 };
    was = r;
    await wait(100);
  }
  return null;
}
const CATEGORIES = ["devtools.timeline", "disabled-by-default-devtools.timeline", "toplevel"];
async function tap(t) {
  Object.assign(t, await settled(t.id));
  await evaluate(`window.__f = []; (function f(n) { if (window.__f) { window.__f.push(n); requestAnimationFrame(f); } })(performance.now()); 1`);
  const events = [];
  const collect = (msg) => { if (msg.method === "Tracing.dataCollected") events.push(...msg.params.value); };
  listeners.add(collect);
  await send("Tracing.start", { traceConfig: { includedCategories: CATEGORIES, recordMode: "recordAsMuchAsPossible" }, transferMode: "ReportEvents" });
  await S("Profiler.setSamplingInterval", { interval: 200 });
  await S("Profiler.start");
  const t0 = await evaluate("performance.now()");
  await S("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: t.x, y: t.y, id: 0, radiusX: 4, radiusY: 4, force: 1 }] });
  await wait(60);
  await S("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await wait(1500);
  const opened = await evaluate(`[location.hash, window.__f.splice(0)]`);
  if (shots) await shot(`${t.id}.png`);
  const { profile: prof } = await S("Profiler.stop");
  const done = new Promise((r) => listeners.add(function l(m) { if (m.method === "Tracing.tracingComplete") { listeners.delete(l); r(); } }));
  await send("Tracing.end");
  await done;
  listeners.delete(collect);
  await evaluate("window.__f = null; K.closeNode(); 1");
  await wait(1200);
  if (shots) await shot(`${t.id}-closed.png`);
  // The fly: the frames after the touch ended, while anything moved.
  const frames = opened[1].filter((n) => n > t0 + 60);
  const gaps = frames.slice(1).map((n, i) => n - frames[i]).slice(0, 30);
  return { id: t.id, opened: opened[0] === `#${t.id}`, ...longestTask(events), ...hot(prof), worst: Math.max(...gaps), dropped: gaps.reduce((d, g) => d + Math.max(0, Math.round(g / (1000 / 60)) - 1), 0) };
}
// The longest task on this tab's main thread, by thread time.
function longestTask(events) {
  const names = new Map();
  for (const e of events) if (e.ph === "M" && e.name === "thread_name") names.set(`${e.pid}:${e.tid}`, e.args.name);
  const mains = [...names].filter(([, n]) => n === "CrRendererMain").map(([k]) => k);
  const tasks = (k) => events.filter((e) => `${e.pid}:${e.tid}` === k && e.ph === "X" && e.name === "RunTask");
  const busy = (k) => tasks(k).reduce((a, e) => a + (e.tdur ?? e.dur), 0);
  const tid = mains.sort((a, b) => busy(b) - busy(a))[0];
  const all = tasks(tid), ms = (e) => (e.tdur ?? e.dur) / 1000;
  const raf = events.filter((e) => `${e.pid}:${e.tid}` === tid && e.name === "FireAnimationFrame");
  const frameTasks = all.filter((t) => raf.some((f) => f.ts >= t.ts && f.ts < t.ts + t.dur));
  const longest = frameTasks.sort((a, b) => ms(b) - ms(a))[0];
  return { task: Math.max(0, ...all.map(ms)), raf: Math.max(0, ...raf.filter((e) => e.ph === "X").map(ms)), frame: longest ? ms(longest) : 0, inFrame: longest ? within(events.filter((e) => `${e.pid}:${e.tid}` === tid), longest) : "" };
}
// Where a task's time went: each event's own thread time inside it, by name.
function within(events, t) {
  const xs = events.filter((e) => e.ph === "X" && e.dur !== undefined && e.ts >= t.ts && e.ts + e.dur <= t.ts + t.dur).sort((a, b) => a.ts - b.ts || b.dur - a.dur);
  const own = new Map(), stack = [];
  for (const e of xs) {
    while (stack.length && stack.at(-1).ts + stack.at(-1).dur <= e.ts) stack.pop();
    const up = stack.at(-1);
    if (up) own.set(up.name, (own.get(up.name) ?? 0) - (e.tdur ?? e.dur));
    own.set(e.name, (own.get(e.name) ?? 0) + (e.tdur ?? e.dur));
    stack.push(e);
  }
  return [...own].filter(([, v]) => v > 2000).sort((a, b) => b[1] - a[1]).slice(0, 4).map(([k, v]) => `${k} ${(v / 1000).toFixed(0)}`).join(", ");
}
// The functions with the most self time, in ms, with where they are, and
// the time inside the map's drawing of its lines.
function hot(prof) {
  const parent = new Map();
  for (const n of prof.nodes) for (const c of n.children ?? []) parent.set(c, n.id);
  let edges = 0;
  const self = new Map(), byNode = new Map(prof.nodes.map((n) => [n.id, n]));
  prof.samples.forEach((id, i) => {
    const f = byNode.get(id).callFrame, dt = (prof.timeDeltas[i + 1] ?? 0) / 1000;
    for (let n = id; n !== undefined; n = parent.get(n)) if (byNode.get(n).callFrame.functionName === "drawEdges") { edges += dt; break; }
    if (!f.url.includes("/page/")) return;
    const k = `${f.functionName || "(anon)"} ${f.url.split("/").pop()}:${f.lineNumber + 1}`;
    self.set(k, (self.get(k) ?? 0) + dt);
  });
  return { edges, top: [...self].sort((a, b) => b[1] - a[1]).slice(0, 4).map(([k, v]) => `${k} ${v.toFixed(0)}`).join(", ") };
}

async function shot(name) {
  fs.mkdirSync(shots, { recursive: true });
  fs.writeFileSync(path.join(shots, name), Buffer.from((await S("Page.captureScreenshot", { format: "png" })).data, "base64"));
}
if (shots) await shot("rest.png");
console.log(`page ${pageDir}, ${chosen.length} taps, phone 390x844@2, CPU 4x; load ${fs.readFileSync("/proc/loadavg", "utf8").split(" ").slice(0, 3).join(" ")} on ${os.cpus().length} cores`);
const results = [];
for (const t of chosen) {
  const r = await tap(t);
  results.push(r);
  console.log(`${r.id} ${r.opened ? "opened" : "NOT OPENED"}
  longest task ${r.task.toFixed(0)} ms, longest frame callback ${r.raf.toFixed(0)} ms, longest frame ${r.frame.toFixed(0)} ms (${r.inFrame}), the lines ${r.edges.toFixed(0)} ms in all
  frames: longest interval ${r.worst.toFixed(0)} ms, ${r.dropped} dropped; hottest: ${r.top}`);
}
const worst = Math.max(...results.map((r) => r.raf));
const ok = results.every((r) => r.opened) && worst < CALLBACK;
console.log(`longest frame callback ${worst.toFixed(0)} ms (bar ${CALLBACK.toFixed(0)}), longest task ${Math.max(...results.map((r) => r.task)).toFixed(0)} ms: ${ok ? "pass" : "FAIL"}`);
ws.close();
process.exit(check && !ok ? 1 : 0);
