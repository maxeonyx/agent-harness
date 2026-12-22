#!/usr/bin/env node
// What a card's flight costs and how smooth it is: a chat opened from the
// map, closed back into it, opened again, and another opened from it, and a
// new agent landing on the map, on a real map, read-only.
//
//   node demos/fly-cost/measure.mjs [--page DIR] [--view FILE] [--clock MS] [--chats A,B] [--only phone|desktop] [--runs N] [--check] [--no-blobs] [--film DIR] [--json FILE] [--raw PREFIX]
//
// One headless Chromium, as a desktop (1920x1080) and as a phone (390x844
// at DPR 2, touch, its CPU slowed 4x), draws a view on the page built in
// DIR (default: this clone's page, built into demos/fly-cost/page.ignore by
// crates/face-web/page.mjs): the document and modules from DIR; the tab's
// wasm and the chats' contexts from the brain at $BRAIN (default
// http://127.0.0.1:4320, read only), no websocket (one that never opens),
// and every request but a GET refused. The view is the brain's /view,
// fetched once and kept beside this file as view.ignore.json; --view FILE
// draws another, at the time --clock says. A and B are two chats' task ids
// (default: the two with the largest contexts in the largest project). Up
// to ten agents work while it measures: a row changes ten times a second,
// and whichever of A and B is open streams a reply.
//
// For each flight, the median of N runs (default 5), from Chromium's own
// trace: `first`, from the input to the first frame shown after it that
// moved something (ms); `dropped`, the frames due while it flew that showed
// nothing new, of those due (Chromium's own count, a compositor's motion
// included); `longest`, the longest main-thread task from the input to the
// landing, and `after`, the longest in the 300 ms after it; `main`, the
// main thread's work from the input to 300 ms after the landing. Tasks are
// in CPU time, frames in the time that passed. A busy box stretches both:
// the first by slower cores and colder caches, up to three times on one
// loaded thrice over. So a fixed job runs before each flight, and `slowed`
// is its CPU time over the least it took unslowed, times the device's own
// slowdown; `longest`, `after` and `main` are divided by it, the time the
// flight would take on a box with nothing else on it. `built` is the log
// entries drawn while it flew, and `wrote` the attributes the page wrote on
// the map's and the card's elements a frame.
// It rasters on the CPU and composites on SwiftShader (chromium.mjs), so
// what a frame costs a GPU is not in it, and `first` and `dropped` say
// little on a box that is busy. The blobs' WebGL runs on SwiftShader too,
// in the page's own thread: --no-blobs leaves them out.
//
// --check fails unless each card's flight has its longest task fit (50 ms
// on the phone, 16.7 on the desktop) and draws no entry of a log. The new
// agent's landing is only reported.
// --film DIR measures nothing and saves how each flight looks, eight
// moments of it as one picture: the page's clocks run SLOW times slower
// while it flies, so each is shown however busy the box, and a frame a
// real screen would drop is not told apart. --json FILE keeps every run's
// numbers, and --raw PREFIX each flight's last trace, for DevTools.
import fs from "node:fs";
import path from "node:path";
import { DESKTOP, evaluate, launch, load, mainThread, PHONE, quantile, tabIn, traced, wait } from "../app-perf/chromium.mjs";
import { buildPage } from "../../crates/face-web/page.mjs";

const here = path.dirname(new URL(import.meta.url).pathname);
const args = process.argv.slice(2);
const opt = (name, dflt) => { const i = args.indexOf(name); return i < 0 ? dflt : args[i + 1]; };
const pageDir = path.resolve(opt("--page", "") || buildPage(path.join(here, "page.ignore")));
const viewFile = opt("--view", path.join(here, "view.ignore.json"));
const runs = +opt("--runs", 5), check = args.includes("--check"), film = opt("--film", null), only = opt("--only", null), raw = opt("--raw", null);
const HOME = process.env.BRAIN ?? "http://127.0.0.1:4320";

