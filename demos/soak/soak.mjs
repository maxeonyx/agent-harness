// The fast page's soak (docs/fast-page.md, its Checks section): a
// throwaway brain on the scripted model carrying the shape of Max's work,
// ten agents streaming, and the page open on it, checked against the
// plan's budgets, black-box: what the browser traces and what crosses the
// link, never the page's own variables.
//
//   node demos/soak/soak.mjs [--quick] [--work X] [--brain NAME]
//   node demos/soak/soak.mjs --long [--cycles N] [--work X] [--brain NAME]
//   node demos/soak/soak.mjs --tab WS-URL --url TEXT [--secs S]
//
// The work is the 17 Dec 2026 work brain's shape (TODAY below: its
// projects' sizes and about three legs a task) times X: each project X
// times bigger, as fork trees each leg of which spawns a wave. Outside
// facts (its Claude Code transcripts' tails) are left out: they reach a
// tab only through /outside, which the page never links to. The ten streamers are chats replying a line every
// 250 ms. Today's brain derives every row on each fold, so building the
// work costs it the square of its size: X = 1 takes about two minutes at
// one core, and X = 10 hours.
//
// `--quick` (the default) is the check of main after a push, minutes, on a desktop-sized
// tab, asserting the budgets that are counts, which load can't move:
//   live-animation-frames  the map dragged to the streamers, as Max watches
//                          agents at work: animation frame callbacks a
//                          second over 10 s (10: a streaming blob at 64 px
//                          asks for 7.5), and the main thread's CPU a second
//                          (live-main-ms), reported. In a SMALL viewport, as
//                          WebGL in software on the soak's one core draws a
//                          desktop's canvas at 8 to 14 frames a second
//                          however many the page asks for; a page asking for
//                          every frame ran 18 in the small one. Load only
//                          lowers it, so it can miss a breach, not invent one
//   idle-animation-frames  the map panned off every node while the
//                          streamers stream: animation frame callbacks
//                          in 30 s (0)
//   idle-wakeups           the page's own timers and animation frames, a
//                          4 s (1: the keepalive). What the link delivers
//                          is idle-link-messages, reported: until V2 the
//                          link sends every tab every agent's stream.
//                          The workers that ran, reported (idle-workers).
//   idle-layouts           projects laid out in that window beyond the
//                          link's changes to them (0: none from time)
//   spawn-layouts          the same over three spawns, one at a time (0)
//   usage-tick-bytes       what a usage reading adds to the link: the
//                          bytes the rows outside the answering chat's own
//                          carry over a turn whose response reports usage,
//                          less the same turn's without (1000)
//   cards-heap-left        50 cards, the probe's, the biggest project's
//                          first chat's and four streamers', each
//                          opened by a click on its node (or its link, off
//                          screen) and closed by Escape (cards.mjs): the JS heap after
//                          GC, less the same before them (2 MB); the DOM
//                          nodes counted the same way, reported
//                          (cards-nodes-left); the painter's workers alive
//                          once they closed (cards-painter-idle, 0); while
//                          they fly, the moves the page itself made
//                          (cards-flight-moves, 0) and the most of the map's
//                          lines a frame writes (cards-flight-lines, 20%);
//                          those whose words came only once they landed
//                          (cards-words-landed, half); flights cut short by
//                          another click that didn't end as one whole card,
//                          or none (cards-cut-broken, 0), or moved it
//                          (cards-cut-jumps, 0); from
//                          click to log drawn, p95, reported (cards-open-ms)
//   chat-open-bytes        a long chat (longchat.mjs: about 1150 entries
//                          since its compaction, built before the
//                          streamers start) opened from the map: its
//                          `/context/` bytes (200 KB); then scrolled up
//                          1.8 screens at a time to its top and
//                          back, the most the entry at the view's top moved
//                          as pages came and went (chat-page-shift, 1 px),
//                          the focus and selection lost from a page left
//                          behind (chat-kept-lost, 0), the most entries
//                          drawn at once (chat-entries-most, 300),
//                          reported: the reads and the heap it grew by;
//                          and a hole's Show all clicked, what is wrong
//                          with the entry it brings whole (chat-show-all, 0)
//   head-move-calls        a turn on the long chat while its card is open:
//                          the most model calls one read of what a head
//                          move added visited in the brain (8), and the
//                          most entries it walked for versions
//                          (head-move-versions, 0); reported: the most
//                          entries of the context it walked back from the
//                          head (head-move-chain) and the reads
//                          (longchat.mjs, `headMoves`)
//   idle-live-bytes        live progress in the idle window, no card open
//                          while ten agents stream (0)
//   response-no-card-bytes what a 40-line response costs the link with
//                          no card open: its chat's rows and live
//                          progress (5000)
//   hidden-bytes           what reaches a hidden tab over a turn of
//                          another chat, after the step answering its
//                          hiding, beside steps of Max's queue alone (0;
//                          pings are not messages)
//   hidden-queue-repeats   those of the steps of his queue that say what
//                          the tab holds already (0); the run fails if
//                          none came, as the chat left it and came back
//   hidden-store-writes    the page's writes to its stores (IndexedDB),
//                          from hiding it through that turn, beside one
//                          keep of each of those steps (0): it keeps
//                          each row as it changes, at most every 5 s, the
//                          hide waits for the last write, and the run
//                          fails if it kept none (`harness-rows`) over the
//                          turn before, while visible
//   shown-steps            the messages a tab shown again takes to hold
//                          what changed while it was hidden, a tenth more
//                          work among it (1); its longest task, reported
//                          (shown-longest-task: load moves it)
//   relink-resent-bytes    live text sent again after the tab relinks
//                          mid-stream with the chat's card open (0)
//   relink-text-differs    whether the text streamed across that relink
//                          differs from the reply's record (0)
//   fault-NAME-rows-off    after each fault on the link (faults.mjs), the
//                          rows the tab was handed that differ from a
//                          fresh tab's (`rowsOff`), a turn having run
//                          through the fault: duplicate (0), delay (0),
//                          sleep (0), drop (0: the next Step names the
//                          time it follows, so the tab sees the gap and
//                          relinks), cut (0)
//   offscreen-shown        finished work Max was not shown, said Shown:
//                          a task that finishes in the biggest project,
//                          far off screen, while he types in the probe's
//                          card (0); offscreen-folded, whether it folded
//                          or left the tab's rows (0)
//   card-shown             whether that task's card, opened, failed to
//                          make it shown within 3 s (0)
//   shown-unknown          whether the brain refused a `Shown` of a task it
//                          doesn't hold, as a tab's rows from another
//                          database would say (0: it takes it as nothing)
//   abandon-unfolded       whether a chat Max abandons, with the task it
//                          started, failed to fold at once: its summary in
//                          the tab's rows and its child's rows gone (0);
//                          then the tab's rows off a fresh tab's that
//                          folds (abandon-rows-off, 0)
//   reload-undrawn         whether a reload failed to draw the map from the
//                          rows the page kept while the proxy held back
//                          every message from the brain (0), and when its
//                          first node was in the document after the
//                          navigation began, reported (reload-first-node:
//                          load moves it; a warm open's map on a phone is
//                          app-perf deltas' `open-map`, 300 ms); the rows the
//                          brain's answer then sets, reported
//                          (reload-answer-rows: what the kept rows lacked);
//                          of those, the rows it set to what the tab held
//                          as it reloaded, which the page had not kept
//                          (reload-kept-behind, 0); then the rows off a
//                          fresh tab's (reload-rows-off, 0)
//   stream-*               a long reply of Markdown streamed into the
//                          probe's open card, at its end and then with Max
//                          scrolled up (stream.mjs): the blocks drawn
//                          again per draw (2) and the nodes written per
//                          piece (10), announcements per block (0 extra,
//                          0 missing), and scrolled up: blocks drawn again
//                          (1), the view moved (1 px), the count of what
//                          is new off the turns that landed (0) and
//                          still shown once clicked (0)
//   append-carried-least   the dots and lines a layout's landing carries to
//                          the page's thread (`layout ROOT: N of M`, the
//                          page's own measure of it), over two spawned in
//                          the biggest project just drawn from its kept
//                          layout: the fewest of any, the first's end (20)
//   append-carried-most    the most, as a share of all the layout holds
//                          (75%: a spawn by this project's root moves the
//                          rows below it, 61%; whole is 100%)
//   escape-unclosed        whether the probe's card, opened before the
//                          reload and left open through it and the faults,
//                          failed to close within 5 s of Escape (0)
// The page reaches its brain only through faults.mjs's proxy, which passes
// everything through until a fault is set.
// A change to a project is a Step that sets one of its `legs:` rows to new
// content, or adds, removes or changes the graph of one of its `task:`
// rows (its parent, state, outcome, end and closing). A layout is a
// call into layout-worker.js on a worker, as the trace shows it.
//
// `--long` is a day in one document, compressed: whether the page, or the
// brain serving it, grows or slows with use. It repeats one cycle, `--cycles`
// times (default 100, about an hour): four agents reply for 10 s while the
// map is dragged, seven chats are opened and closed, the longest scrolled to
// its top and back; a chat starts another, is opened, and is abandoned; the
// tab is hidden over a turn, and shown; the link is cut over another. Each
// cycle does the same work, so what it leaves is what a day of use leaves.
// After each, once the page has collected its garbage, a line goes to
// .drive.ignore/NAME-long.jsonl, and at the end each count's middle value
// over the last fifth of the cycles is set against the second fifth's, the
// first being warm-up (`long-WHAT-a-cycle`, by which it grew each cycle):
//   heap, wasm    the page's JS heap (20 kB) and its WebAssembly memory (0)
//   nodes, listeners, documents   what the browser holds for it (10, 15, 0:
//                 the abandoned chat stays on the map, as 5 and 9)
//   rows          the rows the link has handed it, reported: 1, that chat's
//   brain         the brain's memory that no file backs (1000 kB: its state
//                 grows by what the cycle recorded, about 200)
//   open          the middle one of the cycle's opens, click to log drawn
//   page-ms, brain-ms   the page's main thread's time, and the brain's CPU,
//                 reported, as is open: the machine's load moves them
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
// reported, none yet); a value over its limit fails the run, as `dev/scenarios`
// reads them. Every run also fails on a page error
// or a panic in the brain's log, and ends its browser and brain.
//
// On GitHub's machine, which is its own, it runs as it is. On any other the
// quick and long runs run capped, as Max's machine needs: the run, its
// Chromium and its brain (`drive.mjs up`) together in
// harness-soak.slice, at one core (CPUQuota=100%), the lowest IO weight,
// idle IO priority and nice 19, with no session bus, over which Chromium
// would move itself out to app.slice. Only the build before it runs outside the
// cap, as any `drive.mjs up` builds. Run where something already caps it at
// a core or less, it runs there as it is, its brain in the
// slice it runs in, on the build `drive.mjs up` takes. The agents' tool calls would run in their own
// slices in harness.slice, outside the cap, but the soak's agents call no
// tool except spawn. `--tab`
// runs no brain or browser, so it runs as it is started.
//
// Each version's change adds its budgets here.
import { execFile, execFileSync, spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";
import { connect, DESKTOP, kb, launch, quantile, tabIn, traced, wait } from "../app-perf/chromium.mjs";
import { cards, close, workers } from "./cards.mjs";
import { contextBytes, headMoves, longChat, openCard, screenful } from "./longchat.mjs";
import { streaming } from "./stream.mjs";
import { DELAY_MS, Mirror, proxy } from "./faults.mjs";

const repo = path.resolve(import.meta.dirname, "../..");
const SLICE = "harness-soak.slice";
// The work brain's shape on 17 Dec 2026, from its /view: 776 tasks in 9
// projects shown, 3.3 legs a task.
const TODAY = { projects: [648, 114, 7, 2, 1, 1, 1, 1, 1] };
const STREAMERS = 10;
const SMALL = { width: 640, height: 360, deviceScaleFactor: 1, mobile: false }; // the live stage's viewport

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const at = args.indexOf(name);
  return at < 0 ? fallback : args.splice(at, 2)[1] ?? die(`${name} needs a value`);
};
const flag = (name) => { const at = args.indexOf(name); return at >= 0 && args.splice(at, 1).length > 0; };
function die(why) { console.error(why); process.exit(2); }

