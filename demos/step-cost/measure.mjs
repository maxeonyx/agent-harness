#!/usr/bin/env node
// What one of the brain's Steps costs the page's main thread, on a phone,
// against the home brain's live view, read-only.
//
//   node demos/step-cost/measure.mjs [--page DIR] [--seconds N]
//
// One headless Chromium, as a phone (390x844 at DPR 2, touch, CPU slowed
// 4x), opens the app with its document and scripts from DIR (default: this
// checkout's page) and the tab's wasm from the brain's build. The tab links
// to the brain and hears its view, but says nothing: every websocket send is
// dropped and every request but a GET refused, so the brain holds nothing
// new (a link with no records sent is stored nowhere:
// crates/substrate/src/view.rs, `Publisher`).
//
// Two measures, both main-thread CPU (the thread's own clock, which the
// box's load leaves alone):
// - per Step: over N seconds (default 20) of the Steps the brain sends, the
//   tasks they arrived in (the tab folding each in, and the map redrawn), a
//   Step's share; and the frames drawn meanwhile, a second's share.
// - the split: on 8 Steps, the map's three stages run once more on the view
//   the Step made, each timed by its own clock: derive (the view into the
//   graph), layout (laid out, or found unchanged) and drawMap.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const here = path.dirname(new URL(import.meta.url).pathname);
const args = process.argv.slice(2);
const opt = (name, dflt) => { const i = args.indexOf(name); return i < 0 ? dflt : args[i + 1]; };
const pageDir = path.resolve(opt("--page", path.join(here, "../../crates/face-web/src/page")));
const seconds = +opt("--seconds", 20);
const HOME = process.env.BRAIN ?? "https://localhost:4320";
process.env.NODE_TLS_REJECT_UNAUTHORIZED = "0";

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
  // A document fulfilled from disk has no address of its own, so Chromium would block its link to a brain on localhost.
  "--disable-features=LocalNetworkAccessChecks", "about:blank"], { stdio: "ignore" });
const cleanup = () => { try { proc.kill("SIGKILL"); } catch { /* gone */ } fs.rmSync(profile, { recursive: true, force: true }); };
process.on("exit", cleanup);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
let port;
for (let i = 0; i < 600 && !port; i++) {
  await wait(100);
  try { port = +fs.readFileSync(path.join(profile, "DevToolsActivePort"), "utf8").split("\n")[0]; } catch { /* not yet */ }
}
if (!port) throw new Error("Chromium did not open its DevTools port within a minute");
const ws = new WebSocket((await (await fetch(`http://127.0.0.1:${port}/json/version`)).json()).webSocketDebuggerUrl);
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

