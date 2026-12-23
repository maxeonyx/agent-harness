#!/usr/bin/env node
// Where the app's time goes when Max opens it and taps around, measured on
// the home brain, read-only.
//
//   node demos/app-perf/measure.mjs [--page DIR] [--only phone|desktop|relink] [--net none|phone|weak] [--runs N] [--no-steps] [--why] [--trace DIR] [--chat TASK]
//
// One headless Chromium. For a phone (390x844 at DPR 2, touch, CPU slowed
// 4x) and a desktop (1920x1080), in a fresh browser context: open the app
// cold, then again warm (same context, caches full), then tap around. The
// tab links to the brain as a tab does and hears its view, but says nothing:
// every websocket send is dropped but the two that carry no records, a `&hold`
// link's first frame (the rows the page holds) and what the page shows (its
// `Want`, without which the brain sends it no rows), and every request but a
// GET refused, so the brain holds nothing new (a link with no records sent is
// stored nowhere: crates/substrate/src/view.rs, `Publisher`). With --page DIR the
// document and scripts come from DIR instead of the brain's build. The tab
// reaches the brain through a proxy that carries it over --net's link
// (chromium.mjs `NETS`; default none, the box's loopback) and counts its
// bytes.
//
// It prints, per open: when the first paint, the view's arrival, its
// handling, the map's nodes and the first frame after them landed; the long
// tasks on the main thread (CPU time, which the box's load leaves alone) and
// what ran in them; the bytes by kind. Per tap: the input to its next paint
// (Event Timing), and the frames after it. With --chat TASK the first tap
// opens that chat: its node if it is on the screen, otherwise its hash (with
// no input, so no input to paint). Each open splits the page's scripts into
// their network (the last one's arrival), compile and evaluation.
//
// --only relink: Max's phone unlocked after more than 30 s. A phone tab
// opened over loopback (not measured) is hidden for 31 s while the brain
// goes on, then shown over --net's link, so it links afresh (tab.js,
// `visibilitychange`). From the show until 3 s after the new link's first
// rows are handled: the bytes up and down on the new link as they crossed
// it, down split by message kind (the live feed it forwards again is
// `Live`); the time until those rows were handled; the longest main-thread
// task. It fails over the budgets: down 200 kB, longest task 50 ms. The
// bytes up are the page's as it sent them, less its records, which are
// dropped, so what the brain would answer to those is not counted. The brain's work while hidden is whatever
// the home brain is doing: the run says how many Steps and Live pieces the
// hidden page heard.
//
// A profile takes about 2 min, a relink 1 to 2. A phone's bytes also cross the
// home machine's upload to Cloudflare, which no --net carries: about 22 Mbit/s,
// 55-65 ms to connect (measured 16 Dec 2026).
import fs from "node:fs";
import path from "node:path";
import { DESKTOP, evaluate, kb, launch, load, mainThread, netNamed, PHONE, quantile, tabIn as plainTab, throttled, traced as tracedIn, wait } from "./chromium.mjs";

const here = path.dirname(new URL(import.meta.url).pathname);
const args = process.argv.slice(2);
const opt = (name, dflt) => { const i = args.indexOf(name); return i < 0 ? dflt : args[i + 1]; };
const pageDir = opt("--page", null) && path.resolve(opt("--page"));
const only = opt("--only", null), runs = +opt("--runs", 1);
const HOME = process.env.BRAIN ?? "http://127.0.0.1:4320";
const NET = netNamed(opt("--net", "none"));
const link = await throttled(HOME, only === "relink" ? null : NET);
const BUDGET = { down: 200e3, longest: 50 };
const failures = [];

