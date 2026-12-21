// One headless Chromium over the DevTools protocol, and what the app-perf
// demos read off its main thread. Shared by measure.mjs and deltas.mjs.
import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

export const wait = (ms) => new Promise((r) => setTimeout(r, ms));
export const load = () => fs.readFileSync("/proc/loadavg", "utf8").split(" ").slice(0, 3).join(" ");
// Bytes as kB; the `p` quantile of numbers; their p50/p95/max, each as
// `fmt` writes it.
export const kb = (b) => `${(b / 1e3).toFixed(b < 1e4 ? 1 : 0)} kB`;
export const quantile = (xs, p) => [...xs].sort((a, b) => a - b)[Math.min(xs.length - 1, Math.floor(p * xs.length))];
export const spread = (xs, fmt) => (xs.length ? `${fmt(quantile(xs, 0.5))}/${fmt(quantile(xs, 0.95))}/${fmt(Math.max(...xs))}` : "none");
export const PHONE = { name: "phone", w: 390, h: 844, dpr: 2, touch: true, cpu: 4 };
export const DESKTOP = { name: "desktop", w: 1920, h: 1080, dpr: 1, touch: false, cpu: 1 };
// The networks between Max's phone and his home brain: a round trip in ms,
// and bits a second each way. `none` is the box's own loopback.
export const NETS = {
  none: null,
  phone: { name: "phone", rtt: 150, down: 10e6, up: 3e6 },
  weak: { name: "weak", rtt: 400, down: 1e6, up: 0.5e6 },
};
export function netNamed(name) {
  if (!(name in NETS)) throw new Error(`no network ${name}: want one of ${Object.keys(NETS).join(", ")}`);
  return NETS[name];
}

// A TCP proxy on 127.0.0.1 to `target` (http://HOST:PORT) that carries
// every connection over one link of `net`: each direction's bytes queue for
// its rate, shared by all connections as a phone's are, then take half the
// round trip. A new connection's first bytes wait 2 round trips more, its
// TCP and TLS handshakes. While more than a lane's bandwidth-delay product
// is queued in it, the proxy stops reading from the senders, so a sender
// sees a slow reader as it would behind a real link. Set `.net` to change
// the link, null for none. `.conns` holds each connection's first request
// line and its bytes up and down, as they crossed the link, handshakes
// included. It models no loss and no slow start.
export async function throttled(target, net0 = null) {
  const { hostname, port } = new URL(target);
  const link = { net: net0, conns: [], url: null };
  const lane = () => ({ free: 0, last: 0, queued: 0, paused: new Set() });
  const lanes = { up: lane(), down: lane() };
  const full = (dir) => link.net && lanes[dir].queued > (link.net[dir] / 8) * (link.net.rtt / 1000);
  // `bytes` sent into lane `dir` now: when they reach the other end.
  const arrival = (dir, bytes) => {
    const n = link.net, lane = lanes[dir], now = performance.now();
    if (!n) return (lane.last = Math.max(now, lane.last));
    lane.free = Math.max(now, lane.free) + (bytes * 8 * 1000) / n[dir];
    return (lane.last = Math.max(lane.free + n.rtt / 2, lane.last));
  };
  // Each direction of a connection a queue, delivered in order: timers
  // alone would reorder chunks due within a millisecond of each other. Its
  // close goes behind the bytes before it, each side half-open meanwhile.
  const carry = (from, to, dir, conn) => {
    const queue = [];
    let timer = null;
    const pump = () => {
      timer = null;
      while (queue.length && queue[0].at <= performance.now()) {
        const { chunk } = queue.shift();
        if (chunk === null) { to.end(); continue; }
        conn[dir] += chunk.length;
        lanes[dir].queued -= chunk.length;
        if (!to.destroyed) to.write(chunk);
      }
      if (!full(dir)) { for (const s of lanes[dir].paused) s.resume(); lanes[dir].paused.clear(); }
      if (queue.length) timer = setTimeout(pump, Math.max(1, queue[0].at - performance.now()));
    };
    const push = (at, chunk) => { queue.push({ at, chunk }); if (!timer) pump(); };
    from.on("data", (chunk) => {
      if (dir === "up" && conn.first === null) conn.first = chunk.toString("latin1").split("\r\n")[0];
      const at = arrival(dir, chunk.length);
      lanes[dir].queued += chunk.length;
      push(Math.max(at, conn.ready), chunk);
      if (full(dir)) { from.pause(); lanes[dir].paused.add(from); }
    }).on("end", () => push(lanes[dir].last, null))
      .on("error", () => to.destroy());
  };
  const server = net.createServer({ allowHalfOpen: true }, (client) => {
    const opened = performance.now();
    const conn = { first: null, up: 0, down: 0, opened, ready: link.net ? opened + 2.5 * link.net.rtt : 0 };
    link.conns.push(conn);
    const brain = net.connect({ port: +port, host: hostname, allowHalfOpen: true });
    carry(client, brain, "up", conn);
    carry(brain, client, "down", conn);
  });
  await new Promise((ok, no) => server.once("error", no).listen(0, "127.0.0.1", ok));
  server.unref();
  link.url = `http://127.0.0.1:${server.address().port}`;
  link.close = () => server.close();
  return link;
}

function executable() {
  if (process.env.CHROME) return process.env.CHROME;
  const cache = path.join(os.homedir(), ".cache/ms-playwright");
  const b = fs.readdirSync(cache).filter((d) => /^chromium-\d+$/.test(d)).sort((a, c) => c.split("-")[1] - a.split("-")[1]);
  if (!b.length) throw new Error(`no Chromium in ${cache}: set CHROME to one`);
  return path.join(cache, b[0], "chrome-linux64/chrome");
}

// Chromium started with its profile in `dir`, killed and its profile
// removed when this process exits, and killed by the kernel when this
// process dies any other way (SIGKILL, a timeout): `setpriv --pdeathsig`,
// since an orphaned Chromium would run on under systemd. Its GPU is SwiftShader, and it
// composites on it as a phone composites on its GPU: with --disable-gpu
// it would composite in software, reading every WebGL canvas back onto
// the main thread at each commit (40 ms a frame for a full-screen one on
// the phone slowed 4x, against 0.4 composited on the GPU). It rasters on
// the CPU: with SwiftShader's GPU raster, the raster time the demos read
// stays ~0.1 ms whatever the map draws. CHROME_FLAGS replaces the
// flags. Its session is `connect`'s.
export async function launch(dir) {
  const profile = fs.mkdtempSync(path.join(dir, "chrome-profile.ignore-"));
  const proc = spawn("setpriv", ["--pdeathsig", "KILL", "--", executable(), "--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`,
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
  const browser = await connect(webSocketDebuggerUrl);
  return { ...browser, pid: proc.pid, close: () => { browser.close(); cleanup(); } };
}

// A DevTools session with the browser at `url`, its `ws://…/devtools/browser/…`
// address: `send(method, params, sessionId)`, and `listeners` hear every event.
export async function connect(url) {
  const ws = new WebSocket(url);
  await new Promise((ok, no) => {
    ws.addEventListener("open", ok, { once: true });
    ws.addEventListener("error", () => no(new Error(`no DevTools session at ${url}`)), { once: true });
  });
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
  return { send, listeners, close: () => ws.close() };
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
