#!/usr/bin/env node
// Where the app's time goes when Max opens it and taps around, measured on
// the home brain, read-only.
//
//   node demos/app-perf/measure.mjs [--page DIR] [--only phone|desktop] [--runs N] [--no-steps] [--why] [--trace DIR]
//
// One headless Chromium. For a phone (390x844 at DPR 2, touch, CPU slowed
// 4x) and a desktop (1920x1080), in a fresh browser context: open the app
// cold, then again warm (same context, caches full), then tap around. The
// tab links to the brain as a tab does and hears its view, but says nothing:
// every websocket send is dropped, and every request but a GET refused, so
// the brain holds nothing new (a link with no records sent is stored
// nowhere: crates/substrate/src/view.rs, `Publisher`). With --page DIR the
// document and scripts come from DIR instead of the brain's build.
//
// It prints, per open: when the first paint, the view's arrival, its
// handling, the map's nodes and the first frame after them landed; the long
// tasks on the main thread (CPU time, which the box's load leaves alone) and
// what ran in them; the bytes by kind. Per tap: the input to its next paint
// (Event Timing), and the frames after it.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const here = path.dirname(new URL(import.meta.url).pathname);
const args = process.argv.slice(2);
const opt = (name, dflt) => { const i = args.indexOf(name); return i < 0 ? dflt : args[i + 1]; };
const pageDir = opt("--page", null) && path.resolve(opt("--page"));
const only = opt("--only", null), runs = +opt("--runs", 1);
const HOME = process.env.BRAIN ?? "https://localhost:4320";
process.env.NODE_TLS_REJECT_UNAUTHORIZED = "0";

const DOCUMENT = ["head.html", "base.css", "chrome.css", "map.css", "overlays.css", "card.css", "sheet.css", "compose.css", "phone.css", "body.html", "tail.html"];
// DIR's page goes under the brain's own build, which the tab checks against
// the brain's (`/wiring`): under any other it would reload itself.
const BUILD = (await (await fetch(`${HOME}/`)).text()).match(/\/page\/([0-9a-f]{16})\//)[1];
const documentHtml = pageDir && DOCUMENT.map((f) => fs.readFileSync(path.join(pageDir, f), "utf8")).join("").replaceAll("{build}", BUILD);

// ─── Chromium, over the DevTools protocol ──────────────────────────────────
function chrome() {
  if (process.env.CHROME) return process.env.CHROME;
  const cache = path.join(os.homedir(), ".cache/ms-playwright");
  const b = fs.readdirSync(cache).filter((d) => /^chromium-\d+$/.test(d)).sort((a, c) => c.split("-")[1] - a.split("-")[1]);
  return path.join(cache, b[0], "chrome-linux64/chrome");
}
const profile = fs.mkdtempSync(path.join(here, "chrome-profile.ignore-"));
const proc = spawn(chrome(), ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--ignore-certificate-errors",
  "--no-first-run", "--hide-scrollbars", "--disable-features=LocalNetworkAccessChecks", "--password-store=basic", ...(process.env.CHROME_FLAGS ?? "--disable-gpu --enable-unsafe-swiftshader").split(" ").filter(Boolean), "about:blank"], { stdio: "ignore" });
