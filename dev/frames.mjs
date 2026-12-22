#!/usr/bin/env node
// What the chat window's art costs the page's thread on a slow phone: frames dropped while a chat
// opens, turns and makes room for a keyboard, and whether a reload paints anything again.
//
//   node dev/frames.mjs URL ID... [--runs N] [--art off] [--throttle X] [--trace FILE]
//
// URL is a drive brain's face (`node dev/drive.mjs up`, then http://127.0.0.1:PORT/), each ID a
// chat on it that wears a theme. Each run starts a fresh headless Chromium, so the browser's cache
// and IndexedDB start empty, as a 390x844 phone at 3x with touch and its CPU slowed X times (6 by
// default; DevTools slows the page's thread, not workers), compositing on a GPU as a phone does,
// with SwiftShader standing in for it: headless Chromium composites in software by default, which
// reads each WebGL canvas (the map's) back on the page's thread at every commit, so the page waits
// there for whatever else the GPU process is doing, a worker's painting included. For each chat in turn it opens the chat
// by its link, turns the phone to 844x390 and back, and shrinks it to 390x500 (a keyboard) and back;
// then it reloads the face and opens every chat again. Each step gets a window of WINDOW ms, in
// which it counts the frames the page dropped (a frame interval over 1.5 frames long drops all but
// one of the frames it spans), the longest task on the page's thread and their total, and the
// grounds the window took: painted, or kept from the cache (ground.js's `ground …` measures).
// `--art off` removes OffscreenCanvas before the page's scripts run, so the face shows plain ground.
// `--trace FILE` writes a DevTools trace of the last chat's opening, and prints where images were
// decoded, by thread.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const args = process.argv.slice(2);
const opt = (name, fallback) => { const i = args.indexOf(name); return i < 0 ? fallback : args.splice(i, 2)[1]; };
const RUNS = Number(opt("--runs", 3)), ART = opt("--art", "on"), THROTTLE = Number(opt("--throttle", 6)), TRACE = opt("--trace", null);
const [url, ...ids] = args;
if (!url || !ids.length) throw new Error("usage: node dev/frames.mjs URL ID... [--runs N] [--art off] [--throttle X] [--trace FILE]");
const WINDOW = 4000, FRAME = 1000 / 60;
const PHONE = { width: 390, height: 844 };

const cache = path.join(os.homedir(), ".cache/ms-playwright");
const newest = fs.readdirSync(cache).filter((d) => /^chromium-\d+$/.test(d)).sort((a, b) => Number(b.split("-")[1]) - Number(a.split("-")[1]))[0];
const exe = process.env.CHROME ?? path.join(cache, newest, "chrome-linux64/chrome");
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

// In the page, before its scripts: every frame's time and every long task.
const RECORD = `
  ${ART === "off" ? "delete globalThis.OffscreenCanvas;" : ""}
  window.__frames = []; window.__long = []; window.__grounds = [];
  const tick = (t) => { window.__frames.push(t); requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
  new PerformanceObserver((l) => { for (const e of l.getEntries()) window.__long.push([e.startTime, e.duration]); }).observe({ type: "longtask", buffered: true });
  new PerformanceObserver((l) => { for (const e of l.getEntries()) if (e.name.startsWith("ground ")) window.__grounds.push([e.startTime, e.name]); }).observe({ type: "measure" });
`;