const tab = option("--tab"), url = option("--url"), secs = Number(option("--secs", 30));
const long = flag("--long"), cycles = Number(option("--cycles", 100));
flag("--quick");
const work = Number(option("--work", 1)), name = option("--brain", "soak");
if (args.length) die(`unknown: ${args.join(" ")}`);
if (tab && !url) die("--tab needs --url TEXT: which of its pages to read");

const budgets = [];
/** @param {number | "-"} limit */
function budget(what, value, unit, limit = "-") {
  budgets.push({ what, value, unit, limit });
  console.log(`budget ${what} ${Number.isInteger(value) ? value : value.toFixed(2)} ${unit} ${limit}`);
}
const breached = () => budgets.filter((b) => b.limit !== "-" && b.value > b.limit);

// The slice this process runs in, when its cgroup or one above it caps it
// at a core or less (as the kernel has it, not as asked): harness-soak.slice
// once capped() runs it there, or the long-run slot's. Null otherwise.
function cappedSlice() {
  const parts = fs.readFileSync("/proc/self/cgroup", "utf8").trim().split(":").slice(2).join(":").split("/");
  const capped = parts.some((_, i) => {
    let max;
    try {
      max = fs.readFileSync(`/sys/fs/cgroup${parts.slice(0, i + 1).join("/")}/cpu.max`, "utf8");
    } catch (e) {
      if (e.code === "ENOENT") return false; // the root and a cgroup without the cpu controller cap nothing
      throw e;
    }
    const [quota, period] = max.split(" ");
    return quota !== "max" && Number(quota) <= Number(period);
  });
  return capped ? parts.findLast((p) => p.endsWith(".slice")) ?? null : null;
}
const slice = tab ? null : cappedSlice();

// Builds, then runs this same command again in the soak's slice.
function capped() {
  execFileSync("cargo", ["build", "--locked", "-q", "--release", "--bins", "--example", "act"], { cwd: repo, stdio: "inherit" });
  const set = spawnSync("systemctl", ["--user", "set-property", "--runtime", SLICE, "CPUQuota=100%", "IOWeight=1"], { encoding: "utf8" });
  if (set.status !== 0) die(`the soak runs capped, in ${SLICE}, and systemd said: ${(set.error?.message ?? set.stderr).trim()}`);
  const run = spawnSync("systemd-run", ["--user", "--quiet", "--scope", "--collect", `--slice=${SLICE}`, "--",
    "ionice", "-c3", "nice", "-n19", process.execPath, ...process.argv.slice(1)],
    { stdio: "inherit", env: { ...process.env, DBUS_SESSION_BUS_ADDRESS: "disabled" } });
  process.exit(run.status ?? 1);
}

