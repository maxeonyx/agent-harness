// The fast page's soak (docs/fast-page.md, its Checks section): a
// throwaway brain on the scripted model carrying the shape of Max's work,
// ten agents streaming, and the page open on it, checked against the
// plan's budgets, black-box: what the browser traces and what crosses the
// link, never the page's own variables.
//
//   node demos/soak/soak.mjs [--quick] [--work X] [--brain NAME]
//   node demos/soak/soak.mjs --long [--hours H] [--work X] [--brain NAME]
//   node demos/soak/soak.mjs --tab WS-URL --url TEXT [--secs S]
//
// The work is the 17 Dec 2026 work brain's shape (TODAY below: its
// projects' sizes, about three legs a task, and the Claude Code
// transcripts it imported, each a tail on the harness row) times X:
// each project X times bigger, as fork trees each leg of which spawns a
// wave, and X times the transcripts, as one-line session files its
// machine limb imports. The ten streamers are chats replying a line every
// 250 ms. Today's brain derives every row on each fold, so building the
// work costs it the square of its size: X = 1 takes about two minutes at
// one core, and X = 10 hours.
//
// `--quick` (the default) is the per-PR check, minutes, on a desktop-sized
// tab, asserting the budgets that are counts, which load can't move:
//   idle-animation-frames  the map panned off every node while the
//                          streamers stream: animation frame callbacks
//                          in 30 s (0)
//   idle-wakeups           the page's own timers and animation frames, a
//                          4 s (1: the keepalive). What the link delivers
//                          is idle-link-messages, reported: until V2 the
//                          link sends every tab every agent's stream.
//   idle-layouts           projects laid out in that window beyond the
//                          link's changes to them (0: none from time)
//   spawn-layouts          the same over three spawns, one at a time (0)
//   usage-tick-bytes       what a usage reading adds to the link: the
//                          bytes the rows outside the answering chat's own
//                          carry over a turn whose response reports usage,
//                          less the same turn's without (1000)
// A change to a project is a Step that sets one of its `legs:` rows to new
// content, or adds, removes or changes the graph of one of its `task:`
// rows (its parent, state, outcome, end and closing). A layout is a
// call into layout-worker.js on a worker, as the trace shows it.
//
// `--long` (hours, default 8) is the run after a version's PRs are in, on
// the phone profile (390x844, DPR 2, CPU 4x slower): the work grows from X
// (default 1) to 10x through the run, the streamers stream throughout,
// and each minute a sample of the tab's JS heap, DOM nodes, and the
// longest task since the last (from a PerformanceObserver the soak puts
// in the tab), and every 10 min the renderer's and GPU's private
// footprint (a light memory dump), into .drive.ignore/NAME/long.jsonl. It
// reports the longest task and the heap and footprint at the start, end
// and peak; no limits yet (`-`): V4 sets the longest task's, T0 the 8 h
// memory's.
//
// `--tab` reads one tab of a browser that is already open, read-only: the
// first page target whose URL contains TEXT, in the browser whose DevTools
// socket is WS-URL (`ws://…/devtools/browser/…`, as its
// DevToolsActivePort file names it). Over S seconds (default 30) as it is,
// visible or not, without moving anything: animation frames, timers,
// layouts, link messages and bytes, the longest task, and the JS heap, DOM
// nodes and renderer footprint. It never navigates, reloads, opens or
// closes a tab, and never evaluates anything that writes: only
// `document.visibilityState`. Each version's before and after on Max's own
// tab are this. It adds no budget limits: his tab's work is whatever it is.
//
// Every line `budget NAME VALUE UNIT LIMIT` is a budget (LIMIT `-`:
// reported, none yet); a value over its limit fails the run, as `dev/check`
// reads them (docs/dev-loop.md, 2.6). Every run also fails on a page error
// or a panic in the brain's log, and ends its browser and brain.
//
// The quick and long runs run capped, as Max's machine needs: the run, its
// Chromium and its brain (`drive.mjs up --slice`) together in
// harness-soak.slice, at one core (CPUQuota=100%), the lowest IO weight,
// idle IO priority and nice 19. Only the build before it runs outside the
// cap, as any `drive.mjs up` builds. The agents' tool calls run in their
// limb's slices, but the soak's agents call no tool except spawn. `--tab`
// runs no brain or browser, so it runs as it is started.
//
// Each version's PR adds its budgets here.
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { connect, DESKTOP, kb, launch, PHONE, tabIn, traced, wait } from "../app-perf/chromium.mjs";