const cleanup = () => { try { proc.kill("SIGKILL"); } catch { /* gone */ } fs.rmSync(profile, { recursive: true, force: true }); };
process.on("exit", cleanup);
let port;
for (let i = 0; i < 600 && !port; i++) {
  await new Promise((r) => setTimeout(r, 100));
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
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
async function evaluate(S, expression) {
  const r = await S("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
  return r.result.value;
}

// What the page records about itself, from before its first script.
const PROBE = `(() => {
  const NOSTEPS = ${args.includes("--no-steps")};
  const T = window.__t = { marks: [], ws: [], long: [], paint: [], ev: [], dropped: 0 };
  const mark = window.__mark = (n, x) => T.marks.push({ n, t: performance.now(), ...x });
  const W = window.WebSocket;
  window.WebSocket = class extends W {
    constructor(u, p) { super(u, p); mark("ws open asked", { u: String(u).split("?")[0] }); this.addEventListener("open", () => mark("ws opened")); }
    send() { T.dropped++; }
    get onmessage() { return super.onmessage; }
    set onmessage(f) { super.onmessage = (m) => { if (NOSTEPS && T.ws.some((w) => w.kind === "View") && String(m.data).startsWith('{"Step')) return; const t0 = performance.now(); f.call(this, m); T.ws.push({ t0, t1: performance.now(), bytes: m.data?.length ?? 0, kind: String(m.data).slice(2, 6) }); }; }
  };
  new PerformanceObserver((l) => { for (const e of l.getEntries()) T.long.push({ t: e.startTime, d: e.duration }); }).observe({ type: "longtask", buffered: true });
  new PerformanceObserver((l) => { for (const e of l.getEntries()) T.paint.push({ n: e.name, t: e.startTime }); }).observe({ type: "paint", buffered: true });
  new PerformanceObserver((l) => { for (const e of l.getEntries()) T.ev.push({ n: e.name, t: e.startTime, d: e.duration, proc: e.processingEnd - e.processingStart, delay: e.processingStart - e.startTime }); }).observe({ type: "event", durationThreshold: 16, buffered: true });
  const seen = new MutationObserver(() => {
    const n = document.getElementById("nodes");
    if (n && n.childElementCount > 0) { seen.disconnect(); mark("nodes in DOM", { count: n.childElementCount }); requestAnimationFrame(() => setTimeout(() => mark("nodes painted"))); }
  });
  seen.observe(document, { childList: true, subtree: true });
  // Frames, from rAF, from now on.
  T.frames = []; (function f(t) { T.frames.push(t); requestAnimationFrame(f); })(performance.now());
})()`;

async function tabIn(contextId, dev) {
  const { targetId } = await send("Target.createTarget", { url: "about:blank", browserContextId: contextId });
  const { sessionId: s } = await send("Target.attachToTarget", { targetId, flatten: true });
  const S = (m, p) => send(m, p, s);
  listeners.add(async (msg) => {
    if (msg.sessionId !== s || msg.method !== "Fetch.requestPaused") return;
    const { requestId, request } = msg.params, url = new URL(request.url);
    if (request.method !== "GET") return S("Fetch.failRequest", { requestId, errorReason: "BlockedByClient" });
    if (pageDir && url.origin === new URL(HOME).origin) {
      const body = (b, type) => S("Fetch.fulfillRequest", { requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: type }, { name: "Cache-Control", value: "public, max-age=31536000, immutable" }], body: Buffer.from(b).toString("base64") });
      const rel = url.pathname.startsWith(`/page/${BUILD}/`) && url.pathname.slice(`/page/${BUILD}/`.length);
      if (url.pathname === "/") return body(documentHtml, "text/html");
      if (rel && fs.existsSync(path.join(pageDir, rel))) return body(fs.readFileSync(path.join(pageDir, rel)), rel.endsWith(".js") ? "text/javascript" : rel.endsWith(".woff2") ? "font/woff2" : "application/octet-stream");
    }
    return S("Fetch.continueRequest", { requestId });
  });
  await S("Fetch.enable", { patterns: [{ urlPattern: "*" }] });
  await S("Page.addScriptToEvaluateOnNewDocument", { source: PROBE });
  await S("Emulation.setDeviceMetricsOverride", { width: dev.w, height: dev.h, deviceScaleFactor: dev.dpr, mobile: dev.touch });
  if (dev.touch) await S("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
  if (dev.cpu > 1) await S("Emulation.setCPUThrottlingRate", { rate: dev.cpu });
  await S("Page.enable");
  await S("Network.enable");
  await S("Runtime.enable");
  listeners.add((msg) => { if (msg.sessionId === s && msg.method === "Runtime.exceptionThrown") console.log("    page error:", msg.params.exceptionDetails.exception?.description?.split("\n")[0]); });
  return { S, s, targetId };
}

// ─── A trace of the main thread ────────────────────────────────────────────
const CATEGORIES = ["devtools.timeline", "disabled-by-default-devtools.timeline", "toplevel", ...(args.includes("--why") ? ["disabled-by-default-devtools.timeline.stack"] : [])];
async function traced(fn) {
  const events = [];
  const collect = (msg) => { if (msg.method === "Tracing.dataCollected") events.push(...msg.params.value); };
  listeners.add(collect);
  await send("Tracing.start", { traceConfig: { includedCategories: CATEGORIES, recordMode: "recordAsMuchAsPossible" }, transferMode: "ReportEvents" });
  const r = await fn();
  const done = new Promise((ok) => listeners.add(function l(m) { if (m.method === "Tracing.tracingComplete") { listeners.delete(l); ok(); } }));
  await send("Tracing.end");
  await done;
  listeners.delete(collect);
  return { r, events };
}
// A sampled JS profile of `fn`: the functions with the most self time.
async function profiled(S, fn) {
  await S("Profiler.enable");
  await S("Profiler.setSamplingInterval", { interval: 200 });
  await S("Profiler.start");
  const r = await fn();
  const { profile: p } = await S("Profiler.stop");
  const self = new Map(), byId = new Map(p.nodes.map((n) => [n.id, n]));
  const dts = p.timeDeltas;
  p.samples.forEach((id, i) => {
    const n = byId.get(id), f = n.callFrame;
    const k = `${f.functionName || "(anon)"} ${f.url.split("/").pop()}:${f.lineNumber + 1}`;
    self.set(k, (self.get(k) ?? 0) + (dts[i + 1] ?? 0) / 1000);
  });
  const parent = new Map();
  for (const n of p.nodes) for (const c of n.children ?? []) parent.set(c, n.id);
  const incl = new Map();
  p.samples.forEach((id, i) => {
    const seen = new Set();
    for (let x = id; x !== undefined; x = parent.get(x)) { const f = byId.get(x).callFrame; const k = `${f.functionName || "(anon)"} ${f.url.split("/").pop()}:${f.lineNumber + 1}`; if (!seen.has(k)) { seen.add(k); incl.set(k, (incl.get(k) ?? 0) + (dts[i + 1] ?? 0) / 1000); } }
  });
  return { r, incl, top: [...self].filter(([k]) => !/^\(idle\)|^\(program\)/.test(k)).sort((a, b) => b[1] - a[1]).slice(0, 14) };
}
// The tab's main thread's top-level tasks over 30 ms of CPU, each with the
// biggest things inside it: what a long task was.
function tasks(events, min = 30) {
  const names = new Map();
  for (const e of events) if (e.ph === "M" && e.name === "thread_name") names.set(`${e.pid}:${e.tid}`, e.args.name);
  const busy = (k) => events.filter((e) => `${e.pid}:${e.tid}` === k && e.ph === "X").reduce((s, e) => s + (e.tdur || 0), 0);
  const tid = [...names].filter(([, n]) => n === "CrRendererMain").map(([k]) => k).sort((a, b) => busy(b) - busy(a))[0];
  const xs = events.filter((e) => `${e.pid}:${e.tid}` === tid && e.ph === "X" && e.dur !== undefined).sort((a, b) => a.ts - b.ts || b.dur - a.dur);
  const tops = [];
  for (const e of xs) if ((e.name === "ThreadControllerImpl::RunTask" || e.name === "RunTask") && !(tops.length && e.ts < tops.at(-1).ts + tops.at(-1).dur)) tops.push(e);
  const nav = xs[0]?.ts ?? 0;
  const out = [];
  for (const t of tops) {
    const cpu = (t.tdur ?? t.dur) / 1000;
    if (cpu < min) continue;
    const inner = xs.filter((e) => e !== t && e.ts >= t.ts && e.ts + e.dur <= t.ts + t.dur && (e.tdur ?? e.dur) > 8000 && !/RunTask|^v8\.|V8\.|ProfileChunk/.test(e.name));
    const what = new Map();
    for (const e of inner) {
      const d = e.args?.data ?? {};
      const k = `${e.name}${d.functionName ? " " + d.functionName : ""}${d.url ? " " + d.url.split("/").pop() + (d.lineNumber ? ":" + d.lineNumber : "") : ""}`;
      what.set(k, Math.max(what.get(k) ?? 0, (e.tdur ?? e.dur) / 1000));
    }
    out.push({ ts: t.ts, cpu, wall: t.dur / 1000, what: [...what].sort((a, b) => b[1] - a[1]).slice(0, 5).map(([k, v]) => `${k} ${v.toFixed(0)}`).join(", ") });
  }
  // Self time by kind over the whole trace.
  const kinds = {};
  for (const e of xs) {
    if (!/^(EvaluateScript|v8\.compile|v8\.compileModule|FunctionCall|ParseHTML|UpdateLayoutTree|Layout|Paint|PrePaint|Layerize|ParseAuthorStyleSheet|EventDispatch|MinorGC|MajorGC|V8\.GC_.*|TimerFire|FireAnimationFrame|v8\.callFunction|RunMicrotasks|Commit|HitTest)$/.test(e.name)) continue;
    kinds[e.name] = (kinds[e.name] ?? 0) + (e.tdur ?? e.dur) / 1000;
  }
  return { tops: out, kinds, nav };
}

// Layout a script forced by reading it after a write, by where the script
// read it: the call that read it, and the one in the page that made it.
function forced(events) {
  const by = new Map();
  for (const e of events) {
    if (e.ph !== "X" || !/^(Layout|UpdateLayoutTree)$/.test(e.name)) continue;
    const st = e.args?.beginData?.stackTrace ?? e.args?.stackTrace;
    if (!st?.length) continue;
    const at = (f) => `${f.functionName || "(anon)"} ${f.url.split("/").pop()}:${f.lineNumber + 1}`;
    const ours = st.find((f) => /\/page\//.test(f.url) && !/base\.js$/.test(f.url)) ?? st[0];
    const k = `${e.name} ${at(st[0])}${ours === st[0] ? "" : ` from ${at(ours)}`}`;
    const b = by.get(k) ?? by.set(k, { n: 0, ms: 0 }).get(k);
    b.n++; b.ms += (e.tdur ?? e.dur) / 1000;
  }
  return [...by].sort((a, b) => b[1].ms - a[1].ms).slice(0, 10).map(([k, b]) => `${k} ×${b.n} ${b.ms.toFixed(0)}`);
}

// The longest tasks, and how many over 30 ms there were with what was in them.
function printTasks(tops) {
  const by = new Map();
  for (const t of tops) { const k = t.what.split(",").slice(0, 2).map((w) => w.replace(/ \d+$/, "")).join(","); const b = by.get(k) ?? by.set(k, { n: 0, cpu: 0, max: 0 }).get(k); b.n++; b.cpu += t.cpu; b.max = Math.max(b.max, t.cpu); }
  for (const [k, b] of [...by].sort((a, c) => c[1].cpu - a[1].cpu).slice(0, 6)) console.log(`    ${b.n} tasks, ${b.cpu.toFixed(0)} ms CPU, longest ${b.max.toFixed(0)}: ${k}`);
}

// ─── Opening the app ───────────────────────────────────────────────────────
async function open(tab, label) {
  const { S, s } = tab;
  const bytes = {};
  const sizes = new Map();
  const onNet = (msg) => {
    if (msg.sessionId !== s) return;
    if (msg.method === "Network.responseReceived") sizes.set(msg.params.requestId, { url: msg.params.response.url, type: msg.params.type, cached: msg.params.response.fromDiskCache || msg.params.response.fromMemoryCache });
    if (msg.method === "Network.loadingFinished") { const r = sizes.get(msg.params.requestId); if (r) r.bytes = msg.params.encodedDataLength; }
    if (msg.method === "Network.webSocketFrameReceived") { bytes.ws = (bytes.ws ?? 0) + msg.params.response.payloadData.length; bytes.wsFrames = (bytes.wsFrames ?? 0) + 1; }
  };
  listeners.add(onNet);
  const { r: { events }, top, incl } = await profiled(S, () => traced(async () => {
    await S("Page.navigate", { url: `${HOME}/` });
    // Until the map is drawn and the view handled, then a quiet second.
    for (let i = 0; i < 300; i++) {
      await wait(100);
      const ok = await evaluate(S, `!!(window.__t && __t.marks.some((m) => m.n === "nodes painted") && __t.ws.some((w) => w.bytes > 1000))`).catch(() => false);
      if (ok) break;
    }
    await wait(3000);
  }));
  listeners.delete(onNet);
  const T = await evaluate(S, `({ marks: __t.marks, ws: __t.ws, long: __t.long, paint: __t.paint, dropped: __t.dropped, nav: performance.getEntriesByType("navigation")[0]?.toJSON(), res: performance.getEntriesByType("resource").map((r) => ({ n: r.name.split("/").pop(), start: r.startTime, end: r.responseEnd, size: r.transferSize, body: r.decodedBodySize, type: r.initiatorType })) })`);
  for (const r of sizes.values()) { const k = r.cached ? "cached" : r.type; bytes[k] = (bytes[k] ?? 0) + (r.bytes ?? 0); }
  const { tops, kinds } = tasks(events);
  const at = (n) => T.marks.find((m) => m.n === n)?.t;
  const fcp = T.paint.find((p) => p.n === "first-contentful-paint")?.t;
  const view = T.ws.filter((w) => w.bytes > 1000);
  const lastLong = T.long.at(-1);
  const f = (x) => x === undefined ? "—" : x.toFixed(0);
  console.log(`  ${label}: first paint ${f(fcp)} ms; scripts done ${f(T.res.filter((r) => r.type === "script" || r.n.endsWith(".js")).reduce((m, r) => Math.max(m, r.end), 0))}; wasm ${f(T.res.find((r) => r.n === "tab.wasm")?.end)}; ws opened ${f(at("ws opened"))}; view arrived ${f(view[0]?.t0)} (${view.map((w) => (w.bytes / 1e6).toFixed(2) + " MB " + w.kind).join(", ")}), handled in ${f(view[0] && view[0].t1 - view[0].t0)}; nodes in DOM ${f(at("nodes in DOM"))}, painted ${f(at("nodes painted"))}; last long task ends ${f(lastLong && lastLong.t + lastLong.d)}; long tasks ${T.long.length} (${f(T.long.reduce((s, l) => s + l.d, 0))} ms)`);
  console.log(`    bytes: ${Object.entries(bytes).map(([k, v]) => `${k} ${k === "wsFrames" ? v : (v / 1e3).toFixed(0) + " kB"}`).join(", ")}; sends dropped ${T.dropped}`);
  console.log(`    main thread self ms: ${Object.entries(kinds).sort((a, b) => b[1] - a[1]).slice(0, 10).map(([k, v]) => `${k} ${v.toFixed(0)}`).join(", ")}`);
  printTasks(tops);
  console.log(`    JS self ms (sampled, wall): ${top.map(([k, v]) => `${k} ${v.toFixed(0)}`).join(", ")}`);
  return { fcp, T, tops };
}

// ─── Taps ──────────────────────────────────────────────────────────────────
async function tapAt(S, dev, x, y) {
  if (dev.touch) {
    await S("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y, id: 0, radiusX: 4, radiusY: 4, force: 1 }] });
    await wait(60);
    await S("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  } else {
    await S("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
    await S("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", buttons: 1, clickCount: 1 });
    await wait(60);
    await S("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", buttons: 0, clickCount: 1 });
  }
}
// One interaction: its events' input-to-paint, the frames for `ms` after,
// and the long tasks in it.
async function interaction(tab, dev, label, act, ms = 1500) {
  const { S } = tab;
  await evaluate(S, `__t.ev.length = 0; __t.long.length = 0; window.__t0 = performance.now(); 1`);
  const why = args.includes("--why");
  const { r: { events }, top, incl } = await (why ? (f) => profiled(S, f) : async (f) => ({ r: await f() }))(() => traced(async () => { await act(); await wait(ms); }));
  if (opt("--trace", null)) fs.writeFileSync(path.join(opt("--trace"), `${dev.name} ${label.split(":")[0].replace(/[^\w ]/g, "")}.json`), JSON.stringify({ traceEvents: events }));
  const r = await evaluate(S, `({ ev: __t.ev, long: __t.long, frames: __t.frames.filter((t) => t >= __t0), t0: __t0, marks: __t.marks.filter((m) => m.t >= __t0), ws: __t.ws.filter((w) => w.t0 >= __t0) })`);
  const dt = r.frames.slice(1).map((t, i) => t - r.frames[i]);
  const sorted = [...dt].sort((a, b) => a - b), q = (p) => sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))] ?? 0;
  const { tops } = tasks(events, 20);
  const ev = r.ev.filter((e) => /pointer|click|touch|key|mouse/.test(e.n)).sort((a, b) => b.d - a.d)[0];
  console.log(`  ${label}: input→next paint ${ev ? `${ev.d.toFixed(0)} ms (${ev.n}: delay ${ev.delay.toFixed(0)}, handlers ${ev.proc.toFixed(0)})` : "under 16 ms"}; frames ${dt.length}: median ${q(.5).toFixed(1)}, p95 ${q(.95).toFixed(1)}, max ${(sorted.at(-1) ?? 0).toFixed(0)} ms, over 25 ms ${dt.filter((d) => d > 25).length}; long tasks ${r.long.length}`);
  const steps = r.ws.filter((w) => w.kind === "Step");
  console.log(`    the brain's Steps heard: ${steps.length}, handled in ${steps.reduce((a, w) => a + w.t1 - w.t0, 0).toFixed(0)} ms (wall)`);
  printTasks(tops);
  const cpu = (n) => events.filter((e) => e.ph === "X" && e.name === n).reduce((a, e) => a + (e.tdur ?? e.dur) / 1000, 0);
  console.log(`    main thread: ${tasks(events, 0).tops.reduce((a, t) => a + t.cpu, 0).toFixed(0)} ms CPU in tasks; ${events.filter((e) => e.ph === "X" && e.name === "Commit").length} commits; layout ${cpu("Layout").toFixed(0)} ms, style ${cpu("UpdateLayoutTree").toFixed(0)} ms, paint ${cpu("Paint").toFixed(0)} ms`);
  if (why) {
    console.log(`    forced layout (ms CPU): ${forced(events).join("; ") || "none"}`);
    console.log(`    JS self ms (sampled, wall): ${top.map(([k, v]) => `${k} ${v.toFixed(0)}`).join(", ")}`);
    console.log(`    JS inclusive ms (sampled, wall): ${[...incl].filter(([k]) => /\.js:\d+$/.test(k)).sort((a, b) => b[1] - a[1]).slice(0, 24).map(([k, v]) => `${k} ${v.toFixed(0)}`).join(", ")}`);
  }
  return { ev, dt, tops };
}