if (!fs.existsSync(viewFile)) {
  const r = await fetch(`${HOME}/view`);
  if (!r.ok) throw new Error(`GET ${HOME}/view: ${r.status}`);
  fs.writeFileSync(viewFile, await r.text());
}
const view = JSON.parse(fs.readFileSync(viewFile, "utf8"));
const clock = +opt("--clock", Date.now());
const tasks = Object.entries(view.rows).filter(([k]) => k.startsWith("task:")).map(([, r]) => r.Task);
const [A, B] = opt("--chats", "")?.split(",").filter(Boolean).length === 2 ? opt("--chats").split(",") : largest();
function largest() {
  const by = new Map();
  for (const t of tasks) by.set(t.look.root, [...by.get(t.look.root) ?? [], t]);
  const most = [...by.values()].sort((a, b) => b.length - a.length)[0].filter((t) => t.head && t.waiting?.kind !== "done" && !t.outcome);
  return most.sort((a, b) => (b.tokens?.context ?? 0) - (a.tokens?.context ?? 0)).slice(0, 2).map((t) => t.id);
}
// A and B at work, streaming a reply.
for (const id of [A, B]) Object.assign(view.rows[`task:${id}`].Task, { outcome: null, waiting: { kind: "model", call: `${id}.live`, since: clock, streaming: true } });
const busy = tasks.filter((t) => t.waiting?.kind === "model" || t.waiting?.kind === "calls").map((t) => t.id).slice(0, 10);