const DOCUMENT = ["head.html", "base.css", "chrome.css", "map.css", "overlays.css", "card.css", "sheet.css", "compose.css", "phone.css", "body.html", "tail.html"];
// DIR's page goes under the brain's own build, which the tab checks against
// the brain's (`/wiring`): under any other it would reload itself.
const BUILD = (await (await fetch(`${HOME}/`)).text()).match(/\/page\/([0-9a-f]{16})\//)[1];
const documentHtml = pageDir && DOCUMENT.map((f) => fs.readFileSync(path.join(pageDir, f), "utf8")).join("").replaceAll("{build}", BUILD);

const browser = await launch(here);
const { send, listeners } = browser;

// What the page records about itself, from before its first script.
const PROBE = `(() => {
  const NOSTEPS = ${args.includes("--no-steps")};
  const T = window.__t = { marks: [], ws: [], long: [], paint: [], ev: [], dropped: 0 };
  const mark = window.__mark = (n, x) => T.marks.push({ n, t: performance.now(), ...x });
  // Each socket numbered; what it hears, and what the page said, by socket.
  const W = window.WebSocket;
  T.socks = 0; T.sent = [];
  window.WebSocket = class extends W {
    constructor(u, p) { super(u, p); this.n = ++T.socks; this.hold = /[?&]hold(&|$)/.test(String(u)); mark("ws open asked", { u: String(u).split("?")[0] }); this.addEventListener("open", () => mark("ws opened")); }
    send(d) {
      const passed = (this.hold && !T.sent.some((s) => s.n === this.n)) || String(d).startsWith('{"Want"');
      T.sent.push({ n: this.n, bytes: d?.length ?? d?.byteLength ?? 0, passed });
      if (passed) super.send(d); else T.dropped++;
    }
    get onmessage() { return super.onmessage; }
    set onmessage(f) { super.onmessage = (m) => { if (NOSTEPS && T.viewed && String(m.data).startsWith('{"Step')) return; if (/^\{"(View|Step)/.test(String(m.data))) T.viewed = true; const t0 = performance.now(); f.call(this, m); T.ws.push({ n: this.n, t0, t1: performance.now(), bytes: m.data?.length ?? 0, kind: String(m.data).slice(2, 6) }); }; }
  };
  // Hidden as a locked phone's page is, while it goes on running.
  let hidden = false;
  Object.defineProperty(Document.prototype, "hidden", { get: () => hidden, configurable: true });
  Object.defineProperty(Document.prototype, "visibilityState", { get: () => (hidden ? "hidden" : "visible"), configurable: true });
  window.__hide = (h) => { hidden = h; document.dispatchEvent(new Event("visibilitychange", { bubbles: true })); };
  new PerformanceObserver((l) => { for (const e of l.getEntries()) T.long.push({ t: e.startTime, d: e.duration }); }).observe({ type: "longtask", buffered: true });
  new PerformanceObserver((l) => { for (const e of l.getEntries()) T.paint.push({ n: e.name, t: e.startTime }); }).observe({ type: "paint", buffered: true });
  new PerformanceObserver((l) => { for (const e of l.getEntries()) T.ev.push({ n: e.name, t: e.startTime, d: e.duration, proc: e.processingEnd - e.processingStart, delay: e.processingStart - e.startTime }); }).observe({ type: "event", durationThreshold: 16, buffered: true });
  const seen = new MutationObserver(() => {
    const n = document.getElementById("nodes");
    if (n && n.childElementCount > 0) { seen.disconnect(); mark("nodes in DOM", { count: n.childElementCount }); requestAnimationFrame(() => setTimeout(() => mark("nodes painted"))); }
  });
  seen.observe(document, { childList: true, subtree: true });
  // Frames, from rAF, until "still" is set: idle, the page's own frames are what is measured.
  T.frames = []; (function f(t) { T.frames.push(t); if (!T.still) requestAnimationFrame(f); })(performance.now());
  // The blobs' WebGL: canvas redraws (clears), and the blob program's draws and instances.
  T.gl = { clears: 0, draws: 0, blobs: 0 };
  const G = WebGL2RenderingContext.prototype, src = new WeakMap(), blobProgs = new WeakSet();
  let cur = null;
  const wrap = (name, f) => { const g = G[name]; G[name] = function (...a) { f(...a); return g.apply(this, a); }; };
  wrap("shaderSource", (sh, t) => src.set(sh, t));
  wrap("attachShader", (p, sh) => { if (src.get(sh)?.includes("smin(")) blobProgs.add(p); });
  wrap("useProgram", (p) => { cur = p; });
  wrap("clear", () => { T.gl.clears++; });
  wrap("drawArraysInstanced", (m, f, c, n) => { if (blobProgs.has(cur)) { T.gl.draws++; T.gl.blobs += n; } });
})()`;

async function tabIn(contextId, dev) {
  const tab = await plainTab(browser, contextId, dev, PROBE);
  const { S, s } = tab;
  listeners.add(async (msg) => {
    if (msg.sessionId !== s || msg.method !== "Fetch.requestPaused") return;
    const { requestId, request } = msg.params, url = new URL(request.url);
    if (request.method !== "GET") return S("Fetch.failRequest", { requestId, errorReason: "BlockedByClient" });
    if (pageDir && url.origin === link.url) {
      const body = (b, type) => S("Fetch.fulfillRequest", { requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: type }, { name: "Cache-Control", value: "public, max-age=31536000, immutable" }], body: Buffer.from(b).toString("base64") });
      const rel = url.pathname.startsWith(`/page/${BUILD}/`) && url.pathname.slice(`/page/${BUILD}/`.length);
      if (url.pathname === "/") return body(documentHtml, "text/html");
      if (rel && fs.existsSync(path.join(pageDir, rel))) return body(fs.readFileSync(path.join(pageDir, rel)), rel.endsWith(".js") ? "text/javascript" : rel.endsWith(".woff2") ? "font/woff2" : "application/octet-stream");
    }
    return S("Fetch.continueRequest", { requestId });
  });
  await S("Fetch.enable", { patterns: [{ urlPattern: "*" }] });
  await S("Network.enable");
  listeners.add((msg) => { if (msg.sessionId === s && msg.method === "Runtime.exceptionThrown") console.log("    page error:", msg.params.exceptionDetails.exception?.description?.split("\n")[0]); });
  return tab;
}