async function browser() {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), "frames-"));
  const chrome = spawn(exe, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`,
    "--enable-gpu", "--use-angle=swiftshader", "--enable-unsafe-swiftshader",
    "--no-first-run", "--password-store=basic", "--hide-scrollbars", "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
  const ws = new WebSocket(await new Promise((ok, no) => {
    let err = "";
    chrome.stderr.on("data", (d) => { err += d; const m = /DevTools listening on (ws:\S+)/.exec(err); if (m) ok(m[1]); });
    chrome.on("exit", () => no(new Error(err.slice(-400))));
  }));
  await new Promise((ok) => ws.addEventListener("open", ok, { once: true }));
  let next = 0;
  const waiting = new Map(), events = [];
  ws.addEventListener("message", (e) => {
    const m = JSON.parse(e.data);
    if (m.id === undefined) return events.push(m);
    const w = waiting.get(m.id); waiting.delete(m.id);
    if (m.error) w.no(new Error(`${w.method}: ${m.error.message}`)); else w.ok(m.result);
  });
  const send = (method, params = {}, sessionId) => new Promise((ok, no) => { const id = ++next; waiting.set(id, { ok, no, method }); ws.send(JSON.stringify({ id, method, params, sessionId })); });
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const s = (m, p) => send(m, p, sessionId);
  const ev = async (expression) => {
    const r = await s("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };
  const size = (w, h) => s("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 3, mobile: true });
  await size(PHONE.width, PHONE.height);
  await s("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
  await s("Page.enable"); await s("Runtime.enable");
  await s("Page.addScriptToEvaluateOnNewDocument", { source: RECORD });
  await s("Emulation.setCPUThrottlingRate", { rate: THROTTLE });
  const load = async () => {
    const loaded = new Promise((ok) => { const t = setInterval(() => { if (events.some((m) => m.method === "Page.loadEventFired")) { clearInterval(t); ok(); } }, 50); });
    events.length = 0;
    return loaded;
  };
  const close = async () => { ws.close(); chrome.kill(); await new Promise((ok) => chrome.on("exit", ok)); fs.rmSync(profile, { recursive: true, force: true }); };
  return { s, ev, size, load, events, send, close };
}

// What happened on the page's thread from `t0` for WINDOW ms.
async function windowOf(b, t0) {
  await sleep(WINDOW);
  return b.ev(`(() => {
    const t0 = ${t0}, t1 = t0 + ${WINDOW}, f = window.__frames.filter((t) => t >= t0 && t <= t1);
    let dropped = 0;
    for (let i = 1; i < f.length; i++) { const g = f[i] - f[i - 1]; if (g > 1.5 * ${FRAME}) dropped += Math.round(g / ${FRAME}) - 1; }
    const long = window.__long.filter(([s]) => s >= t0 && s <= t1).map(([, d]) => d);
    const grounds = window.__grounds.filter(([s]) => s >= t0).map(([, n]) => n);
    return { dropped, longest: Math.round(Math.max(0, ...long)), long: Math.round(long.reduce((a, b) => a + b, 0)), grounds };
  })()`);
}
const now = (b) => b.ev("performance.now()");
const shown = (b) => b.ev(`document.querySelector("#panel").className`);

const results = {};
const note = (step, r) => (results[step] ??= []).push(r);
const fmt = (xs) => { const s = [...xs].sort((a, b) => a - b); return `${String(s[Math.floor((s.length - 1) / 2)]).padStart(4)} (${s[0]}–${s.at(-1)})`; };

for (let run = 0; run < RUNS; run++) {
  const b = await browser();
  const loading = b.load();
  await b.s("Page.navigate", { url });
  await loading;
  await sleep(3000);
  for (const [i, id] of ids.entries()) {
    const tracing = TRACE && run === 0 && i === ids.length - 1;
    if (tracing) await b.send("Tracing.start", { transferMode: "ReturnAsStream", traceConfig: { includedCategories: ["devtools.timeline", "disabled-by-default-devtools.timeline", "cc", "blink", "toplevel", "gpu", "__metadata"] } });
    let t = await now(b);
    await b.ev(`location.hash = ${JSON.stringify("#" + id)}`);
    note("open", { ...(await windowOf(b, t)), chat: id, panel: await shown(b) });
    if (tracing) await trace(b);
    t = await now(b); await b.size(844, 390); note("turn", await windowOf(b, t));
    t = await now(b); await b.size(PHONE.width, PHONE.height); note("turn back", await windowOf(b, t));
    t = await now(b); await b.size(PHONE.width, 500); note("keyboard", await windowOf(b, t));
    t = await now(b); await b.size(PHONE.width, PHONE.height); note("keyboard gone", await windowOf(b, t));
  }
  // A new page on the same profile: its cache and IndexedDB hold what the first one kept.
  await b.s("Page.navigate", { url: "about:blank" });
  const reloading = b.load();
  await b.s("Page.navigate", { url });
  await reloading;
  await sleep(3000);
  for (const id of ids) {
    const t = await now(b);
    await b.ev(`location.hash = ${JSON.stringify("#" + id)}`);
    note("open after reload", await windowOf(b, t));
  }
  await b.close();
}

async function trace(b) {
  const done = new Promise((ok) => { const t = setInterval(() => { const m = b.events.find((e) => e.method === "Tracing.tracingComplete"); if (m) { clearInterval(t); ok(m.params.stream); } }, 50); });
  await b.send("Tracing.end");
  const stream = await done;
  let text = "";
  for (;;) { const r = await b.send("IO.read", { handle: stream }); text += r.base64Encoded ? Buffer.from(r.data, "base64").toString() : r.data; if (r.eof) break; }
  fs.writeFileSync(TRACE, text);
  const all = JSON.parse(text), list = all.traceEvents ?? all, threads = new Map();
  for (const e of list) if (e.name === "thread_name") threads.set(`${e.pid}:${e.tid}`, e.args.name);
  const decodes = new Map();
  for (const e of list) if (/decode/i.test(e.name) && e.dur) {
    const k = `${threads.get(`${e.pid}:${e.tid}`) ?? e.tid} ${e.name}`;
    const d = decodes.get(k) ?? { n: 0, ms: 0 };
    d.n++; d.ms += e.dur / 1000; decodes.set(k, d);
  }
  console.log(`trace ${TRACE}: image decodes by thread`);
  for (const [k, d] of decodes) console.log(`  ${k}: ${d.n}, ${d.ms.toFixed(1)} ms`);
}

console.log(`${url} art ${ART}, ${RUNS} runs, ${ids.length} chats, phone 390x844@3, CPU ${THROTTLE}x; median (range) per step`);
console.log(`${"step".padEnd(18)} ${"dropped frames".padEnd(16)} ${"longest task ms".padEnd(18)} ${"long tasks ms".padEnd(18)} grounds`);
for (const [step, rs] of Object.entries(results)) {
  const g = rs.flatMap((r) => r.grounds), painted = g.filter((n) => !n.endsWith(" kept")).length, kept = g.filter((n) => n.endsWith(" kept")).length;
  console.log(`${step.padEnd(18)} ${fmt(rs.map((r) => r.dropped)).padEnd(16)} ${fmt(rs.map((r) => r.longest)).padEnd(18)} ${fmt(rs.map((r) => r.long)).padEnd(18)} ${painted} painted, ${kept} kept`);
}
console.log("open, by chat: dropped frames / longest task ms");
for (const id of ids) {
  const rs = results.open.filter((r) => r.chat === id);
  console.log(`  ${id.padEnd(22)} ${fmt(rs.map((r) => r.dropped))} / ${fmt(rs.map((r) => r.longest))}`);
}
const bare = results.open.filter((r) => !r.panel.includes("painted") && ART === "on");
if (bare.length) console.log(`opened without a painting: ${bare.map((r) => r.chat).join(", ")}`);