// The document as the face joins it (crates/face-web/src/lib.rs, DOCUMENT).
const DOCUMENT = ["head.html", "base.css", "chrome.css", "map.css", "overlays.css", "card.css", "sheet.css", "compose.css", "phone.css", "body.html", "tail.html"];
const BUILD = "0000000000000000";
const documentHtml = DOCUMENT.map((f) => fs.readFileSync(path.join(pageDir, f), "utf8")).join("").replaceAll("{build}", BUILD);
const liveBuild = (await (await fetch(`${HOME}/`)).text()).match(/\/page\/([0-9a-f]{16})\//)[1];
const MORE = ["cc,benchmark", "cc", "benchmark", "blink.user_timing"];
const session = await launch(here);
const { send, listeners, close } = session;

// Run in the page before its scripts: the clock at --clock and running on,
// and no link to the brain.
const INIT = `{ const off = ${clock} - Date.now(), D0 = Date; window.Date = class extends D0 { constructor(...a) { a.length ? super(...a) : super(D0.now() + off); } static now() { return D0.now() + off; } };
  ${args.includes("--no-blobs") ? `HTMLCanvasElement.prototype.getContext = new Proxy(HTMLCanvasElement.prototype.getContext, { apply: (f, c, a) => a[0] === "webgl2" ? null : Reflect.apply(f, c, a) });` : ""}
  ${film ? `let rate = 1, r0 = 0, p0 = 0; const real = performance.now.bind(performance), raf = window.requestAnimationFrame.bind(window), later = window.setTimeout.bind(window), at = () => p0 + (real() - r0) * rate;
  window.slowed = (by) => { p0 = at(); r0 = real(); rate = 1 / by; };
  performance.now = at; window.requestAnimationFrame = (f) => raf(() => f(at())); window.setTimeout = (f, ms = 0, ...a) => later(f, ms / rate, ...a);
  Object.defineProperty(Event.prototype, "timeStamp", { get: at });
  const start = Object.getOwnPropertyDescriptor(Animation.prototype, "startTime"); Object.defineProperty(Animation.prototype, "startTime", { get: start.get, set() { start.set.call(this, document.timeline.currentTime); } });` : ""}
  window.WebSocket = class extends EventTarget { static OPEN = 1; readyState = 0; send() {} close() {} }; }`;
// Run in the page once it is up: the view taken, the agents at work, and
// the flights marked. A flight is marked where its input is and where the
// page says it has landed; the marks name times on the trace's clock.
const RIG = (v) => `(async () => {
  const at = "/page/${BUILD}/", [M, D, K, C, L] = await Promise.all(["map", "draw", "card", "camera", "log"].map((n) => import(at + n + ".js")));
  const v = ${JSON.stringify(v)};
  Object.assign(window, { M, D, K, C, L, asOf: v.as_of });
  M.forgetRows(); M.takeChange({ as_of: v.as_of, set: Object.entries(v.rows), gone: [] });
  await D.refresh();
  window.home = (id, x, y) => { const c = M.positions.get(id); C.glide({ k: 1, x: innerWidth * x - c.x - c.w / 2, y: innerHeight * y - c.y }, { T: 0 }); C.setFramed(false); };
  const landed = async () => { for (let m; m !== K.moving;) await (m = K.moving); };
  window.began = (when, land = new Promise((r) => setTimeout(r, 30)).then(landed)) => { window.input = window.flying = when; performance.mark("flight:zero " + performance.now()); land.then(() => { performance.mark("flight:land"); window.landedAt = performance.now(); window.flying = null; }); };
  addEventListener("click", (e) => began(e.timeStamp), true);
  addEventListener("keydown", (e) => began(e.timeStamp), true);
  // Ten agents at work: a row of one of them changes every 100 ms, and the
  // open chat's reply grows by a few words.
  const busy = ${JSON.stringify(busy)}, words = "a reply being written, a few words at a time, ".split(" ");
  let n = 0; const sent = {}, utf8 = new TextEncoder();
  window.work = () => { clearInterval(window.working); window.working = setInterval(() => {
    const id = busy[n++ % busy.length], row = structuredClone(v.rows["task:" + id]);
    row.Task.tokens = { ...row.Task.tokens, output: n };
    M.takeChange({ as_of: v.as_of, set: [["task:" + id, row]], gone: [] });
    D.refresh();
    const open = K.openId;
    if (!open || open === "new") return;
    const chunk = words[n % words.length] + (n % 40 ? " " : "\\n\\n"), at = sent[open] ?? 0;
    if (L.liveArrived({ stream: { running: { Model: open + ".live" }, attempt: 1 }, at: L.logState.pieces.size ? at : 0, chunk })) sent[open] = (L.logState.pieces.size && at ? at : 0) + utf8.encode(chunk).length;
  }, 100); };
  // A new agent under A: what a spawn puts on the map.
  window.spawn = () => {
    const id = "f".repeat(16) + "." + (++n) + ".1", a = v.rows["task:${A}"].Task, now = Date.now(), t = structuredClone(v.rows["task:" + (busy.find((b) => v.rows["task:" + b].Task.owner) ?? "${B}")]);
    const leg = id + "/start", legs = { Legs: { legs: [{ key: leg, began: "start", first: "0".repeat(64), at: now, on: [{ leg: v.rows["legs:${A}"].Legs.leg }] }], leg } };
    Object.assign(t.Task, { id, name: "New agent", owner: "${A}", started_by: "${A}", created: { seq: a.created.seq + 1e6 + n, at: now }, look: { ...t.Task.look, root: a.look.root, slot: a.look.slot }, work: [], ended: null, outcome: null, waiting: { kind: "model", call: id, since: now, streaming: false } });
    window.spawned = id;
    M.takeChange({ as_of: v.as_of, set: [["task:" + id, t], ["legs:" + id, legs]], gone: [] });
    const there = D.refresh();
    began(performance.now(), there.then(() => new Promise((r) => setTimeout(r, 430))));
    return there.then(() => { if (!M.positions.has(id)) throw new Error("a new agent was taken and the map does not show it"); return id; });
  };
  // What a flight writes: the attributes on the map and the card, and the
  // log's entries drawn.
  window.wrote = { attributes: 0, entries: 0, frames: 0 };
  new MutationObserver((rs) => { if (window.flying === null || window.flying === undefined) return; for (const r of rs) { if (r.type === "attributes") wrote.attributes++; else for (const e of r.addedNodes) if (e.classList?.contains("chunk")) wrote.entries++; } })
    .observe(document.getElementById("map"), { subtree: true, childList: true, attributes: true });
  window.job = () => { const m = new Map(); for (let i = 0; i < 6000; i++) m.set("k" + i, { i, s: String(i * 1.7) }); let n = 0; for (const x of m.values()) n += x.s.length; window.jobSum = n; };
  await new Promise((r) => setTimeout(r, 2500));
})()`;

async function open(dev) {
  const { browserContextId } = await send("Target.createBrowserContext");
  const tab = await tabIn(session, browserContextId, { ...dev, cpu: 1 }, INIT), { S, s } = tab;
  // A read the page gave up on is gone before it is answered.
  const gone = (e) => { if (!/Invalid InterceptionId|Session with given id/.test(e.message)) throw e; };
  listeners.add((msg) => { if (msg.sessionId === s && msg.method === "Fetch.requestPaused") serve(msg).catch(gone); });
  async function serve(msg) {
    const { requestId, request } = msg.params, url = new URL(request.url), prefix = `/page/${BUILD}/`;
    const file = url.pathname.startsWith(prefix) && path.join(pageDir, url.pathname.slice(prefix.length));
    const body = (bytes, type) => S("Fetch.fulfillRequest", { requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: type }], body: Buffer.from(bytes).toString("base64") });
    if (request.method !== "GET" || url.pathname === "/view") return S("Fetch.failRequest", { requestId, errorReason: "BlockedByClient" });
    if (url.pathname === "/") return body(documentHtml, "text/html");
    if (file && fs.existsSync(file)) return body(fs.readFileSync(file), file.endsWith(".js") ? "text/javascript" : "application/octet-stream");
    if (url.pathname.startsWith(prefix)) return S("Fetch.continueRequest", { requestId, url: `${HOME}/page/${liveBuild}/${url.pathname.slice(prefix.length)}` });
    return S("Fetch.continueRequest", { requestId });
  }
  await S("Fetch.enable", { patterns: [{ urlPattern: "*" }] });
  await S("Page.navigate", { url: `${HOME}/` });
  await wait(2500);
  await evaluate(S, RIG(view));
  await evaluate(S, `(async () => { for (let i = 0; i < 40; i++) job(); return 1; })()`);
  const least = (await job(tab, 60))[0];
  await S("Emulation.setCPUThrottlingRate", { rate: dev.cpu });
  await evaluate(S, "work(), 1");
  return { ...tab, dev, least, close: () => send("Target.disposeBrowserContext", { browserContextId }) };
}