const repo = path.resolve(import.meta.dirname, "../..");
const SLICE = "harness-soak.slice";
// The work brain's shape on 17 Dec 2026, from its /view: 776 tasks in 9
// projects shown, 3.3 legs a task, 6969 transcripts' tails.
const TODAY = { projects: [648, 114, 7, 2, 1, 1, 1, 1, 1], tails: 6969 };
const STREAMERS = 10;

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const at = args.indexOf(name);
  return at < 0 ? fallback : args.splice(at, 2)[1] ?? die(`${name} needs a value`);
};
const flag = (name) => { const at = args.indexOf(name); return at >= 0 && args.splice(at, 1).length > 0; };
function die(why) { console.error(why); process.exit(2); }

const tab = option("--tab"), url = option("--url"), secs = Number(option("--secs", 30));
const long = flag("--long"), hours = Number(option("--hours", 8));
flag("--quick");
const work = Number(option("--work", 1)), name = option("--brain", "soak");
if (args.length) die(`unknown: ${args.join(" ")}`);
if (tab && !url) die("--tab needs --url TEXT: which of its pages to read");

const budgets = [];
function budget(what, value, unit, limit = "-") {
  budgets.push({ what, value, unit, limit });
  console.log(`budget ${what} ${Number.isInteger(value) ? value : value.toFixed(2)} ${unit} ${limit}`);
}
const breached = () => budgets.filter((b) => b.limit !== "-" && b.value > b.limit);

// Builds, then runs this same command again in the soak's slice.
function capped() {
  execFileSync("cargo", ["build", "-q", "--release", "--bins", "--example", "act"], { cwd: repo, stdio: "inherit" });
  const set = spawnSync("systemctl", ["--user", "set-property", "--runtime", SLICE, "CPUQuota=100%", "IOWeight=1"], { encoding: "utf8" });
  if (set.status !== 0) die(`the soak runs capped, in ${SLICE}, and systemd said: ${(set.error?.message ?? set.stderr).trim()}`);
  const run = spawnSync("systemd-run", ["--user", "--quiet", "--scope", "--collect", `--slice=${SLICE}`, "--",
    "ionice", "-c3", "nice", "-n19", process.execPath, ...process.argv.slice(1)], { stdio: "inherit" });
  process.exit(run.status ?? 1);
}

// ─── The throwaway brain and its work ─────────────────────────────────────
const at = path.join(repo, ".drive.ignore", name);
const drive = (...a) => execFileSync(process.execPath, [path.join(repo, "dev/drive.mjs"), ...a, "--brain", name], { cwd: repo, encoding: "utf8" }).trim();
const port = () => fs.readFileSync(path.join(at, "port"), "utf8").trim();
const view = async () => (await fetch(`http://127.0.0.1:${port()}/view`)).json();

// A task with `n - 1` below it, as its mandate's script: about √n
// children, spawned in three waves, so it has about four legs.
function tree(n) {
  if (n === 1) return "Leaf.\nsay done";
  const k = Math.min(n - 1, Math.ceil(Math.sqrt(n - 1)));
  const sizes = Array.from({ length: k }, (_, i) => Math.floor((n - 1) / k) + (i < (n - 1) % k ? 1 : 0));
  const per = Math.ceil(k / 3), waves = [];
  for (let i = 0; i < k; i += per) waves.push(sizes.slice(i, i + per));
  return ["Node.", ...waves.map((w, i) => `tool spawn ${JSON.stringify({ fork: w.map((s, j) => ({ name: `w${i}-${j}`, mandate: tree(s) })) })}`), "say ok"].join("\n");
}

// One-line Claude Code sessions, a tail each once imported.
function transcripts(dir, from, count) {
  for (let i = from; i < from + count; i++) {
    const project = path.join(dir, `-soak-p${i % 100}`);
    fs.mkdirSync(project, { recursive: true });
    const id = `00000000-0000-4000-8000-${String(i).padStart(12, "0")}`;
    fs.writeFileSync(path.join(project, `${id}.jsonl`), JSON.stringify({ parentUuid: null, isSidechain: false, userType: "external", cwd: "/soak",
      sessionId: id, version: "2.0.0", type: "user", message: { role: "user", content: `Soak words ${i}.` }, uuid: `u${i}`, timestamp: new Date(Date.UTC(2026, 11, 1) + i * 1000).toISOString(), origin: { kind: "human" } }) + "\n");
  }
}