// ─── The tab ───────────────────────────────────────────────────────────────
// What the page records, from before its first script: the Steps it heard.
const PROBE = `(() => {
  const T = window.__t = { steps: 0, view: false };
  const W = window.WebSocket;
  window.WebSocket = class extends W {
    send() {}
    get onmessage() { return super.onmessage; }
    set onmessage(f) { super.onmessage = (m) => { const d = String(m.data); const step = d.startsWith('{"Step'); if (step) { T.steps++; console.timeStamp("step-cost step"); } else if (d.length > 1000) T.view = true; f.call(this, m); }; }
  };
})()`;
const { targetId } = await send("Target.createTarget", { url: "about:blank" });
const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
const S = (m, p) => send(m, p, sessionId);
listeners.add(async (msg) => {
  if (msg.sessionId !== sessionId) return;
  if (msg.method === "Runtime.exceptionThrown") console.log("  page error:", msg.params.exceptionDetails.exception?.description?.split("\n")[0] ?? msg.params.exceptionDetails.text);
  if (msg.method === "Runtime.consoleAPICalled" && /error|warning/.test(msg.params.type)) console.log(`  page ${msg.params.type}:`, msg.params.args.map((a) => a.value ?? a.description).join(" "));
  if (msg.method !== "Fetch.requestPaused") return;
  const { requestId, request } = msg.params, url = new URL(request.url);
  if (request.method !== "GET") return S("Fetch.failRequest", { requestId, errorReason: "BlockedByClient" });
  if (url.origin !== new URL(HOME).origin) return S("Fetch.continueRequest", { requestId });
  const body = (b, type) => S("Fetch.fulfillRequest", { requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: type }], body: Buffer.from(b).toString("base64") });
  const rel = url.pathname.startsWith(`/page/${BUILD}/`) && url.pathname.slice(`/page/${BUILD}/`.length);
  if (url.pathname === "/") return body(documentHtml, "text/html");
  // The brain's wiring, but serving the build the tab runs, so the tab does not reload onto the brain's.
  if (url.pathname === "/wiring") return body(JSON.stringify({ ...(await (await fetch(`${HOME}/wiring`)).json()), build: BUILD }), "application/json");
  if (rel && fs.existsSync(path.join(pageDir, rel))) return body(fs.readFileSync(path.join(pageDir, rel)), rel.endsWith(".js") ? "text/javascript" : "application/octet-stream");
  if (rel) return S("Fetch.continueRequest", { requestId, url: `${HOME}/page/${liveBuild}/${rel}` });
  return S("Fetch.continueRequest", { requestId });
});
await S("Fetch.enable", { patterns: [{ urlPattern: "*" }] });
await S("Page.addScriptToEvaluateOnNewDocument", { source: PROBE });
await S("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
await S("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
await S("Emulation.setCPUThrottlingRate", { rate: 4 });
await S("Runtime.enable");
await S("Page.enable");
async function evaluate(expression) {
  const r = await S("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
  return r.result.value;
}

// ─── A trace of the main thread ────────────────────────────────────────────
async function traced(fn) {
  const events = [];
  const collect = (msg) => { if (msg.method === "Tracing.dataCollected") events.push(...msg.params.value); };
  listeners.add(collect);
  await send("Tracing.start", { traceConfig: { includedCategories: ["devtools.timeline", "toplevel"] }, transferMode: "ReportEvents" });
  const r = await fn();
  const done = new Promise((ok) => listeners.add(function l(m) { if (m.method === "Tracing.tracingComplete") { listeners.delete(l); ok(); } }));
  await send("Tracing.end");
  await done;
  listeners.delete(collect);
  // The page's main thread: the renderer's busiest.
  const names = new Map();
  for (const e of events) if (e.ph === "M" && e.name === "thread_name") names.set(`${e.pid}:${e.tid}`, e.args.name);
  const on = (k) => events.filter((e) => `${e.pid}:${e.tid}` === k);
  const busy = (k) => on(k).filter((e) => e.ph === "X").reduce((s, e) => s + (e.tdur || 0), 0);
  const main = [...names].filter(([, n]) => n === "CrRendererMain").map(([k]) => k).sort((a, b) => busy(b) - busy(a))[0];
  return { r, events: on(main) };
}
// A thread's top-level tasks, each with its CPU in ms and the events in it.
function tasks(events) {
  const xs = events.filter((e) => e.ph === "X" && /^(ThreadControllerImpl::RunTask|RunTask)$/.test(e.name)).sort((a, b) => a.ts - b.ts);
  const tops = [];
  for (const e of xs) if (!tops.length || e.ts >= tops.at(-1).ts + tops.at(-1).dur) tops.push(e);
  const inner = events.filter((e) => e.ph !== "M").sort((a, b) => a.ts - b.ts);
  let i = 0;
  return tops.map((t) => {
    while (i < inner.length && inner[i].ts < t.ts) i++;
    const names = new Set();
    for (let j = i; j < inner.length && inner[j].ts <= t.ts + t.dur; j++) names.add(inner[j].name === "TimeStamp" ? inner[j].args?.data?.message : inner[j].name);
    return { cpu: (t.tdur ?? t.dur) / 1000, names };
  });
}

console.log(`Page from ${pageDir}; the brain's build ${liveBuild}; load ${fs.readFileSync("/proc/loadavg", "utf8").split(" ").slice(0, 3).join(" ")}`);
await S("Page.navigate", { url: `${HOME}/` });
for (let i = 0; i < 600 && !(await evaluate("__t.view && document.querySelector('#nodes')?.childElementCount > 0").catch(() => false)); i++) await wait(100);
if (!(await evaluate("__t.view"))) { console.log("FAIL: the view never arrived"); process.exit(1); }
await wait(3000);

// Per Step: the main thread's tasks while the brain's Steps come in: those
// a Step arrived in, and the frames drawn.
const { r: steps, events } = await traced(async () => {
  const s0 = await evaluate("__t.steps");
  await wait(seconds * 1000);
  return (await evaluate("__t.steps")) - s0;
});
const ts = tasks(events), sumOf = (xs) => xs.reduce((a, t) => a + t.cpu, 0);
const handled = sumOf(ts.filter((t) => t.names.has("step-cost step"))), frames = ts.filter((t) => t.names.has("FireAnimationFrame"));
console.log(`Per Step: ${steps} Steps in ${seconds} s; the tasks they arrived in took ${handled.toFixed(0)} ms of main-thread CPU, ${steps ? (handled / steps).toFixed(0) : "—"} ms a Step; the ${frames.length} frames drawn took ${sumOf(frames).toFixed(0)} ms, ${(sumOf(frames) / seconds).toFixed(0)} ms a second; all tasks ${sumOf(ts).toFixed(0)} ms`);

// The split: the map's stages on the view a Step made, each between two
// timestamps that carry the thread's clock.
const { events: marks } = await traced(() => evaluate(`(async () => {
  const T = await import("/page/${BUILD}/tab.js"), M = await import("/page/${BUILD}/map.js"), D = await import("/page/${BUILD}/draw.js"), C = await import("/page/${BUILD}/card.js");
  let v = null;
  const view = T.tab.view;
  T.tab.view = function () { const x = view.call(this); if (x) v = x; return x; };
  for (let i = 0; i < 8; i++) {
    v = null;
    while (!v) await new Promise((r) => setTimeout(r, 50));
    M.takeView(v);
    console.timeStamp("step-cost start");
    M.derive(C.openId); console.timeStamp("step-cost derive");
    M.layout(); console.timeStamp("step-cost layout");
    D.drawMap(); console.timeStamp("step-cost drawMap");
  }
  T.tab.view = view;
})()`));
const stamps = marks.filter((e) => e.name === "TimeStamp" && /^step-cost (start|derive|layout|drawMap)$/.test(e.args?.data?.message ?? "")).sort((a, b) => a.ts - b.ts);
const STAGES = ["derive", "layout", "drawMap"];
const rows = [];
for (let i = 0; i + 3 < stamps.length; i += 4) rows.push(STAGES.map((_, j) => ((stamps[i + j + 1].tts ?? stamps[i + j + 1].ts) - (stamps[i + j].tts ?? stamps[i + j].ts)) / 1000));
if (!rows.length) { console.log("FAIL: no timestamps in the trace"); process.exit(1); }
const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];
const med = STAGES.map((_, j) => median(rows.map((r) => r[j])));
const sum = median(rows.map((r) => r.reduce((a, b) => a + b, 0)));
console.log(`Split, median of ${rows.length} Steps, ms of main-thread CPU: ${STAGES.map((s, j) => `${s} ${med[j].toFixed(0)}`).join(", ")}; together ${sum.toFixed(0)}`);
process.exit(0);