// ─── The throwaway brain and its work ─────────────────────────────────────
const at = path.join(repo, ".drive.ignore", name);
// Never blocks: the proxy runs in this process.
const drive = async (...a) => (await promisify(execFile)(process.execPath, [path.join(repo, "dev/drive.mjs"), ...a, "--brain", name], { cwd: repo, encoding: "utf8" })).stdout.trim();
const down = () => execFileSync(process.execPath, [path.join(repo, "dev/drive.mjs"), "down", "--wipe", "--brain", name], { cwd: repo, encoding: "utf8" });
const port = () => fs.readFileSync(path.join(at, "port"), "utf8").trim();
let link0 = null; // the proxy the page reaches the brain through
const page = () => `http://127.0.0.1:${link0.port}/`;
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

const chats = [];
async function chat(words) { const id = await drive("chat", "chat", path.join(at, "work"), words); chats.push(id); return id; }
const settle = (id, s) => drive("settle", id, "--timeout", String(s));

// Adds `x` times today's projects, and waits for them.
async function grow(x) {
  const t0 = Date.now();
  const roots = [];
  for (const n of TODAY.projects) roots.push(await chat(tree(Math.max(1, Math.round(n * x)))));
  for (const r of roots) await settle(r, 7200);
  const tasks = Object.keys((await view()).rows).filter((k) => k.startsWith("task:")).length;
  console.log(`work: ${tasks} tasks, grown in ${((Date.now() - t0) / 1000).toFixed(0)} s`);
}
// Streams for the whole run: four lines a second.
const streamer = () => chat("Stream.\nslow 250 long 14400");

async function brain() {
  try { down(); } catch { /* none yet */ }
  // The brain's unit is the user manager's, outside the run's scope, so a
  // run that is interrupted (SIGTERM first, as a limb's call ends) still
  // takes it down; Chromium closes on exit (chromium.mjs).
  for (const signal of ["SIGTERM", "SIGINT", "SIGHUP"]) {
    process.on(signal, () => {
      try { down(); } catch (e) { console.error(`the brain did not go down: ${e.message}`); }
      process.exit(128 + os.constants.signals[signal]);
    });
  }
  fs.mkdirSync(path.join(at, "work"), { recursive: true });
  await drive("up", "scripted");
  link0 = await proxy(port);
}

// ─── A tab's rows against a fresh tab's ──────────────────────────────────
// The rows `tab` holds that a fresh tab doesn't, or holds otherwise, as
// `KEY: why`: a new link straight to the brain is the fresh tab, stating
// the `Focus` of the tab's replica's newest link if it states one, and the
// two are compared at the first time both hold rows as of the same time.
// A tab that holds none in `s` seconds is behind for good, since a fresh
// link answers at once: then its rows are compared with the fresh tab's
// anyway, and its time is one more difference.
async function rowsOff(tab, s = 10) {
  const fresh = new Mirror();
  // The same `Focus` as the tab, and folds if it does, as the brain heard it (`/view`'s links).
  const heard = (await view()).links.findLast((l) => l.replica === tab.replica && l.focus !== null);
  const focus = heard?.focus ?? null;
  const url = `ws://127.0.0.1:${port()}/link?replica=${randomBytes(8).toString("hex")}${focus ? "&focus" : ""}${heard?.folds ? "&folds" : ""}`;
  const ws = new WebSocket(url);
  if (focus) ws.onopen = () => ws.send(JSON.stringify({ Want: { n: 1, want: { focus, held: [] } } }));
  ws.onmessage = (m) => { if (m.data.length > 0) fresh.apply(m.data); };
  let check, timer;
  try {
    return await new Promise((ok, fail) => {
      timer = setTimeout(() => {
        if (fresh.asOf === null) return fail(new Error(`a fresh link to the brain sent no rows in ${s} s, so the tab's could not be compared with them`));
        ok([`as of: the tab ${tab.asOf}, a fresh tab ${fresh.asOf}`, ...differences(tab.rows, fresh.rows)]);
      }, s * 1000);
      ws.onerror = () => fail(new Error(`a fresh link to the brain, ${url}, failed`));
      check = () => { if (fresh.asOf !== null && fresh.asOf === tab.asOf) ok(differences(tab.rows, fresh.rows)); };
      tab.listeners.add(check);
      fresh.listeners.add(check);
    });
  } finally {
    clearTimeout(timer);
    tab.listeners.delete(check);
    ws.close();
  }
}
function differences(held, fresh) {
  const off = [];
  for (const [k, v] of held) if (!fresh.has(k)) off.push(`${k}: only in the tab`); else if (fresh.get(k) !== v) off.push(`${k}: differs`);
  for (const k of fresh.keys()) if (!held.has(k)) off.push(`${k}: missing from the tab`);
  return off;
}