const tails = async () => (await view()).rows.harness?.Harness.outside.tails.length ?? 0;
const chats = [];
function chat(words) { const id = drive("chat", "chat", path.join(at, "work"), words); chats.push(id); return id; }
const settle = (id, s) => drive("settle", id, "--timeout", String(s));

// Adds `x` times today's projects and transcripts, and waits for them.
let transcribed = 0;
async function grow(x) {
  const t0 = Date.now();
  const roots = TODAY.projects.map((n) => chat(tree(Math.max(1, Math.round(n * x)))));
  for (const r of roots) settle(r, 7200);
  const tasks = Object.keys((await view()).rows).filter((k) => k.startsWith("task:")).length;
  console.log(`work: ${tasks} tasks in ${((Date.now() - t0) / 1000).toFixed(0)} s`);
  // After the tasks: today each fold derives every tail again.
  const want = Math.round(TODAY.tails * x);
  transcripts(path.join(at, "transcripts"), transcribed, want);
  transcribed += want;
  while ((await tails()) < transcribed) await wait(5000);
  console.log(`work: ${transcribed} tails in ${((Date.now() - t0) / 1000).toFixed(0)} s`);
}
// Streams for the whole run: four lines a second.
const streamer = () => chat(`Stream.\nslow 250 long ${Math.ceil((long ? hours * 3600 : 3600) * 4)}`);

async function brain() {
  try { drive("down", "--wipe"); } catch { /* none yet */ }
  fs.mkdirSync(path.join(at, "work"), { recursive: true });
  fs.mkdirSync(path.join(at, "transcripts"), { recursive: true });
  const offer = JSON.stringify({ projects: path.join(at, "transcripts"), machine: "soak-box" });
  drive("up", "scripted", "--slice", SLICE, "--offer", `transcripts=${offer}`);
}

// ─── What crosses the link ────────────────────────────────────────────────
// Each frame the tab received, and each project's graph as the frames left
// it: a task's root, its graph's digest, and each legs row's.
function link(browser, session) {
  const frames = [], roots = new Map(), graphs = new Map(), legs = new Map();
  const graph = (t) => JSON.stringify([t.started_by, t.waiting?.kind, t.outcome?.kind, t.ended, t.closing]);
  // The projects a frame changed.
  const changed = (rows, gone) => {
    const touched = new Set();
    for (const [k, v] of rows) {
      const [kind, id] = [k.slice(0, k.indexOf(":")), k.slice(k.indexOf(":") + 1)];
      if (kind === "task") {
        roots.set(id, v.Task.look.root);
        const g = graph(v.Task);
        if (graphs.get(id) !== g) touched.add(v.Task.look.root);
        graphs.set(id, g);
      } else if (kind === "legs") {
        const l = JSON.stringify(v);
        if (legs.get(id) !== l) touched.add(roots.get(id) ?? id);
        legs.set(id, l);
      }
    }
    for (const k of gone) {
      const id = k.slice(k.indexOf(":") + 1);
      if (k.startsWith("task:") && graphs.delete(id)) touched.add(roots.get(id) ?? id);
      if (k.startsWith("legs:")) legs.delete(id);
    }
    return touched;
  };
  browser.listeners.add((m) => {
    if (m.sessionId !== session || m.method !== "Network.webSocketFrameReceived" || m.params.response.opcode !== 1) return;
    const text = m.params.response.payloadData, f = { at: Date.now(), bytes: Buffer.byteLength(text), kind: text.slice(2, text.indexOf('"', 2)), set: [] };
    if (f.kind === "View" || f.kind === "Step") {
      const d = JSON.parse(text)[f.kind];
      f.set = f.kind === "View" ? Object.entries(d.rows) : d.set.map(([k, v]) => [k, v]);
      f.sizes = f.set.map(([k, v]) => [k, Buffer.byteLength(JSON.stringify(v))]);
      f.changes = changed(f.set, d.gone ?? []).size;
      delete f.set;
    }
    frames.push(f);
  });
  const since = (t) => frames.filter((f) => f.at >= t);
  return { frames, since, changes: (t) => since(t).reduce((n, f) => n + (f.changes ?? 0), 0) };
}