// The CPU time of `n` runs of the fixed job, each its own task, least first.
async function job({ S }, n) {
  const { events } = await traced(session, () => evaluate(S, `(async () => { for (let i = 0; i < ${n}; i++) await new Promise((r) => setTimeout(() => { performance.mark("the job"); job(); r(); }, 15)); return 1; })()`), MORE);
  const { all, tops } = mainThread(events);
  return events.filter((e) => e.name === "the job" && e.pid === all[0].pid).map((m) => tops.find((t) => t.ts <= m.ts && t.end >= m.ts)?.cpu).filter((c) => c > 0).sort((a, b) => a - b);
}

// ─── The flights ───────────────────────────────────────────────────────────
async function press({ S, dev }, id) {
  const p = await evaluate(S, `(() => { const e = D.nodeEls.get(${JSON.stringify(id)})?.querySelector(".hit"), r = e?.getBoundingClientRect(); if (!r) return null; const x = r.x + r.width / 2, y = r.y + r.height / 2; return document.elementFromPoint(x, y)?.closest(".node") === e.closest(".node") ? { x, y } : null; })()`);
  if (!p) { await evaluate(S, `began(performance.now()); K.go(${JSON.stringify(id)}); 1`); return "its link"; }
  if (dev.touch) {
    await S("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ ...p, id: 0, radiusX: 4, radiusY: 4, force: 1 }] });
    await S("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  } else for (const type of ["mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type, ...p, button: "left", clickCount: 1 });
  return "a press";
}
const escape = async ({ S }) => { for (const type of ["keyDown", "keyUp"]) await S("Input.dispatchKeyEvent", { type, key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 }); };
/** @type {[string, (t: any) => Promise<any>, ((t: any) => Promise<any>)?][]} */
const FLIGHTS = [
  ["open, cold", (t) => press(t, A), async (t) => { await evaluate(t.S, `home("${A}", .5, .4), 1`); await t.S("Network.clearBrowserCache"); }],
  ["close", (t) => escape(t)],
  ["open, warm", (t) => press(t, A)],
  ["switch", (t) => press(t, B)],
  ["switch back", (t) => press(t, A)],
  ["spawn", (t) => evaluate(t.S, "spawn()"), async (t) => { await escape(t); await wait(1200); }],
];

function read(events, wrote) {
  const { all, tops } = mainThread(events);
  const marks = events.filter((e) => e.name.startsWith("flight:"));
  const zero = marks.find((e) => e.name.startsWith("flight:zero")), land = marks.find((e) => e.name === "flight:land");
  if (!zero || !land) throw new Error(`the trace has no whole flight: ${marks.map((m) => m.name).join(", ")}`);
  const t0 = zero.ts - (+zero.name.split(" ")[1] - wrote.input) * 1000, t1 = land.ts;
  // The tab's own frames, from Chromium's frame reporter.
  const pid = all[0].pid, begun = new Map(), frames = [];
  for (const e of events) if (e.name === "PipelineReporter" && e.pid === pid) {
    const id = e.id2?.local ?? e.id;
    if (e.ph === "b") begun.set(id, e); else if (e.ph === "e" && begun.has(id)) { const b = begun.get(id); frames.push({ from: b.ts, to: e.ts, ...(b.args.chrome_frame_reporter ?? b.args.frame_reporter ?? {}) }); begun.delete(id); }
  }
  const within = (a, b) => tops.filter((t) => t.end > a && t.ts < b);
  // One frame may be reported twice: when the compositor showed it, and when
  // what the page drew for it followed. It is shown at the first.
  const due = new Map(), at = (f) => f.state.startsWith("STATE_PRESENTED") ? (f.to - t0) / 1000 : Infinity;
  for (const f of frames) if (f.from >= t0 && f.from < t1 && f.state !== "STATE_NO_UPDATE_DESIRED") due.set(f.frame_sequence, Math.min(at(f), due.get(f.frame_sequence) ?? Infinity));
  const shown = [...new Set([...due.values()].filter(Number.isFinite))].sort((a, b) => a - b);
  const longest = (l) => Math.max(0, ...l.map((t) => t.cpu));
  return {
    first: shown[0] ?? NaN, due: due.size, dropped: due.size - shown.length, still: Math.max(0, ...shown.slice(1).map((t, i) => t - shown[i])),
    longest: longest(within(t0, t1)), after: longest(within(t1, t1 + 3e5)), main: within(t0, t1 + 3e5).reduce((s, t) => s + t.cpu, 0), took: (t1 - t0) / 1000,
    built: wrote.entries, wrote: wrote.attributes,
  };
}
// The flight begun last, landed.
const landing = (t) => evaluate(t.S, `(async () => { for (const end = performance.now() + 20000; !(window.landedAt > window.input);) { if (performance.now() > end) throw new Error("a flight has not landed in 20 s"); await new Promise((r) => setTimeout(r, 50)); } return 1; })()`);
async function measure(t, fly) {
  const slowed = quantile(await job(t, 20), .5) / (t.least * t.dev.cpu);
  await evaluate(t.S, "wrote.attributes = wrote.entries = 0, 1");
  let how;
  const { events } = await traced(session, async () => { await wait(150); how = await fly(t); await landing(t); await wait(500); }, MORE);
  const w = await evaluate(t.S, "({ ...wrote, input: window.input })");
  const m = read(events, w);
  for (const k of ["longest", "after", "main"]) m[k] /= slowed;
  return { ...m, slowed, load: load(), how, events };
}

// How a flight looks: SHOTS moments of it, the clocks slowed, side by side.
const SHOTS = 8, EVERY = 40, SLOW = 120;
async function filmed(t, name, fly) {
  const { S, dev } = t, cells = [], now = () => evaluate(S, "performance.now() - window.began0");
  await S("Animation.enable");
  await S("Animation.setPlaybackRate", { playbackRate: 1 / SLOW });
  await evaluate(S, "slowed(" + SLOW + "), window.began0 = performance.now(), 1");
  await fly(t);
  for (let i = 0; i < SHOTS; i++) {
    const wanted = i * EVERY;
    for (let at; (at = await now()) < wanted;) await wait(Math.min(200, (wanted - at) * SLOW));
    const from = await now(), { data } = await S("Page.captureScreenshot", { format: "jpeg", quality: 90 });
    cells.push({ after: Math.round((from + await now()) / 2), data });
  }
  await S("Animation.setPlaybackRate", { playbackRate: 1 });
  await evaluate(S, "slowed(1), 1");
  await landing(t);
  const w = dev.touch ? 240 : 480, sheet = await tabIn(session, undefined, { w: 4 * (w + 12) + 12, h: 2 * (Math.round(w * dev.h / dev.w) + 40) + 12, dpr: 1, cpu: 1, touch: false }, "");
  await evaluate(sheet.S, `(async () => { document.body.innerHTML = ${JSON.stringify(`<style>body{margin:12px;display:grid;grid-template-columns:repeat(4,${w}px);gap:12px;font:15px sans-serif;background:#fff}figure{margin:0}img{width:100%;display:block;outline:1px solid #ccc}figcaption{padding:4px 0}</style>${cells.map((c) => `<figure><figcaption>${c.after} ms</figcaption><img src="data:image/jpeg;base64,${c.data}"></figure>`).join("")}`)}; await Promise.all([...document.images].map((i) => i.decode())); return 1; })()`);
  const { data } = await sheet.S("Page.captureScreenshot", { format: "png", captureBeyondViewport: true });
  fs.mkdirSync(film, { recursive: true });
  const file = path.join(film, `${dev.name}-${name.replace(/\W+/g, "-")}.png`);
  fs.writeFileSync(file, Buffer.from(data, "base64"));
  await send("Target.closeTarget", { targetId: sheet.targetId });
  console.log(`  ${file}`);
}

/** @type {any[]} */
const results = [];
const med = (xs) => quantile(xs.filter((x) => !Number.isNaN(x)), .5) ?? NaN;
for (const dev of [DESKTOP, PHONE]) {
  if (only && dev.name !== only) continue;
  const t = await open(dev);
  console.log(`${dev.name} ${dev.w}x${dev.h}, CPU ${dev.cpu}x slower; ${await evaluate(t.S, "M.positions.size")} nodes, ${busy.length} agents at work; the fixed job takes ${t.least.toFixed(1)} ms at least; load ${load()}`);
  if (film) {
    for (const [name, fly, before] of FLIGHTS) { if (before) await before(t); await wait(1200); await filmed(t, name, fly); }
    await t.close();
    continue;
  }
  const by = new Map(FLIGHTS.map(([n]) => [n, []]));
  for (let r = 0; r < runs; r++) for (const [name, fly, before] of FLIGHTS) {
    if (before) await before(t);
    await wait(700);
    const m = await measure(t, fly);
    if (raw) fs.writeFileSync(`${raw}-${dev.name}-${name.replace(/\W+/g, "-")}.json`, JSON.stringify(m.events));
    delete m.events;
    by.get(name).push(m);
    if (name === "spawn") { await evaluate(t.S, "M.takeChange({ as_of: window.asOf, set: [], gone: ['task:' + spawned, 'legs:' + spawned] }), D.refresh().then(() => 1)"); await wait(800); }
  }
  for (const [name, ms] of by) {
    const m = Object.fromEntries(["first", "due", "dropped", "still", "longest", "after", "main", "took", "built", "wrote", "slowed"].map((k) => [k, med(ms.map((x) => x[k]))]));
    results.push({ device: dev.name, flight: name, how: ms[0].how, ...m, runs: ms });
    console.log(`  ${name.padEnd(12)} first ${(Number.isNaN(m.first) ? "-" : m.first.toFixed(0)).padStart(4)} ms  dropped ${m.dropped} of ${m.due}, still ${m.still.toFixed(0)} ms at most  longest ${m.longest.toFixed(1).padStart(6)} ms, after ${m.after.toFixed(1)}  main ${m.main.toFixed(0).padStart(4)} ms  took ${m.took.toFixed(0)}  built ${m.built}, wrote ${m.wrote}, slowed ${m.slowed.toFixed(1)}x${ms[0].how ? `  (by ${ms[0].how})` : ""}`);
  }
  if (t.errors.length) console.log(`  page errors: ${[...new Set(t.errors)].slice(0, 5).join("; ")}`);
  await t.close();
}
if (opt("--json", null)) fs.writeFileSync(opt("--json"), JSON.stringify(results, null, 1));
let over = 0;
if (check) for (const { device, flight, longest, built } of results) {
  if (flight === "spawn") continue;
  const most = device === "phone" ? 50 : 16.7;
  if (longest > most) { over++; console.log(`FAIL ${device}, ${flight}: a task of ${longest.toFixed(1)} ms of CPU in the flight, over ${most}`); }
  if (built) { over++; console.log(`FAIL ${device}, ${flight}: ${built} log entries drawn in the flight, not 0`); }
}
close();
process.exit(over ? 1 : 0);