// ─── What crosses the link ────────────────────────────────────────────────
// Each frame the tab received, and each project's graph as the frames left
// it: a task's root, its graph's digest, and each legs row's.
function link(browser, session) {
  const frames = [], unread = [], roots = new Map(), graphs = new Map(), legs = new Map();
  const graph = (t) => JSON.stringify([t.started_by, t.waiting?.kind, t.outcome?.kind, t.ended, t.closing]);
  // The projects a frame changed.
  const changed = (rows, gone) => {
    const touched = new Set();
    for (const [k, v] of rows) {
      const [kind, id] = [k.slice(0, k.indexOf(":")), k.slice(k.indexOf(":") + 1)];
      if (kind === "task") {
        const root = v.Task.look?.root ?? roots.get(id) ?? id;
        roots.set(id, root);
        const g = graph(v.Task);
        if (graphs.get(id) !== g) touched.add(root);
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
  const opened = new Map(); // each link's socket, by when it opened
  const stored = []; // each change to an IndexedDB store, as DevTools hears of it
  browser.listeners.add((m) => {
    if (m.sessionId === session && m.method === "Storage.indexedDBContentUpdated") stored.push({ at: Date.now(), db: m.params.databaseName, store: m.params.objectStoreName });
    if (m.sessionId === session && m.method === "Network.webSocketCreated") opened.set(m.params.requestId, Date.now());
    if (m.sessionId !== session || m.method !== "Network.webSocketFrameReceived" || m.params.response.opcode !== 1) return;
    const text = m.params.response.payloadData, f = { at: Date.now(), bytes: Buffer.byteLength(text), kind: text.slice(2, text.indexOf('"', 2)), opened: opened.get(m.params.requestId) };
    if (f.kind === "Live") f.live = JSON.parse(text).Live.live;
    if (f.kind === "View" || f.kind === "Step") {
      try {
        const d = JSON.parse(text)[f.kind];
        const set = f.kind === "View" ? Object.entries(d.rows) : d.set;
        f.sizes = set.map(([k, v]) => [k, Buffer.byteLength(JSON.stringify(v))]);
        f.queue = set.filter(([k]) => k === "queue").map(([, v]) => JSON.stringify(v))[0];
        f.changes = changed(set, d.gone ?? []).size;
      } catch (e) {
        unread.push(`the soak could not read a ${f.kind}: ${e.message}`);
      }
    }
    frames.push(f);
  });
  const since = (t) => frames.filter((f) => f.at >= t);
  return {
    frames, unread, since, changes: (t) => since(t).reduce((n, f) => n + (f.changes ?? 0), 0),
    // The changes to every store the page keeps since `t`, and to the rows
    // it keeps alone: a transaction of those writes both its stores.
    stored: (t) => stored.filter((w) => w.at >= t).length,
    kept: (t) => stored.filter((w) => w.at >= t && w.db === "harness-rows" && w.store === "at").length,
  };
}

// ─── What the trace says ──────────────────────────────────────────────────
// Counts in the renderer showing a page at an address starting `prefix`.
function counted(events, prefix) {
  const started = events.find((e) => e.name === "TracingStartedInBrowser");
  const frame = started?.args.data?.frames?.find((f) => f.url?.startsWith(prefix) && !f.parent);
  const pid = frame?.processId ?? events.find((e) => e.args?.data?.url?.startsWith(prefix))?.pid;
  if (pid === undefined) throw new Error(`the trace shows no page at ${prefix}`);
  const names = new Map(events.filter((e) => e.pid === pid && e.ph === "M" && e.name === "thread_name").map((e) => [e.tid, e.args.name]));
  const main = [...names].find(([, n]) => n === "CrRendererMain")?.[0];
  const on = events.filter((e) => e.pid === pid);
  const mainly = (n) => on.filter((e) => e.tid === main && e.name === n).length;
  const tasks = on.filter((e) => e.tid === main && e.ph === "X" && (e.name === "ThreadControllerImpl::RunTask" || e.name === "RunTask"));
  return {
    pid, frames: mainly("FireAnimationFrame"), timers: mainly("TimerFire"), commits: mainly("Commit"),
    workers: [...names.values()].filter((n) => n === "DedicatedWorker thread").length,
    layouts: on.filter((e) => e.tid !== main && e.name === "FunctionCall" && e.args.data?.url?.endsWith("/layout-worker.js")).length,
    longest: Math.max(0, ...tasks.map((t) => t.dur / 1000)),
    // The outermost tasks' CPU, as a task can run inside another.
    busy: [...tasks].sort((x, y) => x.ts - y.ts || y.dur - x.dur).reduce((n, t) => (t.ts < n.end ? n : { end: t.ts + t.dur, ms: n.ms + (t.tdur ?? t.dur) / 1000 }), { end: -Infinity, ms: 0 }).ms,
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
async function idle(browser, t, prefix, s, limits) {
  const from = Date.now();
  const { events } = await traced(browser, t, () => wait(s * 1000));
  const c = counted(events, prefix), frames = t.l.since(from);
  budget("idle-animation-frames", c.frames, "frames", limits ? 0 : "-");
  budget("idle-wakeups", ((c.frames + c.timers) * 4) / s, "per-4s", limits ? 1 : "-");
  budget("idle-layouts", Math.max(0, c.layouts - t.l.changes(from)), "layouts", limits ? 0 : "-");
  budget("idle-link-messages", frames.length, "messages");
  budget("idle-link-bytes", frames.reduce((n, f) => n + f.bytes, 0), "bytes");
  budget("idle-live-bytes", frames.filter((f) => f.kind === "Live").reduce((n, f) => n + f.bytes, 0), "bytes", limits ? 0 : "-");
  budget("idle-workers", c.workers, "workers");
  console.log(`  in ${s} s: ${c.frames} animation frames, ${c.timers} timers, ${c.commits} commits, ${c.workers} workers, ${c.layouts} layouts for ${t.l.changes(from)} changes to projects, ${frames.length} link messages (${kb(frames.reduce((n, f) => n + f.bytes, 0))}), longest task ${c.longest.toFixed(0)} ms`);
  return c;
}

// ─── The page ─────────────────────────────────────────────────────────────
// Watches what crosses the link and opens the brain's page.
async function open(browser, dev, init = "") {
  const { browserContextId } = await browser.send("Target.createBrowserContext");
  const t = await tabIn(browser, browserContextId, dev, init);
  await t.S("Network.enable");
  await t.S("Performance.enable");
  await t.S("Storage.trackIndexedDBForOrigin", { origin: new URL(page()).origin });
  const l = link(browser, t.s);
  await t.S("Page.navigate", { url: page() });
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

// Drags the map until nothing of any node is in the viewport, as Max pans
// away: each drag goes the shortest way the nodes' bounding box can leave
// the screen. A node's element doesn't hold all it draws: a big node's is
// its blob's centre alone, a box of no size, and the canvas draws its blob
// in a BIG (64) css px square around that, at zoom 1, as the soak keeps it.
// So a node counts as in view while its box comes within REACH of the
// screen, else the blob of a streaming agent past the edge stays drawn
// and animating, and the idle stage counts its frames. Each drag aims
// 50 px past REACH, so the last is never a press that moves less than a
// drag's 5 px, which the map takes for a click.
const REACH = 64;
const away = `(() => { let l = Infinity, t = Infinity, r = -Infinity, b = -Infinity; for (const n of document.querySelectorAll('#nodes .node')) { const q = n.getBoundingClientRect(); l = Math.min(l, q.left); t = Math.min(t, q.top); r = Math.max(r, q.right); b = Math.max(b, q.bottom); } return [[-(r + ${REACH} + 50), 0], [innerWidth - l + ${REACH} + 50, 0], [0, -(b + ${REACH} + 50)], [0, innerHeight - t + ${REACH} + 50]].sort((p, q) => Math.hypot(...p) - Math.hypot(...q))[0]; })()`;
const inView = `[...document.querySelectorAll('#nodes .node')].filter((n) => { const r = n.getBoundingClientRect(); return r.right + ${REACH} > 0 && r.bottom + ${REACH} > 0 && r.left - ${REACH} < innerWidth && r.top - ${REACH} < innerHeight; })`;
async function panAway(S) {
  for (let i = 0; i < 40 && (await evaluate(S, `${inView}.length`)) > 0; i++) {
    const [dx, dy] = (await evaluate(S, away)).map((d) => Math.sign(d) * Math.min(Math.abs(d), 600));
    await drag(S, dx, dy);
  }
  const left = await evaluate(S, `${inView}.map((n) => { const r = n.getBoundingClientRect(); return \`\${n.className} at \${r.left | 0},\${r.top | 0} \${r.width | 0}x\${r.height | 0}\`; })`);
  if (left.length > 0) throw new Error(`${left.length} nodes still in view after panning away, in a viewport of ${await evaluate(S, "`${innerWidth}x${innerHeight}`")}: ${left.slice(0, 5).join(", ")}`);
}

// One drag of the map by dx, dy, from a point of the map's background
// where it can go that far. It rests before it lets go, so the map stays
// where it was dragged: let go while moving, it coasts on, the further the
// faster the machine sent the moves.
async function drag(S, dx, dy) {
  const mouse = (type, x, y) => S("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : 1, clickCount: 1 });
  const [x, y] = await evaluate(S, `(() => { const ok = (v, d, m) => v + d > 5 && v + d < m - 5; for (let y = 20; y < innerHeight - 20; y += 40) for (let x = 20; x < innerWidth - 20; x += 40) { const e = document.elementFromPoint(x, y); if (ok(x, ${dx}, innerWidth) && ok(y, ${dy}, innerHeight) && e && e.closest('#map') && !e.closest('.node, #panel, .offscreen, a, button')) return [x, y]; } return [innerWidth / 2, innerHeight / 2]; })()`);
  await mouse("mousePressed", x, y);
  for (let k = 1; k <= 10; k++) await mouse("mouseMoved", x + (k * dx) / 10, y + (k * dy) / 10);
  await wait(300);
  await mouse("mouseReleased", x + dx, y + dy);
  await wait(300);
}

// The map dragged until the streamers' nodes are as near the middle of the
// screen as they go, as Max watches agents at work; returns how many are
// in view.
async function panTo(S, ids) {
  const sel = JSON.stringify(ids.map((id) => `#nodes .node[href="#${id}"]`).join(", "));
  const middle = `(() => { const r = [...document.querySelectorAll(${sel})].map((n) => n.getBoundingClientRect()); if (!r.length) return [0, 0]; const x = (Math.min(...r.map((q) => q.left)) + Math.max(...r.map((q) => q.right))) / 2, y = (Math.min(...r.map((q) => q.top)) + Math.max(...r.map((q) => q.bottom))) / 2; return [innerWidth / 2 - x, innerHeight / 2 - y]; })()`;
  await until(S, `document.querySelector(${sel}) !== null`, 60);
  for (let i = 0; i < 20; i++) {
    const [dx, dy] = (await evaluate(S, middle)).map((d) => Math.sign(d) * Math.min(Math.abs(d), 600));
    if (Math.hypot(dx, dy) < 20) break;
    await drag(S, dx, dy);
  }
  return evaluate(S, `[...document.querySelectorAll(${sel})].filter((n) => { const r = n.getBoundingClientRect(); return r.left > 0 && r.top > 0 && r.right < innerWidth && r.bottom < innerHeight; }).length`);
}

// ─── The runs ─────────────────────────────────────────────────────────────
async function soak() {
  let browser;
  const errors = [];
  try {
    await brain();
    await grow(work);
    const t0 = Date.now();
    const longest = await longChat(drive, path.join(at, "long"));
    console.log(`a long chat, built in ${((Date.now() - t0) / 1000).toFixed(0)} s`);
    const streamers = [];
    for (let i = 0; i < STREAMERS && !long; i++) streamers.push(await streamer());
    const probe = await chat("Probe.\nsay ready");
    await settle(probe, 120);
    browser = await launch(at);
    const t = await open(browser, DESKTOP);
    errors.push(...t.errors);
    if (long) await longRun(t, probe, longest);
    else await quick(browser, t, probe, longest, streamers);
    errors.push(...t.errors.filter((e) => !errors.includes(e)), ...t.l.unread);
  } finally {
    browser?.close();
    const log = fs.existsSync(path.join(at, "brain.log")) ? fs.readFileSync(path.join(at, "brain.log"), "utf8") : "";
    const panics = log.split("\n").filter((x) => /panicked/.test(x));
    link0?.close();
    try { down(); } catch (e) { console.error(`the brain did not go down: ${e.message}`); }
    if (panics.length) { console.log(`the brain panicked:\n  ${panics.slice(0, 5).join("\n  ")}`); process.exitCode = 1; }
  }
  if (errors.length) { console.log(`the page's errors:\n  ${errors.slice(0, 10).join("\n  ")}`); process.exitCode = 1; }
  const over = breached();
  if (over.length) { console.log(`over budget: ${over.map((b) => `${b.what} ${b.value} > ${b.limit}`).join(", ")}`); process.exitCode = 1; }
  else if (!process.exitCode) console.log("within every budget");
}

async function quick(browser, t, probe, longest, streamers) {
  const prefix = page();
  console.log("the streamers in view:");
  await t.S("Emulation.setDeviceMetricsOverride", SMALL);
  const seen = await panTo(t.S, streamers);
  if (seen === 0) throw new Error("no streamer's node came into view to watch");
  await wait(3000);
  const { events: busy } = await traced(browser, t, () => wait(10000));
  const b = counted(busy, prefix);
  budget("live-animation-frames", b.frames / 10, "per-s", 10);
  budget("live-main-ms", Math.round(b.busy / 10), "ms-per-s");
  console.log(`  ${seen} streaming in view; in 10 s: ${b.frames} animation frames, ${b.commits} commits, ${b.busy.toFixed(0)} ms of the main thread's CPU`);
  await t.S("Emulation.setDeviceMetricsOverride", { width: DESKTOP.w, height: DESKTOP.h, deviceScaleFactor: DESKTOP.dpr, mobile: false });

  console.log("idle, panned off every node, ten agents streaming:");
  await panAway(t.S);
  await wait(3000);
  await idle(browser, t, prefix, 30, true);

  console.log("three spawns, one at a time:");
  const from = Date.now();
  const { events } = await traced(browser, t, async () => {
    for (let i = 0; i < 3; i++) {
      await drive("say", probe, `Spawn ${i}.\ntool spawn ${JSON.stringify({ fork: [{ name: `s${i}`, mandate: "say done" }] })}\nsay spawned`);
      await settle(probe, 120);
      await wait(3000);
    }
  });
  const c = counted(events, prefix), changes = t.l.changes(from);
  console.log(`  ${c.layouts} layouts for ${changes} changes to projects`);
  budget("spawn-layouts", Math.max(0, c.layouts - changes), "layouts", 0);

  // Bytes outside the chat's own rows over one turn on it.
  const turn = async (words) => {
    const t0 = Date.now();
    await drive("say", probe, words);
    await settle(probe, 120);
    await wait(3000);
    return t.l.since(t0).flatMap((f) => f.sizes ?? []).filter(([k]) => !k.endsWith(probe)).reduce((n, [, b]) => n + b, 0);
  };
  const plain = await turn("Plain.\nsay quiet");
  const used = await turn("Used.\nused 61/30 say quiet");
  console.log(`  a turn moved ${kb(plain)} of other rows, and ${kb(used)} when its response reported usage`);
  budget("usage-tick-bytes", Math.max(0, used - plain), "bytes", 1000);
  // Before the stages that open a card and leave it open.
  console.log("cards opened and closed:");
  await cards(t.S, await workers(browser, t.S, t.s), [probe, chats[0], ...chats.filter((c) => c !== probe).slice(-4)], 50, budget);
  console.log("a long chat opened and scrolled through:");
  await screenful(t.S, contextBytes(browser, t.s), longest, budget);
  console.log("a turn on the long chat, open:");
  await headMoves(browser, t.s, t.S, longest, drive, budget);
  await shown(browser, t, probe);
  console.log("a long reply streamed into the open card:");
  await streaming(t.S, {
    id: probe, dir: path.join(at, "work"),
    say: (words) => drive("say", probe, words), settle: () => settle(probe, 120),
    pieces: (t0) => t.l.since(t0).filter((f) => f.live?.stream && "Model" in f.live.stream.running),
    context: async (q) => (await fetch(`http://127.0.0.1:${port()}/context/${probe}?${q}`)).json(),
  }, budget);
  await folding(t, probe);
  // The probe's card open through the reload and the faults, for escape.
  await evaluate(t.S, `location.hash = "#${probe}"`);
  await until(t.S, "!document.querySelector('#panel').hidden", 30);
  await reload(t);
  await appends(browser, t);

  console.log("faults on the link, each through a turn:");
  /** @param {string} fault @param {() => Promise<void>} why @param {number | "-"} limit */
  const through = async (fault, why, limit = 0) => {
    const t0 = Date.now();
    const turn = (async () => { await drive("say", probe, `Fault ${fault}.\nsay through`); await settle(probe, 120); })();
    await why();
    await turn;
    link0.set(null);
    await wait(DELAY_MS + 1000);
    const off = await rowsOff(link0.tab());
    console.log(`  ${fault}: ${t.l.since(t0).length} messages, ${off.length} rows off${off.length > 0 ? `: ${off.slice(0, 5).join(", ")}` : ""}`);
    budget(`fault-${fault}-rows-off`, off.length, "rows", limit);
  };
  await through("duplicate", async () => { link0.set("duplicate"); await wait(5000); });
  await through("delay", async () => { link0.set("delay"); await wait(5000); });
  // A sleep: the page frozen and nothing reaching it, for longer than the
  // page waits before taking its link for dead (liveness.js).
  await through("sleep", async () => {
    link0.set("hold");
    // DevTools' own scripts run in a frozen page; its timers don't.
    await evaluate(t.S, "window.__ticks = 0; window.__ticker = setInterval(() => __ticks++, 100)");
    await t.S("Page.setWebLifecycleState", { state: "frozen" });
    const from = await evaluate(t.S, "__ticks");
    await wait(30_000);
    const ticked = (await evaluate(t.S, "__ticks")) - from;
    if (ticked > 0) throw new Error(`the page's timer fired ${ticked} times while frozen (Page.setWebLifecycleState), so the sleep fault froze nothing`);
    await t.S("Page.setWebLifecycleState", { state: "active" });
    await evaluate(t.S, "clearInterval(__ticker)");
  });
  await through("drop", async () => { link0.set("drop"); await wait(5000); });
  await through("cut", async () => { await link0.cut(); await wait(3000); });
  console.log(`  the proxy: ${JSON.stringify(link0.counts)}`);
  await escape(t, probe);
}

// The probe's card, open through the reload and the faults, closes by
// Escape: nothing they left (a motion a frozen page never drew, a reload)
// may hold its close.
async function escape(t, probe) {
  console.log("Escape on the probe's card, open through the reload and the faults:");
  const [hash, open] = await evaluate(t.S, "[location.hash, !document.querySelector('#panel').hidden]");
  if (!hash.startsWith(`#${probe}`) || !open) throw new Error(`the probe's card was not open after the faults (hash "${hash}", its panel ${open ? "shown" : "hidden"}), so escape-unclosed would prove nothing`);
  const key = (type) => t.S("Input.dispatchKeyEvent", { type, key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await key("keyDown");
  await key("keyUp");
  let closed = false;
  for (const end = Date.now() + 5000; !closed && Date.now() < end; await wait(250)) closed = await evaluate(t.S, "document.querySelector('#panel').hidden");
  budget("escape-unclosed", closed ? 0 : 1, "cards", 0);
}

// Hides the tab as a phone or another window does, and shows it again:
// the page reads visibility only through these.
const visibility = (hidden) => `(() => {
  Object.defineProperty(document, "hidden", { configurable: true, get: () => ${hidden} });
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "${hidden ? "hidden" : "visible"}" });
  document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
})()`;
const bytesOf = (frames) => frames.reduce((n, f) => n + f.bytes, 0);
// The page keeps the rows that changed at most this often (`KEEP_EVERY` in
// tab.js), and a second more for the write to land.
const KEPT_WITHIN_MS = 6000;
// When the map's first node is in the document, in ms since the navigation
// began, and on the way there when the tab's wasm was compiled and the rows
// kept were read: from the page's first script.
const FIRST_NODE = `;window.__boot = {};
new MutationObserver((_, o) => {
  if (!document.querySelector("#nodes .node")) return;
  window.__firstNode = performance.now();
  o.disconnect();
}).observe(document, { childList: true, subtree: true });
const getAll = IDBObjectStore.prototype.getAll;
IDBObjectStore.prototype.getAll = function (...a) {
  const r = getAll.apply(this, a);
  if (this.name === "rows") r.addEventListener("success", () => { __boot.read ??= [performance.now(), r.result.length]; });
  return r;
};
const compile = WebAssembly.instantiateStreaming;
WebAssembly.instantiateStreaming = (...a) => compile(...a).then((x) => { __boot.wasm ??= performance.now(); return x; });`;

// V4: an append carries to the page's thread what it moved. The biggest
// project's root spawns two, on a page that has just drawn the project from
// its kept layout, so the first change after an open is counted too. The
// first ends 15 s before the second, so its end lands alone: it moves
// nothing else. The spawn, and the root going on, move the rows below it.
// A landing that carried nothing is no append's: the project drawn from its
// kept layout, laid by its worker too.
async function appends(browser, t) {
  const root = chats[0];
  const member = (name, secs) => ({ name, mandate: `tool bash ${JSON.stringify({ command: `sleep ${secs}` })}\nsay done` });
  const { events } = await traced(browser, t, async () => {
    await drive("say", root, `Append.\ntool spawn ${JSON.stringify({ fork: [member("first", 5), member("second", 20)] })}\nsay appended`);
    await settle(root, 180);
    await wait(3000);
  }, ["blink.user_timing"]);
  const { pid } = counted(events, page());
  const landed = events.filter((e) => e.pid === pid && e.ph === "b").flatMap((e) => {
    const [, id, n, of] = e.name.match(/^layout (\S+): (\d+) of (\d+) /) ?? [];
    return id === root && n !== "0" ? [{ n: Number(n), of: Number(of) }] : [];
  });
  console.log(`two spawned in the biggest project after the reload, each layout's dots and lines carried, of all it holds: ${landed.map((l) => `${l.n}/${l.of}`).join(", ")}`);
  if (landed.length === 0) throw new Error("the page landed no layout of the biggest project, so append-carried would prove nothing");
  budget("append-carried-least", Math.min(...landed.map((l) => l.n)), "carried", 20);
  budget("append-carried-most", Math.round(100 * Math.max(...landed.map((l) => l.n / l.of))), "percent", 75);
}

// V2: what a tab is sent is what it shows.
// Finished work folds once Max has seen it (docs/fast-page.md, T12): not
// while it was off his screen, at once once he opens it or abandons it.
async function folding(t, probe) {
  console.log("finished work, shown and folded:");
  const press = async (key, code, text) => {
    for (const type of ["keyDown", "keyUp"]) await t.S("Input.dispatchKeyEvent", { type, key, windowsVirtualKeyCode: code, ...(text && type === "keyDown" ? { text } : {}) });
  };
  // Max typing into the open card's box, and taking it out again.
  const typing = async (ms) => { for (const end = Date.now() + ms; Date.now() < end; await wait(4000)) { await press("x", 88, "x"); await press("Backspace", 8); } };
  const row = async (id) => (await view()).rows[`task:${id}`]?.Task;
  const finished = async (owner, name) => Object.values((await view()).rows).map((r) => r.Task).find((x) => x?.owner === owner && x.name === name && x.waiting?.kind === "done");
  const spawning = (name) => `Spawn ${name}.\ntool spawn ${JSON.stringify({ fork: [{ name, mandate: "say done" }] })}\nsay spawned`;

  await evaluate(t.S, `location.hash = "#${probe}"`);
  await until(t.S, "!document.querySelector('#panel').hidden", 30);
  const far = chats[0];
  const where = `(() => { const r = document.querySelector('#nodes a[href="#${far}"]')?.getBoundingClientRect(); return r ? Math.max(-r.right, -r.bottom, r.left - innerWidth, r.top - innerHeight) : null; })()`;
  const off = await evaluate(t.S, where);
  if (off === null || off < 400) throw new Error(`the biggest project's chat is ${off === null ? "not drawn" : `${off | 0} px from the viewport`} with the probe's card open, so work finishing under it would not be off screen`);
  await Promise.all([typing(20_000), (async () => { await drive("say", far, spawning("offscreen")); await settle(far, 120); })()]);
  const hidden = await finished(far, "offscreen");
  if (!hidden) throw new Error("the task spawned off screen did not finish");
  const held = link0.tab().rows.get(`task:${hidden.id}`);
  budget("offscreen-shown", (await row(hidden.id)).unshown ? 0 : 1, "tasks", 0);
  budget("offscreen-folded", (await view()).folds[hidden.id] || !held || JSON.parse(held).Task.fold ? 1 : 0, "tasks", 0);

  await evaluate(t.S, `location.hash = "#${hidden.id}"`);
  await press("Shift", 16);
  await wait(3000);
  budget("card-shown", (await row(hidden.id)).unshown ? 1 : 0, "tasks", 0);
  const took = await promisify(execFile)(await drive("bin", "act"), [port(), "shown", "0123456789abcdef.1.0"]).then((r) => r.stdout.trim().split("\n").pop(), (e) => `${e.stdout ?? ""}${e.stderr ?? ""}`.trim());
  if (took !== "included") console.log(`  a Shown of a task the brain doesn't hold: ${took}`);
  budget("shown-unknown", took === "included" ? 0 : 1, "records", 0);

  await evaluate(t.S, `location.hash = ""`);
  const gone = await chat(spawning("abandoned"));
  await settle(gone, 120);
  const kid = await finished(gone, "abandoned");
  await promisify(execFile)(await drive("bin", "act"), [port(), "abandon", gone, "0"]);
  let folded = false;
  for (let i = 0; i < 20 && !folded; i++) { await wait(500); folded = !!(await view()).folds[gone]; }
  await wait(3000);
  const summary = link0.tab().rows.get(`task:${gone}`);
  budget("abandon-unfolded", folded && summary && JSON.parse(summary).Task.fold && kid && !link0.tab().rows.has(`task:${kid.id}`) ? 0 : 1, "tasks", 0);
  const rowsOffNow = await rowsOff(link0.tab());
  if (rowsOffNow.length) console.log(`  rows off: ${rowsOffNow.slice(0, 5).join(", ")}`);
  budget("abandon-rows-off", rowsOffNow.length, "rows", 0);
}

async function shown(browser, t, probe) {
  console.log("a response with no card open, a hidden tab, a relink mid-stream:");
  let t0 = Date.now();
  await drive("say", probe, "Long.\nslow 20 long 40");
  await settle(probe, 120);
  await wait(3000);
  const turn = t.l.since(t0), live = bytesOf(turn.filter((f) => f.kind === "Live"));
  const own = turn.flatMap((f) => f.sizes ?? []).filter(([k]) => k.endsWith(probe)).reduce((n, [, b]) => n + b, 0);
  budget("response-no-card-bytes", own + live, "bytes", 5000);
  await wait(KEPT_WITHIN_MS); // the last of the turn's rows kept before the hide
  const keptVisible = t.l.kept(t0);
  if (keptVisible === 0) throw new Error("the page kept none of the rows a turn changed while it was visible, so hidden-store-writes would prove nothing");

  const hid = Date.now();
  await evaluate(t.S, visibility(true));
  await wait(1000);
  t0 = Date.now();
  await drive("say", probe, "Hidden.\nsay while hidden");
  await settle(probe, 120);
  await grow(work / 10); // a tenth more work while away, as a night's would
  await wait(3000);
  const away = t.l.since(t0), queued = away.filter((f) => f.kind === "Step" && f.sizes?.length === 1 && f.sizes[0][0] === "queue");
  budget("hidden-bytes", bytesOf(away.filter((f) => !queued.includes(f))), "bytes", 0);
  if (queued.length === 0) throw new Error("a hidden tab heard nothing of his queue over a chat's turn, so it can't notify him");
  const queues = t.l.frames.filter((f) => f.queue !== undefined);
  budget("hidden-queue-repeats", queued.filter((f) => queues[queues.indexOf(f) - 1]?.queue === f.queue).length, "steps", 0);
  console.log(`  each step of his queue: ${queued.map((f) => kb(f.bytes)).join(", ")}`);
  console.log(`  the page kept rows ${keptVisible} times over the turn while visible`);
  budget("hidden-store-writes", Math.max(0, t.l.stored(hid) - 2 * queued.length), "writes", 0); // a keep writes both of its stores
  t0 = Date.now();
  const { events } = await traced(browser, t, async () => { await evaluate(t.S, visibility(false)); await wait(3000); });
  const after = t.l.since(t0), caught = after.findIndex((f) => f.sizes?.some(([k]) => k === `task:${probe}`));
  budget("shown-steps", caught < 0 ? Infinity : caught + 1, "messages", 1);
  budget("shown-longest-task", counted(events, page()).longest, "ms");

  await evaluate(t.S, `location.hash = ${JSON.stringify(probe)}`);
  await wait(3000);
  t0 = Date.now();
  await drive("say", probe, "Relink.\nslow 100 long 60");
  await until(t.S, "document.querySelector('.live-holder')?.innerText.length > 500", 60);
  await evaluate(t.S, "import(new URL('tab.js', document.querySelector('script[type=module]').src)).then((m) => m.tab.relink())");
  await settle(probe, 120);
  await wait(2000);
  // The stream's text as the pieces that crossed the link make it, and
  // how much of what a link sent had crossed before that link opened
  // (what the old link had in flight as the tab relinked crossed once).
  const pieces = t.l.since(t0).filter((f) => f.live?.stream && "Model" in f.live.stream.running);
  let held = Buffer.alloc(0), resent = 0, attempt = pieces[0]?.live.stream.attempt;
  const arrived = []; // [when, bytes held then]
  const heldAt = (when) => arrived.findLast(([at]) => at < when)?.[1] ?? 0;
  for (const { live: p, opened, at: when } of pieces) {
    if (p.stream.attempt !== attempt) { console.log("  the stream started again (a new attempt)"); attempt = p.stream.attempt; held = Buffer.alloc(0); arrived.length = 0; }
    const chunk = Buffer.from(p.chunk);
    resent += Math.max(0, Math.min(heldAt(opened ?? 0), p.at + chunk.length) - p.at);
    if (p.at + chunk.length > held.length) held = Buffer.concat([held.subarray(0, p.at), chunk]);
    arrived.push([when, held.length]);
  }
  budget("relink-resent-bytes", resent, "bytes", 0);
  const { entries } = await (await fetch(`http://127.0.0.1:${port()}/context/${probe}?limit=4`)).json();
  const reply = JSON.parse(entries.findLast((e) => e.role === "assistant").content).filter((b) => b.type === "text").map((b) => b.text).join("");
  console.log(`  ${pieces.length} pieces, ${kb(held.length)} streamed, the record ${kb(Buffer.byteLength(reply))}`);
  budget("relink-text-differs", held.toString() === reply ? 0 : 1, "texts", 0);
}

// A reload draws the map from the rows the page kept, before the brain
// answers: the proxy holds back every message from the brain until it has.
// The page is shown from its first script, as Max's is when he reloads it:
// a reloaded tab in a headless browser is hidden, and the brain answers a
// hidden tab's rows with nothing.
async function reload(t) {
  console.log("a reload with the brain's messages held back:");
  await wait(KEPT_WITHIN_MS); // what changed since the last write kept
  const { identifier } = await t.S("Page.addScriptToEvaluateOnNewDocument", { source: visibility(false) + FIRST_NODE });
  const held = new Map(link0.tab().rows); // what the tab held as it reloaded
  link0.set("hold");
  const t0 = Date.now();
  await t.S("Page.reload");
  let drawn = null;
  for (const end = Date.now() + 30_000; drawn === null && Date.now() < end; await wait(250)) {
    drawn = await evaluate(t.S, "window.__firstNode ?? null").catch(() => null);
  }
  const before = t.l.since(t0).filter((f) => f.kind === "View" || f.kind === "Step").length;
  budget("reload-undrawn", drawn !== null && before === 0 ? 0 : 1, "pages", 0);
  const boot = await evaluate(t.S, "JSON.stringify({ ...__boot, document: performance.getEntriesByType('navigation')[0]?.domContentLoadedEventEnd })").then(JSON.parse).catch(() => ({}));
  const ms = (x) => (x === undefined ? "never" : `${x.toFixed(0)} ms`);
  console.log(`  on the way: the document loaded at ${ms(boot.document)}, the wasm compiled at ${ms(boot.wasm)}, ${boot.read?.[1] ?? 0} rows kept read at ${ms(boot.read?.[0])}`);
  budget("reload-first-node", drawn ?? Infinity, "ms");
  await t.S("Page.removeScriptToEvaluateOnNewDocument", { identifier });
  link0.set(null);
  await wait(3000);
  const answer = t.l.since(t0).find((f) => f.kind === "View" || f.kind === "Step");
  console.log(`  the answer set ${answer?.sizes?.map(([k]) => k).join(", ") || "nothing"}`);
  budget("reload-answer-rows", answer?.sizes?.length ?? Infinity, "rows");
  // A row the answer set to what the tab held as it reloaded was one the
  // page had not kept. A row that changed again since reads as kept, so
  // this can miss one, never count one too many.
  const now = link0.tab().rows;
  const behind = (answer?.sizes ?? []).map(([k]) => k).filter((k) => !k.startsWith("detail:") && held.has(k) && held.get(k) === now.get(k));
  if (behind.length > 0) console.log(`  not kept: ${behind.slice(0, 5).join(", ")}`);
  budget("reload-kept-behind", behind.length, "rows", 0);
  const off = await rowsOff(link0.tab());
  if (off.length > 0) console.log(`  ${off.length} rows off: ${off.slice(0, 5).join(", ")}`);
  budget("reload-rows-off", off.length, "rows", 0);
}

// The page's memory once it has collected its garbage, and the brain's, with
// the time each has run so far.
async function held(S) {
  await S("HeapProfiler.collectGarbage");
  await S("HeapProfiler.collectGarbage");
  const m = Object.fromEntries((await S("Performance.getMetrics")).metrics.map((x) => [x.name, x.value]));
  const { result: memory } = await S("Runtime.evaluate", { expression: "WebAssembly.Memory.prototype" });
  const { objects } = await S("Runtime.queryObjects", { prototypeObjectId: memory.objectId, objectGroup: "held" });
  const wasm = await S("Runtime.callFunctionOn", { objectId: objects.objectId, functionDeclaration: "function () { return this.reduce((n, m) => n + m.buffer.byteLength, 0); }", returnByValue: true });
  await S("Runtime.releaseObjectGroup", { objectGroup: "held" });
  const pid = fs.readFileSync(path.join(at, "pid"), "utf8").trim();
  const ticks = fs.readFileSync(`/proc/${pid}/stat`, "utf8").split(") ")[1].split(" ").slice(11, 13).reduce((n, x) => n + Number(x), 0);
  const anonymous = /^Anonymous: +([0-9]+)/m.exec(fs.readFileSync(`/proc/${pid}/smaps_rollup`, "utf8"));
  return {
    heap: m.JSHeapUsedSize / 1e3, wasm: wasm.result.value / 1e3, nodes: m.Nodes, listeners: m.JSEventListeners, documents: m.Documents,
    rows: link0.tab().rows.size, brain: Number(anonymous[1]) * 1.024, pageMs: m.TaskDuration * 1e3, brainMs: ticks * 10,
  };
}

async function longRun(t, probe, longest) {
  const { S } = t, out = `${at}-long.jsonl`; // beside the brain's directory, which its end wipes
  fs.writeFileSync(out, "");
  const agents = [];
  for (let i = 0; i < 4; i++) agents.push(await chat(`Agent ${i}.\nsay ready`));
  for (const id of agents) await settle(id, 120);
  const samples = [];
  let last = await held(S);
  for (let n = 1; n <= cycles; n++) {
    const opens = [], look = async (id, then = () => wait(500)) => { opens.push(await openCard(S, id)); await then(); await close(S); await wait(300); };
    for (const id of agents) await drive("say", id, `Cycle ${n}.\nslow 100 long 100`);
    await drag(S, 300, 200);
    await drag(S, -300, -200);
    for (const id of [...agents, probe, chats[0]]) await look(id);
    await look(longest, async () => {
      for (const way of [-1, 1]) for (let i = 0; i < 20; i++) { await evaluate(S, `document.querySelector("#panel .scroll").scrollBy(0, ${way * 1.8} * innerHeight)`); await wait(100); }
    });

    const root = await chat(`Day ${n}.\ntool spawn ${JSON.stringify({ fork: [{ name: "leaf", mandate: "say done" }] })}\nsay spawned`);
    await settle(root, 120);
    await look(root);
    await promisify(execFile)(await drive("bin", "act"), [port(), "abandon", root, "0"]);

    await evaluate(S, visibility(true));
    await drive("say", probe, "Hidden.\nsay while hidden");
    await settle(probe, 120);
    await evaluate(S, visibility(false));
    const cut = link0.cut();
    await drive("say", probe, "Cut.\nsay through a cut link");
    await cut;
    for (const id of [probe, ...agents]) await settle(id, 120);
    await wait(3000);

    const now = await held(S);
    const row = { n, at: new Date().toISOString(), ...now, open: quantile(opens, 0.5), pageMs: now.pageMs - last.pageMs, brainMs: now.brainMs - last.brainMs };
    last = now;
    samples.push(row);
    fs.appendFileSync(out, `${JSON.stringify(row)}\n`);
  }
  const fifth = Math.max(1, Math.floor(cycles / 5));
  const report = (what, key, unit, limit) => {
    const middle = (from) => quantile(samples.slice(from, from + fifth).map((x) => x[key]), 0.5);
    const early = middle(cycles > fifth ? fifth : 0), late = middle(cycles - fifth);
    console.log(`  ${what}: ${early.toFixed(0)} → ${late.toFixed(0)} ${unit}`);
    budget(`long-${what}-a-cycle`, (late - early) / Math.max(1, cycles - 2 * fifth), unit, limit);
  };
  report("heap", "heap", "kB", 20);
  report("wasm", "wasm", "kB", 0);
  report("nodes", "nodes", "nodes", 10);
  report("listeners", "listeners", "listeners", 15);
  report("documents", "documents", "documents", 0);
  report("rows", "rows", "rows");
  report("brain", "brain", "kB", 1000);
  report("open", "open", "ms");
  report("page-ms", "pageMs", "ms");
  report("brain-ms", "brainMs", "ms");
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
    console.log(`${target.url}, ${await evaluate(S, "document.visibilityState")}:`);
    const prefix = new URL(target.url).origin;
    const c = await idle(browser, { S, l: link(browser, sessionId) }, prefix, secs, false);
    budget("tab-longest-task", c.longest, "ms");
    const m = await metrics(S);
    budget("tab-heap", m.heap, "MB");
    budget("tab-nodes", m.nodes, "nodes");
    const f = await footprint(browser, c.pid);
    budget("tab-renderer", f.renderer, "MB");
    budget("tab-gpu", f.gpu, "MB");
    await browser.send("Target.detachFromTarget", { sessionId });
  } finally {
    browser.close();
  }
}

if (tab) await readTab();
else if (!slice && !process.env.GITHUB_ACTIONS) capped();
else await soak();