// ─── What the trace says ──────────────────────────────────────────────────
// Counts in the renderer showing a page at an address starting `prefix`.
function counted(events, prefix) {
  const started = events.find((e) => e.name === "TracingStartedInBrowser");
  const frame = started?.args.data.frames?.find((f) => f.url?.startsWith(prefix) && !f.parent);
  const pid = frame?.processId ?? events.find((e) => e.name === "TracingStartedInPage")?.pid;
  if (pid === undefined) throw new Error(`the trace shows no page at ${prefix}`);
  const names = new Map(events.filter((e) => e.pid === pid && e.ph === "M" && e.name === "thread_name").map((e) => [e.tid, e.args.name]));
  const main = [...names].find(([, n]) => n === "CrRendererMain")?.[0];
  const on = events.filter((e) => e.pid === pid);
  const mainly = (n) => on.filter((e) => e.tid === main && e.name === n).length;
  const tasks = on.filter((e) => e.tid === main && e.ph === "X" && (e.name === "ThreadControllerImpl::RunTask" || e.name === "RunTask"));
  return {
    frames: mainly("FireAnimationFrame"), timers: mainly("TimerFire"), commits: mainly("Commit"),
    layouts: on.filter((e) => e.tid !== main && e.name === "FunctionCall" && e.args.data?.url?.endsWith("/layout-worker.js")).length,
    longest: Math.max(0, ...tasks.map((t) => t.dur / 1000)),
  };
}

// The renderer's and the GPU process's private footprint in MB.
async function footprint(browser, pid) {
  const events = [];
  const collect = (m) => { if (m.method === "Tracing.dataCollected") events.push(...m.params.value); };
  browser.listeners.add(collect);
  const done = new Promise((ok) => browser.listeners.add(function l(m) { if (m.method === "Tracing.tracingComplete") { browser.listeners.delete(l); ok(); } }));
  await browser.send("Tracing.start", { traceConfig: { includedCategories: ["disabled-by-default-memory-infra"], excludedCategories: ["*"], memoryDumpConfig: { triggers: [] } }, transferMode: "ReportEvents" });
  await browser.send("Tracing.requestMemoryDump", { deterministic: false, levelOfDetail: "light" });
  await browser.send("Tracing.end");
  await done;
  browser.listeners.delete(collect);
  const procs = (await browser.send("SystemInfo.getProcessInfo")).processInfo;
  const gpu = procs.find((p) => p.type === "gpu")?.id;
  const mb = (p) => {
    const t = events.filter((e) => e.ph === "v" && e.pid === p).map((e) => e.args.dumps.process_totals).find(Boolean);
    return t ? parseInt(t.private_footprint_bytes, 16) / 2 ** 20 : NaN;
  };
  return { renderer: mb(pid), gpu: mb(gpu) };
}

async function metrics(S) {
  const m = Object.fromEntries((await S("Performance.getMetrics")).metrics.map((x) => [x.name, x.value]));
  return { heap: m.JSHeapUsedSize / 2 ** 20, nodes: m.Nodes };
}

// Traces the tab for `s` seconds as it is, and reports what it did.
async function idle(browser, S, l, prefix, s, limits) {
  const from = Date.now();
  const { events } = await traced(browser, () => wait(s * 1000));
  const c = counted(events, prefix), frames = l.since(from);
  budget("idle-animation-frames", c.frames, "frames", limits ? 0 : "-");
  budget("idle-wakeups", ((c.frames + c.timers) * 4) / s, "per-4s", limits ? 1 : "-");
  budget("idle-layouts", Math.max(0, c.layouts - l.changes(from)), "layouts", limits ? 0 : "-");
  budget("idle-link-messages", frames.length, "messages");
  budget("idle-link-bytes", frames.reduce((n, f) => n + f.bytes, 0), "bytes");
  console.log(`  in ${s} s: ${c.frames} animation frames, ${c.timers} timers, ${c.commits} commits, ${c.layouts} layouts for ${l.changes(from)} changes to projects, ${frames.length} link messages (${kb(frames.reduce((n, f) => n + f.bytes, 0))}), longest task ${c.longest.toFixed(0)} ms`);
  return c;
}

