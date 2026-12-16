// One headless Chromium over the DevTools protocol, and what the app-perf
// demos read off its main thread. Shared by measure.mjs and deltas.mjs.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

export const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export const load = () => fs.readFileSync("/proc/loadavg", "utf8").split(" ").slice(0, 3).join(" ");
export const PHONE = { name: "phone", w: 390, h: 844, dpr: 2, touch: true, cpu: 4 };
export const DESKTOP = { name: "desktop", w: 1920, h: 1080, dpr: 1, touch: false, cpu: 1 };

function executable() {
  if (process.env.CHROME) return process.env.CHROME;
  const cache = path.join(os.homedir(), ".cache/ms-playwright");
  const b = fs.readdirSync(cache).filter((d) => /^chromium-\d+$/.test(d)).sort((a, c) => c.split("-")[1] - a.split("-")[1]);
  if (!b.length) throw new Error(`no Chromium in ${cache}: set CHROME to one`);
  return path.join(cache, b[0], "chrome-linux64/chrome");
}

// Chromium started with its profile in `dir`, killed and its profile
// removed when this process exits. Its GPU is SwiftShader, and it
// composites on it as a phone composites on its GPU: with --disable-gpu
// it would composite in software, reading every WebGL canvas back onto
// the main thread at each commit (40 ms a frame for a full-screen one on
// the phone slowed 4x, against 0.4 composited on the GPU). It rasters on
// the CPU: with SwiftShader's GPU raster, the raster time the demos read
// stays ~0.1 ms whatever the map draws. CHROME_FLAGS replaces the
// flags. `send(method, params, sessionId)`;
// `listeners` hear every event.
export async function launch(dir) {
  const profile = fs.mkdtempSync(path.join(dir, "chrome-profile.ignore-"));
  const proc = spawn(executable(), ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`,
    "--no-first-run", "--hide-scrollbars", "--disable-features=LocalNetworkAccessChecks", "--password-store=basic", ...(process.env.CHROME_FLAGS ?? "--use-angle=swiftshader --enable-unsafe-swiftshader --disable-gpu-rasterization").split(" ").filter(Boolean), "about:blank"], { stdio: "ignore" });
  const cleanup = () => { try { proc.kill("SIGKILL"); } catch { /* gone */ } fs.rmSync(profile, { recursive: true, force: true }); };
  process.on("exit", cleanup);
  let port;
  for (let i = 0; i < 600 && !port; i++) {
    await wait(100);
    try { port = fs.readFileSync(path.join(profile, "DevToolsActivePort"), "utf8").split("\n")[0]; } catch { /* not yet */ }
  }
  if (!port) throw new Error("Chromium did not open its DevTools port within a minute");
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
  return { send, listeners, close: () => { ws.close(); cleanup(); } };
}

export async function evaluate(S, expression) {
  const r = await S("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
  return r.result.value;
}

// A tab in browser context `contextId`, emulating device `dev`, with
// `init` run before each document's first script. `errors` collects what
// the page throws or logs as an error.
export async function tabIn({ send, listeners }, contextId, dev, init) {
  const { targetId } = await send("Target.createTarget", { url: "about:blank", browserContextId: contextId });
  const { sessionId: s } = await send("Target.attachToTarget", { targetId, flatten: true });
  const S = (m, p) => send(m, p, s);
  const errors = [];
  listeners.add((msg) => {
    if (msg.sessionId !== s) return;
    if (msg.method === "Runtime.exceptionThrown") errors.push(msg.params.exceptionDetails.exception?.description?.split("\n")[0] ?? msg.params.exceptionDetails.text);
    if (msg.method === "Runtime.consoleAPICalled" && msg.params.type === "error") errors.push(msg.params.args.map((a) => a.value ?? a.description).join(" ").slice(0, 400));
  });
  await S("Page.addScriptToEvaluateOnNewDocument", { source: init });
  await S("Emulation.setDeviceMetricsOverride", { width: dev.w, height: dev.h, deviceScaleFactor: dev.dpr, mobile: dev.touch });
  if (dev.touch) await S("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
  if (dev.cpu > 1) await S("Emulation.setCPUThrottlingRate", { rate: dev.cpu });
  await S("Page.enable");
  await S("Runtime.enable");
  return { S, s, targetId, errors };
}

// A trace of the browser while `fn` runs, with `more` categories.
const CATEGORIES = ["devtools.timeline", "disabled-by-default-devtools.timeline", "toplevel"];
export async function traced({ send, listeners }, fn, more = []) {
  const events = [];
  const collect = (msg) => { if (msg.method === "Tracing.dataCollected") events.push(...msg.params.value); };
  listeners.add(collect);
  await send("Tracing.start", { traceConfig: { includedCategories: [...CATEGORIES, ...more], recordMode: "recordAsMuchAsPossible" }, transferMode: "ReportEvents" });
  const r = await fn();
  const done = new Promise((ok) => listeners.add(function l(m) { if (m.method === "Tracing.tracingComplete") { listeners.delete(l); ok(); } }));
  await send("Tracing.end");
  await done;
  listeners.delete(collect);
  return { r, events };
}

// The busiest renderer main thread's complete events, in time order, and
// its top-level tasks. `cpu` is thread time (`tdur`), which the box's load
// leaves alone; `wall` its duration.
export function mainThread(events) {
  const names = new Map();
  for (const e of events) if (e.ph === "M" && e.name === "thread_name") names.set(`${e.pid}:${e.tid}`, e.args.name);
  const busy = (k) => events.filter((e) => `${e.pid}:${e.tid}` === k && e.ph === "X").reduce((s, e) => s + (e.tdur || 0), 0);
  const tid = [...names].filter(([, n]) => n === "CrRendererMain").map(([k]) => k).sort((a, b) => busy(b) - busy(a))[0];
  const all = events.filter((e) => `${e.pid}:${e.tid}` === tid);
  const xs = all.filter((e) => e.ph === "X" && e.dur !== undefined).sort((a, b) => a.ts - b.ts || b.dur - a.dur);
  const tops = [];
  for (const e of xs) if ((e.name === "ThreadControllerImpl::RunTask" || e.name === "RunTask") && !(tops.length && e.ts < tops.at(-1).ts + tops.at(-1).dur)) tops.push(e);
  return { all, xs, tops: tops.map((t) => ({ ts: t.ts, end: t.ts + t.dur, cpu: (t.tdur ?? t.dur) / 1000, wall: t.dur / 1000, e: t })) };
}