// ─── A trace of the main thread ────────────────────────────────────────────
const traced = (tab, fn) => tracedIn(browser, tab, fn, args.includes("--why") ? ["disabled-by-default-devtools.timeline.stack"] : []);
// Each named thread's CPU a second over a trace `secs` long, but the
// renderer's main thread: its top-level tasks' thread time, the busiest
// thread of each name.
function threads(events, secs) {
  const names = new Map(), cpu = new Map();
  for (const e of events) if (e.ph === "M" && e.name === "thread_name") names.set(`${e.pid}:${e.tid}`, e.args.name);
  for (const e of events) {
    if (e.ph !== "X" || !/^(ThreadControllerImpl::RunTask|RunTask)$/.test(e.name)) continue;
    const k = `${e.pid}:${e.tid}`;
    cpu.set(k, (cpu.get(k) ?? 0) + (e.tdur ?? e.dur) / 1000);
  }
  const by = new Map();
  for (const [k, ms] of cpu) { const n = names.get(k) ?? "?"; if (n !== "CrRendererMain" && ms > (by.get(n) ?? 0)) by.set(n, ms); }
  return [...by].sort((a, b) => b[1] - a[1]).slice(0, 5).map(([n, ms]) => `${n} ${(ms / secs).toFixed(0)}`).join(", ");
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
  const { xs, tops: all } = mainThread(events);
  const tops = all.map((t) => t.e);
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

// The page's scripts: their network (how many, their bytes over the wire,
// when the last arrived), their parse streamed off the main thread, then
// their compile and evaluation on it (CPU; a compile inside an evaluation
// counted as compile; a module's evaluation is its top-level code, which
// runs no later task). The trace names no script for a module's
// evaluation, so every script on the main thread counts, the demo's own
// probe included (under 1 ms).
function scripts(events, res) {
  const js = res.filter((r) => r.n.endsWith(".js"));
  const { xs } = mainThread(events);
  const cpu = (e) => (e.tdur ?? e.dur) / 1000;
  const sum = (es) => es.reduce((a, e) => a + cpu(e), 0);
  const streamed = events.filter((e) => e.ph === "X" && e.name === "BackgroundJSStreamManager::RunScriptStreamingTask");
  const compiles = xs.filter((e) => /^v8\.compile(Module)?$/.test(e.name));
  const evals = xs.filter((e) => /^(v8\.evaluateModule|EvaluateScript)$/.test(e.name));
  const within = (c) => evals.some((e) => c.ts >= e.ts && c.ts < e.ts + e.dur);
  return `scripts: ${js.length} files, ${kb(js.reduce((a, r) => a + r.size, 0))} over the wire (${kb(js.reduce((a, r) => a + r.body, 0))} of script), the last in at ${Math.max(0, ...js.map((r) => r.end)).toFixed(0)} ms; parsed off the main thread ${sum(streamed).toFixed(0)} ms; on it, compile ${sum(compiles).toFixed(0)} ms CPU, evaluate ${(sum(evals) - sum(compiles.filter(within))).toFixed(0)} ms CPU`;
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
  const { r: { events }, top } = await profiled(S, () => traced(tab, async () => {
    await S("Page.navigate", { url: `${link.url}/` });
    // Until the map is drawn and the view handled (up to 5 minutes, as a
    // weak network takes), then a quiet second.
    for (let i = 0; ; i++) {
      await wait(100);
      const ok = await evaluate(S, `!!(window.__t && __t.marks.some((m) => m.n === "nodes painted") && __t.ws.some((w) => w.bytes > 1000))`).catch(() => false);
      if (ok) break;
      if (i > 3000) throw new Error("the page drew no map, or heard no rows, in 5 minutes");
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
  console.log(`    bytes: ${Object.entries(bytes).map(([k, v]) => `${k} ${k === "wsFrames" ? v : kb(v)}`).join(", ")}; sends dropped ${T.dropped}`);
  console.log(`    ${scripts(events, T.res)}`);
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
  const { r: { events }, top, incl } = await (why ? (f) => profiled(S, f) : async (f) => ({ r: await f() }))(() => traced(tab, async () => { await act(); await wait(ms); }));
  if (opt("--trace", null)) fs.writeFileSync(path.join(opt("--trace"), `${dev.name} ${label.split(":")[0].replace(/[^\w ]/g, "")}.json`), JSON.stringify({ traceEvents: events }));
  const r = await evaluate(S, `({ ev: __t.ev, long: __t.long, frames: __t.frames.filter((t) => t >= __t0), t0: __t0, marks: __t.marks.filter((m) => m.t >= __t0), ws: __t.ws.filter((w) => w.t0 >= __t0) })`);
  const dt = r.frames.slice(1).map((t, i) => t - r.frames[i]);
  const q = (p) => quantile(dt, p) ?? 0;
  const { tops } = tasks(events, 20);
  const ev = r.ev.filter((e) => /pointer|click|touch|key|mouse/.test(e.n)).sort((a, b) => b.d - a.d)[0];
  console.log(`  ${label}: input→next paint ${ev ? `${ev.d.toFixed(0)} ms (${ev.n}: delay ${ev.delay.toFixed(0)}, handlers ${ev.proc.toFixed(0)})` : "under 16 ms"}; frames ${dt.length}: median ${q(.5).toFixed(1)}, p95 ${q(.95).toFixed(1)}, max ${Math.max(0, ...dt).toFixed(0)} ms, over 25 ms ${dt.filter((d) => d > 25).length}; long tasks ${r.long.length}`);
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

// ─── A relink ──────────────────────────────────────────────────────────────
async function relink(tab) {
  const { S } = tab;
  await evaluate(S, `__hide(true)`);
  const hid = await evaluate(S, `({ n: __t.socks, at: __t.ws.length })`);
  await wait(31_000);
  const heard = await evaluate(S, `__t.ws.slice(${hid.at}).filter((w) => w.n === ${hid.n})`);
  console.log(`  hidden 31 s: heard ${heard.filter((w) => w.kind === "Step").length} Steps (${kb(heard.filter((w) => w.kind === "Step").reduce((a, w) => a + w.bytes, 0))}) and ${heard.filter((w) => w.kind === "Live").length} Live pieces; shown over ${NET?.name ?? "no"} network (load ${load()})`);
  link.net = NET;
  const conns = link.conns.length;
  const { r: rows, events } = await traced(tab, async () => {
    const shown = await evaluate(S, `__hide(false); performance.now()`);
    for (let i = 0; ; i++) {
      const r = await evaluate(S, `__t.ws.find((w) => w.n === __t.socks && __t.socks > ${hid.n} && (w.kind === "View" || w.kind === "Step")) ?? null`);
      if (r) { await wait(3000); return { ...r, shown }; }
      if (i > 3000) throw new Error("the shown page had no rows from its new link in 5 minutes");
      await wait(100);
    }
  });
  const fresh = link.conns.slice(conns), links = fresh.filter((c) => c.first?.startsWith("GET /link"));
  if (links.length !== 1) throw new Error(`the relink opened ${links.length} links: ${fresh.map((c) => c.first).join("; ")}`);
  const [l] = links, others = fresh.filter((c) => c !== l);
  const got = await evaluate(S, `({ ws: __t.ws.filter((w) => w.n === __t.socks), sent: __t.sent.filter((s) => s.n === __t.socks) })`);
  const kinds = Map.groupBy(got.ws, (w) => w.kind || "keepalive");
  const { tops } = mainThread(events);
  const longest = tops.reduce((a, t) => (t.cpu > a.cpu ? t : a), { cpu: 0 });
  console.log(`  relink: rows (${rows.kind}, ${kb(rows.bytes)}) handled ${(rows.t1 - rows.shown).toFixed(0)} ms after the show; longest main-thread task ${longest.cpu.toFixed(0)} ms CPU (${longest.wall?.toFixed(0)} wall)`);
  console.log(`    down on the new link ${kb(l.down)} (${[...kinds].map(([k, ws]) => `${k} ${ws.length}: ${kb(ws.reduce((a, w) => a + w.bytes, 0))}`).join(", ")}); up ${kb(l.up)} on the wire, ${got.sent.length} messages the page sent (${kb(got.sent.reduce((a, s) => a + s.bytes, 0))}), ${got.sent.filter((s) => !s.passed).length} of them dropped; other requests ${others.length} (${kb(others.reduce((a, c) => a + c.down, 0))} down)`);
  printTasks(tasks(events, 20).tops);
  for (const [what, v, bar, f] of [["down", l.down, BUDGET.down, kb], ["longest task", longest.cpu, BUDGET.longest, (x) => `${x.toFixed(0)} ms`]]) {
    if (v > bar) { failures.push(what); console.log(`  FAIL relink ${what} ${f(v)}: budget ${f(bar)}`); } else console.log(`  relink ${what} ${f(v)}: within ${f(bar)}`);
  }
}

const DEVICES = [PHONE, DESKTOP];

for (const dev of DEVICES.filter((d) => !only || d.name === only || (only === "relink" && d === PHONE))) for (let run = 0; run < runs; run++) {
  console.log(`${dev.name} (load ${load()}; network ${only === "relink" ? "none, then " : ""}${NET ? `${NET.name}: ${NET.rtt} ms, ${NET.down / 1e6}/${NET.up / 1e6} Mbit/s` : "none"})`);
  const { browserContextId } = await send("Target.createBrowserContext", { disposeOnDetach: true });
  const tab = await tabIn(browserContextId, dev);
  await open(tab, "cold open");
  if (only === "relink") { await relink(tab); await send("Target.closeTarget", { targetId: tab.targetId }); continue; }
  if (!args.includes("--bench")) await open(tab, "warm open");
  if (args.includes("--bench")) {
    const r = await evaluate(tab.S, `(async () => {
      const M = await import("/page/${BUILD}/map.js"), D = await import("/page/${BUILD}/draw.js"), Cd = await import("/page/${BUILD}/card.js");
      const rows = [];
      for (let i = 0; i < 8; i++) {
        await new Promise((r) => setTimeout(r, 300));
        const t = [performance.now()];
        const v = await (await fetch("/view")).json(); t.push(performance.now());
        M.forgetRows(); M.takeChange({ as_of: v.as_of, set: Object.entries(v.rows), gone: [] }); t.push(performance.now());
        M.layout(Cd.openId, Date.now()); t.push(performance.now());
        D.drawMap(); t.push(performance.now());
        D.render(); t.push(performance.now());
        rows.push(t.slice(1).map((x, j) => x - t[j]));
      }
      return rows;
    })()`);
    const names = ["fetch /view", "takeChange (whole view)", "layout", "drawMap", "render"];
    const min = names.map((_, j) => Math.min(...r.map((x) => x[j]))), med = names.map((_, j) => r.map((x) => x[j]).sort((a, b) => a - b)[4]);
    console.log(`  bench, ms min/median of 8 (load ${load()}): ${names.map((n, j) => `${n} ${min[j].toFixed(0)}/${med[j].toFixed(0)}`).join(", ")}; total ${min.reduce((a, b) => a + b, 0).toFixed(0)}`);
    await send("Target.closeTarget", { targetId: tab.targetId });
    continue;
  }
  if (args.includes("--idle")) {
    // The page left alone, its probe's own frames stopped: what it costs
    // per second, by thread, in CPU time; and what the blobs drew.
    const SECS = 8;
    await evaluate(tab.S, `__t.still = true; __t.ws.length = 0; __t.long.length = 0; __t.gl = { clears: 0, draws: 0, blobs: 0 }; 1`);
    await wait(500);
    const t0 = await evaluate(tab.S, `__t.gl.clears = __t.gl.draws = __t.gl.blobs = 0; performance.now()`);
    const { events } = await traced(tab, () => wait(SECS * 1000));
    const heard = await evaluate(tab.S, `({ ws: __t.ws, gl: __t.gl, t1: performance.now() })`);
    const secs = (heard.t1 - t0) / 1000, steps = heard.ws.filter((w) => w.kind === "Step");
    const { xs, tops } = mainThread(events);
    const main = tops.reduce((a, t) => a + t.cpu, 0) / secs;
    const self = (n) => xs.filter((e) => e.name === n).reduce((a, e) => a + (e.tdur ?? e.dur) / 1000, 0) / secs;
    const { gl } = heard;
    console.log(`  idle ${secs.toFixed(1)} s (load ${load()}): Steps ${steps.length}; main thread ${main.toFixed(0)} ms CPU a second (animation frames ${self("FireAnimationFrame").toFixed(0)}, commits ${self("Commit").toFixed(0)}, paint ${self("Paint").toFixed(0)}); other threads, ms CPU a second: ${threads(events, secs)}`);
    console.log(`    blob canvases redrawn ${(gl.clears / secs).toFixed(1)} a second, ${gl.draws ? (gl.blobs / gl.draws).toFixed(1) : 0} blobs a draw`);
    if (args.includes("--why")) {
      const { top } = await profiled(tab.S, () => wait(SECS * 1000));
      console.log(`    JS self ms (sampled, wall): ${top.map(([k, v]) => `${k} ${v.toFixed(0)}`).join(", ")}`);
    }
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
  const chat = opt("--chat", null);
  const at = chat ? await evaluate(S, `(() => {
    const n = document.querySelector('#nodes > .node[href="#${chat}"]'), r = (n?.querySelector(".hit") ?? n?.querySelector(".name") ?? n)?.getBoundingClientRect();
    return r && r.width > 1 && r.x > 0 && r.y > 0 && r.x + r.width < innerWidth && r.y + r.height < innerHeight - 100 ? { x: r.x + r.width / 2, y: r.y + r.height / 2, id: "#${chat}" } : null;
  })()`) : await node();
  if (chat && !at) await interaction(tab, dev, `open #${chat} by its hash: card opens`, () => evaluate(S, `location.hash = "#${chat}"`), 2000);
  else if (!at) { console.log("  no node to tap"); continue; }
  else await interaction(tab, dev, `tap a node (${at.id}): card opens`, () => tapAt(S, dev, at.x, at.y), 2000);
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
browser.close();
link.close();
process.exit(failures.length ? 1 : 0);