// ─── The page ─────────────────────────────────────────────────────────────
// Watches what crosses the link and opens the brain's page.
async function open(browser, dev, init = "") {
  const { browserContextId } = await browser.send("Target.createBrowserContext");
  const t = await tabIn(browser, browserContextId, dev, init);
  await t.S("Network.enable");
  await t.S("Performance.enable");
  const l = link(browser, t.s);
  await t.S("Page.navigate", { url: `http://127.0.0.1:${port()}/` });
  await until(t.S, "document.querySelectorAll('#nodes .node').length > 0", 120);
  await wait(5000);
  return { ...t, l };
}
async function evaluate(S, expression) {
  const r = await S("Runtime.evaluate", { expression, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}
async function until(S, expression, s) {
  for (const end = Date.now() + s * 1000; !(await evaluate(S, expression));) {
    if (Date.now() > end) throw new Error(`waited ${s} s for ${expression}`);
    await wait(250);
  }
}

// Drags the map until no node is in the viewport, as Max pans away.
const inView = `[...document.querySelectorAll('#nodes .node')].filter((n) => { const r = n.getBoundingClientRect(); return r.right > 0 && r.bottom > 0 && r.left < innerWidth && r.top < innerHeight; }).length`;
async function panAway(S, dev) {
  const mouse = (type, x, y) => S("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  for (let i = 0; i < 20 && (await evaluate(S, inView)) > 0; i++) {
    const [x, y] = await evaluate(S, `(() => { for (let y = innerHeight - 20; y > 20; y -= 40) for (let x = 20; x < innerWidth / 2; x += 40) { const e = document.elementFromPoint(x, y); if (e && e.closest('#map') && !e.closest('.node, #panel, .offscreen, a, button')) return [x, y]; } return [20, innerHeight - 20]; })()`);
    await mouse("mousePressed", x, y);
    for (let k = 1; k <= 10; k++) await mouse("mouseMoved", x + (k * dev.w) / 10, y + (k * dev.h) / 10);
    await mouse("mouseReleased", x + dev.w, y + dev.h);
    await wait(1500);
  }
  const left = await evaluate(S, inView);
  if (left > 0) throw new Error(`${left} nodes still in view after panning away`);
}

// ─── The runs ─────────────────────────────────────────────────────────────
async function soak() {
  let browser;
  const errors = [];
  try {
    await brain();
    await grow(work);
    for (let i = 0; i < STREAMERS; i++) streamer();
    const probe = chat("Probe.\nsay ready");
    settle(probe, 120);
    browser = await launch(at);
    const t = await open(browser, long ? PHONE : DESKTOP, long ? LONGTASKS : "");
    errors.push(...t.errors);
    if (long) await longRun(browser, t);
    else await quick(browser, t, probe);
    errors.push(...t.errors.filter((e) => !errors.includes(e)));
  } finally {
    browser?.close();
    const log = fs.existsSync(path.join(at, "brain.log")) ? fs.readFileSync(path.join(at, "brain.log"), "utf8") : "";
    const panics = log.split("\n").filter((x) => /panicked/.test(x));
    try { drive("down", "--wipe"); } catch (e) { console.error(`the brain did not go down: ${e.message}`); }
    if (panics.length) { console.log(`the brain panicked:\n  ${panics.slice(0, 5).join("\n  ")}`); process.exitCode = 1; }
  }
  if (errors.length) { console.log(`the page's errors:\n  ${errors.slice(0, 10).join("\n  ")}`); process.exitCode = 1; }
  const over = breached();
  if (over.length) { console.log(`over budget: ${over.map((b) => `${b.what} ${b.value} > ${b.limit}`).join(", ")}`); process.exitCode = 1; }
  else if (!process.exitCode) console.log("within every budget");
}

async function quick(browser, t, probe) {
  const prefix = `http://127.0.0.1:${port()}/`;
  console.log("idle, panned off every node, ten agents streaming:");
  await panAway(t.S, DESKTOP);
  await wait(3000);
  await idle(browser, t.S, t.l, prefix, 30, true);

  console.log("three spawns, one at a time:");
  const from = Date.now();
  const { events } = await traced(browser, async () => {
    for (let i = 0; i < 3; i++) {
      drive("say", probe, `Spawn ${i}.\ntool spawn ${JSON.stringify({ fork: [{ name: `s${i}`, mandate: "say done" }] })}\nsay spawned`);
      settle(probe, 120);
      await wait(3000);
    }
  });
  const c = counted(events, prefix), changes = t.l.changes(from);
  console.log(`  ${c.layouts} layouts for ${changes} changes to projects`);
  budget("spawn-layouts", Math.max(0, c.layouts - changes), "layouts", 0);

  // Bytes outside the chat's own rows over one turn on it.
  const turn = async (words) => {
    const t0 = Date.now();
    drive("say", probe, words);
    settle(probe, 120);
    await wait(3000);
    return t.l.since(t0).flatMap((f) => f.sizes ?? []).filter(([k]) => !k.endsWith(probe)).reduce((n, [, b]) => n + b, 0);
  };
  const plain = await turn("Plain.\nsay quiet");
  const used = await turn("Used.\nused 61/30 say quiet");
  console.log(`  a turn moved ${kb(plain)} of other rows, and ${kb(used)} when its response reported usage`);
  budget("usage-tick-bytes", Math.max(0, used - plain), "bytes", 1000);
}

// What the long run's tab keeps of its long tasks: the longest since it
// was last read, and how many.
const LONGTASKS = `window.__soak = { longest: 0, count: 0 };
new PerformanceObserver((l) => { for (const e of l.getEntries()) { __soak.longest = Math.max(__soak.longest, e.duration); __soak.count++; } }).observe({ type: "longtask", buffered: true });`;

async function longRun(browser, t) {
  const out = path.join(at, "long.jsonl");
  fs.writeFileSync(out, "");
  const pid = await rendererOf(browser, `http://127.0.0.1:${port()}/`);
  const end = Date.now() + hours * 3600e3, steps = Math.max(1, Math.round(10 - work));
  let grown = work, nextGrow = Date.now() + (hours * 3600e3) / (steps + 1), longest = 0, n = 0;
  const samples = [];
  while (Date.now() < end) {
    const row = { at: new Date().toISOString(), work: grown, ...(await metrics(t.S)) };
    const lt = await evaluate(t.S, "(() => { const r = { ...__soak }; __soak.longest = 0; return r; })()");
    row.longest = lt.longest;
    longest = Math.max(longest, lt.longest);
    if (n++ % 10 === 0) Object.assign(row, await footprint(browser, pid));
    samples.push(row);
    fs.appendFileSync(out, JSON.stringify(row) + "\n");
    if (Date.now() > nextGrow && grown < 10) { await grow(1); grown++; nextGrow += (hours * 3600e3) / (steps + 1); }
    await wait(60_000);
  }
  const series = (k) => samples.map((s) => s[k]).filter((v) => Number.isFinite(v));
  const report = (k, unit) => {
    const xs = series(k);
    if (!xs.length) return;
    budget(`long-${k}-start`, xs[0], unit);
    budget(`long-${k}-end`, xs.at(-1), unit);
    budget(`long-${k}-peak`, Math.max(...xs), unit);
  };
  budget("long-longest-task", longest, "ms");
  report("heap", "MB");
  report("renderer", "MB");
  report("gpu", "MB");
  console.log(`samples in ${out}`);
}

async function readTab() {
  const browser = await connect(tab);
  try {
    const { targetInfos } = await browser.send("Target.getTargets");
    const target = targetInfos.find((x) => x.type === "page" && x.url.includes(url)) ?? die(`no page at an address containing ${url}`);
    const { sessionId } = await browser.send("Target.attachToTarget", { targetId: target.targetId, flatten: true });
    const S = (m, p) => browser.send(m, p, sessionId);
    await S("Network.enable");
    await S("Performance.enable");
    const l = link(browser, sessionId);
    console.log(`${target.url}, ${await evaluate(S, "document.visibilityState")}:`);
    const prefix = new URL(target.url).origin;
    const c = await idle(browser, S, l, prefix, secs, false);
    budget("tab-longest-task", c.longest, "ms");
    const m = await metrics(S);
    budget("tab-heap", m.heap, "MB");
    budget("tab-nodes", m.nodes, "nodes");
    const f = await footprint(browser, await rendererOf(browser, prefix));
    budget("tab-renderer", f.renderer, "MB");
    budget("tab-gpu", f.gpu, "MB");
    await browser.send("Target.detachFromTarget", { sessionId });
  } finally {
    browser.close();
  }
}

// The renderer showing the page at `prefix`, from a moment's trace.
async function rendererOf(browser, prefix) {
  const { events } = await traced(browser, () => wait(200));
  return events.find((e) => e.name === "TracingStartedInBrowser")?.args.data.frames?.find((f) => f.url?.startsWith(prefix) && !f.parent)?.processId;
}

if (tab) await readTab();
else if (!fs.readFileSync("/proc/self/cgroup", "utf8").includes(`/${SLICE}/`)) capped();
else await soak();