const DEVICES = [
  { name: "phone", w: 390, h: 844, dpr: 2, touch: true, cpu: 4 },
  { name: "desktop", w: 1920, h: 1080, dpr: 1, touch: false, cpu: 1 },
];
const load = () => fs.readFileSync("/proc/loadavg", "utf8").split(" ").slice(0, 3).join(" ");

for (const dev of DEVICES.filter((d) => !only || d.name === only)) for (let run = 0; run < runs; run++) {
  console.log(`${dev.name} (load ${load()})`);
  const { browserContextId } = await send("Target.createBrowserContext", { disposeOnDetach: true });
  const tab = await tabIn(browserContextId, dev);
  await open(tab, "cold open");
  if (!args.includes("--bench")) await open(tab, "warm open");
  if (args.includes("--bench")) {
    const r = await evaluate(tab.S, `(async () => {
      const T = await import("/page/${BUILD}/tab.js"), M = await import("/page/${BUILD}/map.js"), D = await import("/page/${BUILD}/draw.js"), Cd = await import("/page/${BUILD}/card.js");
      const rows = [], took = [];
      let v = null;
      const orig = T.tab.view.bind(T.tab);
      T.tab.view = () => { const t0 = performance.now(), x = orig(); took.push(performance.now() - t0); if (x) v = x; return x; };
      for (let i = 0; i < 8; i++) {
        await new Promise((r) => setTimeout(r, 300));
        while (!v) await new Promise((r) => setTimeout(r, 50));
        const t = [performance.now()];
        t.push(t[0] + took.at(-1));
        M.takeView(v); t.push(performance.now());
        M.derive(Cd.openId); t.push(performance.now());
        M.layout(); t.push(performance.now());
        D.drawMap(); t.push(performance.now());
        D.render(); t.push(performance.now());
        rows.push(t.slice(1).map((x, j) => x - t[j]));
      }
      return rows;
    })()`);
    const names = ["tab.view()", "takeView", "derive", "layout", "drawMap", "render"];
    const min = names.map((_, j) => Math.min(...r.map((x) => x[j]))), med = names.map((_, j) => r.map((x) => x[j]).sort((a, b) => a - b)[4]);
    console.log(`  bench, ms min/median of 8 (load ${load()}): ${names.map((n, j) => `${n} ${min[j].toFixed(0)}/${med[j].toFixed(0)}`).join(", ")}; total ${min.reduce((a, b) => a + b, 0).toFixed(0)}`);
    await send("Target.closeTarget", { targetId: tab.targetId });
    continue;
  }
  if (args.includes("--idle")) {
    const { incl, top } = await profiled(tab.S, async () => { await evaluate(tab.S, `__t.ws.length = 0; __t.long.length = 0; 1`); await wait(8000); });
    const heard = await evaluate(tab.S, `({ ws: __t.ws, long: __t.long })`);
    const steps = heard.ws.filter((w) => w.kind === "Step");
    console.log(`  idle 8 s (load ${load()}): Steps ${steps.length} (${(steps.reduce((a, w) => a + w.bytes, 0) / 1e3).toFixed(0)} kB), handled in ${steps.reduce((a, w) => a + w.t1 - w.t0, 0).toFixed(0)} ms; long tasks ${heard.long.length} (${heard.long.reduce((a, l) => a + l.d, 0).toFixed(0)} ms)`);
    console.log(`    inclusive ms: ${[...incl].filter(([k]) => /^(\(anon\) tab|tabCall|down|view|persist|viewArrived|takeView|assemble|refresh|derive|layout|drawMap|drawEdges|drawNodes|render|settleLocal|parse|decode|liveArrived|positions|routes|frame blobs)/.test(k)).sort((a, b) => b[1] - a[1]).slice(0, 25).map(([k, v]) => `${k} ${v.toFixed(0)}`).join(", ")}`);
    console.log(`    self ms: ${top.map(([k, v]) => `${k} ${v.toFixed(0)}`).join(", ")}`);
    await send("Target.closeTarget", { targetId: tab.targetId });
    continue;
  }
  console.log(`  taps (load ${load()})`);
  const { S } = tab;
  // A node near the middle of the screen, then the card's own controls.
  const node = async () => evaluate(S, `(() => {
    const cs = [...document.querySelectorAll("#nodes > .node.big")].map((n) => ({ n, r: (n.querySelector(".hit") ?? n.querySelector(".name") ?? n).getBoundingClientRect() })).filter(({ r }) => r.width > 1 && r.x > 20 && r.y > 60 && r.x + r.width < innerWidth - 20 && r.y + r.height < innerHeight - 120);
    cs.sort((a, b) => Math.hypot(a.r.x - innerWidth / 2, a.r.y - innerHeight / 2) - Math.hypot(b.r.x - innerWidth / 2, b.r.y - innerHeight / 2));
    const c = cs[0]; return c && { x: c.r.x + c.r.width / 2, y: c.r.y + c.r.height / 2, id: c.n.getAttribute("href") ?? c.n.className };
  })()`);
  const at = await node();
  if (!at) { console.log("  no node to tap"); continue; }
  await interaction(tab, dev, `tap a node (${at.id}): card opens`, () => tapAt(S, dev, at.x, at.y), 2000);
  const box = await evaluate(S, `(() => { const b = [...document.querySelectorAll("#panel textarea")].find((b) => b.getBoundingClientRect().width > 0); if (!b) return null; const r = b.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  if (box) {
    await interaction(tab, dev, "tap the compose box", () => tapAt(S, dev, box.x, box.y), 800);
    // What the open card costs with nothing done, to set typing against.
    await interaction(tab, dev, "card open, idle 1.7 s", async () => {}, 1700);
    await interaction(tab, dev, "type 20 letters", async () => { for (const c of "hello there max abc ") { await S("Input.dispatchKeyEvent", { type: "keyDown", text: c, key: c }); await S("Input.dispatchKeyEvent", { type: "keyUp", key: c }); await wait(60); } }, 500);
  } else console.log("  no compose box in the card");
  await interaction(tab, dev, "Escape: card closes", () => S("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }), 1500);
  const at2 = await node();
  if (at2) await interaction(tab, dev, `tap another node (${at2.id})`, () => tapAt(S, dev, at2.x, at2.y), 2000);
  await send("Target.closeTarget", { targetId: tab.targetId });
}
ws.close();
cleanup();
process.exit(0);
