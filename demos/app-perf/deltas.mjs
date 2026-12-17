#!/usr/bin/env node
// Whether the page patched by each Step equals a page opened fresh on the
// same rows, and what each kind of Step costs the page's main thread.
//
//   node demos/app-perf/deltas.mjs [--repo DIR] [--brain NAME] [--streams recorded,synthetic]
//       [--record SECS] [--steps FILE] [--view FILE] [--every N] [--budget CLASS=MS,...]
//       [--only cost|compare|open|close|rebuild|steps] [--motion] [--keep] [--trace DIR]
//
// The page's document, scripts and wasm come from a throwaway brain of the
// clone at --repo (default: this one), started with `dev/drive.mjs up
// --brain NAME` (default `deltas`) and ended afterwards unless --keep. So
// to run it on another branch, run it with `--repo` naming that branch's
// clone. The brain's own rows are never seen: an init script replaces the
// page's `/link` socket with a replay socket the demo feeds, and drops
// everything the page sends. Every page is a phone (390x844, DPR 2, touch,
// CPU 4x) with reduced motion, in a browser context of its own, and its
// `Date` frozen at the demo's clock, which the demo moves on purpose; a
// timer that a move of the clock makes due runs then.
//
// Streams, each a View and then Steps:
// - recorded: the home brain's messages to a tab, `--steps FILE` (default
//   steps.ignore.jsonl here; `--record SECS`, or no such file, records it
//   first, for SECS or 60 s, from the home brain at $HOME_BRAIN or
//   http://127.0.0.1:4320, sending nothing, so the brain stores nothing
//   of the link). The clock is each message's
//   recorded time.
// - synthetic: episodes made from a saved view (`--view FILE`, default
//   view.ignore.json here, or without it the recorded stream's View), each a sequence of valid Steps: a state
//   change, the biggest row resent, a new leg in a small family and in the
//   biggest, a spawn, background work added, passed on and finished, a
//   member becoming due, a task finishing and then, with no Step, the
//   clock moving past its fold, a parent renamed, a row gone and back, a
//   dependency joining two families and then removed, the queue, usage and draft rows changed,
//   set and gone, an as-of-only Step, and a relink (a whole View, rows
//   changed and one gone, its keys shuffled) with a Step after it. Half
//   way, a small family's card opens, and stays open until, last, one of
//   Max's finished chats opens and he resumes it: its card moves to the
//   resume and must not close on the way.
//
// Compare: a page is fed the stream; at each checkpoint (every synthetic
// Step; every Nth recorded Step and the last) a second page is opened fresh
// on the rows the demo itself accumulated from the stream, as one View,
// and both are read in page context through the page's own modules:
// rows, creation order, `byId`, the graph (nodes and projects, folds
// included), each project's layout input (`nodesOf`), positions and
// routes; and visible state: node elements (class, text, transform),
// the SVG's non-empty paths in order (each one's pieces in any order: one
// colour, so they draw the same), each big node's blob (its state, letter,
// hollow and pips, from draw.js's sessions), the open card's panel (each
// element's tag, class, title, width and own words), the canvas's marks
// as it was last given them (each one's place and what it shows), the
// offscreen marks with both cameras made equal, title, bottom bar. A fresh page
// opens the card the stream has open, as the patched one did. It prints the first
// difference. Episodes also check that they did what they say (a join puts
// two tasks in one project, the fold crossing folds), so a stream that
// changed nothing cannot pass. Self-test: two Steps (an appearance and a
// structural one) are dropped from a page's feed in turn, and the compare
// must report the row and the node elements that differ.
//
// Cost: a page fed each stream alone, traced. Per Step class
// (appearance, big-row, structural, structural-small, structural-biggest,
// relink, clock), the main thread's CPU time (thread time, which the box's load
// leaves alone) of the message's task, and of every task in the second
// after it (the frames it caused) less what the page costs idle over a
// second, measured before the Steps, p50, p95 and max, with the forced
// layouts inside the message's task. The page's open is a class of its
// own, `load`: the View's task, and every task until the page has drawn
// it and idled. `--budget appearance=8,...` fails the
// run when a class's p95 over that second passes its budget;
// `--budget longest:structural-biggest=70` when the p95 of each Step's
// longest main-thread task does.
// With `--motion`, the cost's pages move as Max's does, so a Step's glide
// runs its frames, and each class adds its frames in the 600 ms after it
// (those that ran an animation frame): the script of each (its animation
// frame callbacks) and the whole frame, p50/p95/max. A budget
// `frame:structural-small=8` fails the run when a class's p95 script per
// frame passes it.
//
// Open: on the first stream, a page opened cold on its View, which Max then
// leaves (the page is hidden: a headless page never is, so `document.hidden`
// is made true and `visibilitychange` sent), and opened again in the same
// browser context, so with whatever the page kept on the device, its link
// fed the rows after every Step. For each open: when the map was first drawn
// (the end of the first frame holding its nodes) after the navigation began,
// and the longest main-thread task until it settled. The warm open fails
// past `--budget open-map=300,open-longest=100,open-wasm=70,open-tojs=64,open-read=50,hide-write=20`
// (those are the defaults; `open-wasm` and `open-tojs` time the tab opening
// on the kept rows, and those rows reaching the page's JavaScript, parsed;
// `open-read` the store's answer to reading the rows kept (`harness-kept`,
// where the page keeps its rows), on the settled warm page; `hide-write`
// the main thread's CPU in the task that hides the cold page, where all it
// keeps is copied),
// and once settled must equal a page opened fresh on the same rows. With
// --trace DIR, each open's trace, with JS stacks and CPU samples, is
// written to `DIR/open cold.json` and `DIR/open warm.json`, for DevTools.
//
// Close (`--only close`): the page opened on the stream's View, hidden and
// at once closed, the way Max hides a tab and closes it. A new page in the
// same browser context must find the rows the hide kept.
//
// Rebuild (`--only rebuild`): the page links to the demo's brain itself,
// opened cold, hidden, then opened again after a page file is added (so
// the page's build changes). That warm open's link must bring a Step of
// fewer rows than the cold one's, and the page then show the same nodes.
//
// Steps (`--only steps`, no page or brain): what the recorded stream's
// messages weigh as they leave the brain. The View's bytes, and the task
// rows' fields that weigh most; every Step's bytes; the Steps that set the
// hot task's row (the task set most often in at least 3 Steps, if one
// is), p50/p95/max; and the live feed. Which task is hot is the
// recording's luck, so a hot Step is also weighed for every task the View
// has live (not done): a Step on it sets its task row and its `legs:` row
// if it has one, each whole, so it weighs at least those. It fails over the
// budgets: the View 3.6 MB, and a hot Step 10 kB, as the larger of the p95
// of those live tasks' rows and the p95 of the hot task's Steps. Bytes are
// UTF-8, as they cross the wire.
//
// What it does not cover: that derive's picture is right (both pages run
// the same derive), only that patching equals deriving from scratch; the
// blobs' pixels (what each blob is given to show is compared, not what
// the canvas draws of it); the card's log, which the demo serves empty.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { evaluate, kb, launch, load, mainThread, PHONE, quantile, spread, tabIn, traced, wait } from "./chromium.mjs";

const here = path.dirname(new URL(import.meta.url).pathname);
const args = process.argv.slice(2);
const opt = (name, dflt) => { const i = args.indexOf(name); return i < 0 ? dflt : args[i + 1]; };
const repo = path.resolve(opt("--repo", path.join(here, "../..")));
const brainName = opt("--brain", "deltas");
const streams = opt("--streams", "recorded,synthetic").split(",");
const every = +opt("--every", 8);
const only = opt("--only", null);
const motion = args.includes("--motion");
const TRACE = opt("--trace", null) && path.resolve(opt("--trace"));
const stepsFile = path.resolve(opt("--steps", path.join(here, "steps.ignore.jsonl")));
const viewFile = path.resolve(opt("--view", path.join(here, "view.ignore.json")));
const budgets = Object.fromEntries((opt("--budget", "") || "").split(",").filter(Boolean).map((b) => { const [k, v] = b.split("="); if (!(+v > 0)) throw new Error(`--budget ${b}: want CLASS=MS`); return [k, +v]; }));
const failures = [];
const failed = (what) => { failures.push(what); console.log(`  FAIL ${what}`); };

// ─── Inputs ────────────────────────────────────────────────────────────────
if (opt("--record", null) || !fs.existsSync(stepsFile)) await record(+opt("--record", 60));
async function record(secs) {
  const home = process.env.HOME_BRAIN ?? "http://127.0.0.1:4320";
  const id = [...crypto.getRandomValues(new Uint8Array(8))].map((b) => b.toString(16).padStart(2, "0")).join("");
  const lines = [];
  const ws = new WebSocket(`${home.replace(/^http/, "ws")}/link?replica=${id}`);
  ws.onmessage = (m) => { if (m.data) lines.push(JSON.stringify({ t: Date.now(), m: String(m.data) })); };
  ws.onerror = (e) => { throw new Error(`recording from ${home}: ${e.message}`); };
  await wait(secs * 1000);
  ws.close();
  if (!lines.length || !JSON.parse(lines[0]).m.startsWith('{"View"')) throw new Error(`recording from ${home}: no View in ${secs} s`);
  fs.writeFileSync(stepsFile, lines.join("\n") + "\n");
  console.log(`recorded ${lines.length} messages from ${home} in ${secs} s to ${stepsFile}`);
}

if (only === "steps") { weigh(); process.exit(failures.length ? 1 : 0); }
function weigh() {
  const recs = recording(), lines = recs.map((l) => l.m);
  const bytes = (x) => Buffer.byteLength(typeof x === "string" ? x : JSON.stringify(x));
  const span = (recs.at(-1).t - recs[0].t) / 1000;
  const views = lines.filter((m) => m.startsWith('{"View"'));
  const view = views[0], rows = JSON.parse(view).View.rows;
  const fields = new Map();
  for (const r of Object.values(rows)) if (r.Task) for (const [k, v] of Object.entries(r.Task)) fields.set(k, (fields.get(k) ?? 0) + bytes(v));
  console.log(`recorded ${lines.length} messages over ${span.toFixed(0)} s in ${path.basename(stepsFile)}`);
  console.log(`  View: ${kb(bytes(view))}, ${Object.keys(rows).length} rows (${Object.values(rows).filter((r) => r.Task).length} tasks); task rows' heaviest fields: ${[...fields].sort((a, b) => b[1] - a[1]).slice(0, 6).map(([k, b]) => `${k} ${kb(b)}`).join(", ")}`);
  const steps = lines.filter((m) => m.startsWith('{"Step"')).map((m) => ({ bytes: bytes(m), keys: JSON.parse(m).Step.set.map(([k]) => k) }));
  console.log(`  Steps: ${steps.length}, p50/p95/max ${spread(steps.map((s) => s.bytes), kb)}`);
  const sets = new Map();
  for (const s of steps) for (const k of s.keys) if (k.startsWith("task:")) sets.set(k, (sets.get(k) ?? 0) + 1);
  const [hot, n] = [...sets].sort((a, b) => b[1] - a[1])[0] ?? [];
  const hots = n >= 3 ? steps.filter((s) => s.keys.includes(hot)).map((s) => s.bytes) : [];
  console.log(hots.length ? `  the hot task ${hot.slice(5)}: ${n} Steps set its row, p50/p95/max ${spread(hots, kb)}` : "  no hot task: no task's row is set in 3 Steps");
  const pieces = lines.filter((m) => m.startsWith('{"Live"'));
  console.log(`  Live: ${pieces.length} pieces, ${kb(pieces.reduce((a, m) => a + bytes(m), 0))}${views.length > 1 ? `; ${views.length - 1} more Views` : ""}`);
  // Which task is hot is the recording's luck, so a hot Step is also
  // weighed for every live task: the rows a Step on it sets, its task row
  // and its legs row, each whole.
  const live = Object.entries(rows).filter(([, r]) => r.Task && r.Task.waiting?.kind !== "done").map(([k, r]) => {
    const legs = `legs:${k.slice(5)}`;
    return { name: r.Task.name, bytes: bytes([k, r]) + (rows[legs] ? bytes([legs, rows[legs]]) : 0) };
  }).sort((a, b) => b.bytes - a.bytes);
  console.log(`  a Step on each of the View's ${live.length} live tasks sets its task and legs rows: p50/p95/max ${spread(live.map((r) => r.bytes), kb)}; heaviest ${live.slice(0, 3).map((r) => `${r.name} ${kb(r.bytes)}`).join(", ")}`);
  const hotStep = Math.max(live.length ? quantile(live.map((r) => r.bytes), 0.95) : 0, hots.length ? quantile(hots, 0.95) : 0);
  for (const [what, v, bar] of [["the View", bytes(view), 3.6e6], ["a hot Step (p95, the larger of the live tasks' rows and the hot task's Steps)", hotStep, 10e3]]) {
    if (v > bar) failed(`${what} ${kb(v)}: budget ${kb(bar)}`); else console.log(`  ${what} ${kb(v)}: within ${kb(bar)}`);
  }
}

// A stream: its opening View and its Steps, each `{ desc, cls, clock, msg }`,
// some with `check` (compare there) and `expect` (what the fresh page must show).
const SHAPE = ["legs", "leg", "work", "owner", "from", "origin", "due", "pause", "stop", "outcome", "created", "name", "role"];
// The recorded stream, `{ t, m }` for each message, its rows as the clone
// under test serves them.
function recording() {
  const serve = rowsAsServed();
  return fs.readFileSync(stepsFile, "utf8").trim().split("\n").map((l) => JSON.parse(l)).map((l) => ({ ...l, m: serve(l.m) }));
}
// A stream's messages as the clone under test would send them. A brain
// built before task rows were made lean puts a task's mandate, legs and
// head leg on its row; a lean one names the mandate's value instead (a
// digest stands in for it here), serves it at /mandate/<id>/<value>, and
// the legs as the row `legs:<id>`, without each dependency's `at`, sent in
// a Step only when they changed, as the brain's diff does. A recording of
// lean rows passes through as it is.
function rowsAsServed() {
  const lean = fs.readFileSync(path.join(repo, "crates/face-tab/src/lib.rs"), "utf8").includes("Legs(TaskId)");
  const held = new Map(); // a legs row's key -> its JSON, as the page holds it
  const split = (key, row) => {
    if (!row.Task || !("legs" in row.Task)) return [[key, row]];
    const { mandate, legs, leg, ...rest } = row.Task;
    const task = { ...rest, mandate: createHash("sha256").update(JSON.stringify(mandate ?? null)).digest("hex") };
    if (!legs) return [[key, { Task: task }]];
    return [[key, { Task: task }], [`legs:${task.id}`, { Legs: { leg, legs: legs.map((l) => ({ ...l, on: l.on.map(({ at: _at, ...d }) => d) })) } }]];
  };
  return (msg) => {
    if (!lean || !msg || !(msg.startsWith('{"View"') || msg.startsWith('{"Step"'))) return msg;
    const d = JSON.parse(msg);
    if (d.View) {
      held.clear();
      const rows = Object.entries(d.View.rows).flatMap(([k, r]) => split(k, r));
      for (const [k, r] of rows) if (k.startsWith("legs:")) held.set(k, JSON.stringify(r));
      d.View.rows = Object.fromEntries(rows);
    } else {
      const set = d.Step.set.flatMap(([k, r]) => split(k, r)).filter(([k, r]) => {
        if (!k.startsWith("legs:")) return true;
        const json = JSON.stringify(r);
        if (held.get(k) === json) return false;
        held.set(k, json);
        return true;
      });
      const gone = d.Step.gone.flatMap((k) => (k.startsWith("task:") && held.delete(`legs:${k.slice(5)}`) ? [k, `legs:${k.slice(5)}`] : [k]));
      d.Step = { ...d.Step, set, gone };
    }
    return JSON.stringify(d);
  };
}
function recorded() {
  const lines = recording().filter((l) => !l.m.startsWith('{"Live"'));
  const [open, ...rest] = lines;
  if (!open.m.startsWith('{"View"')) throw new Error(`${stepsFile} does not open with a View`);
  const rows = new Map(Object.entries(JSON.parse(open.m).View.rows));
  const steps = rest.map((l, i) => {
    const d = JSON.parse(l.m);
    const cls = d.View ? "relink" : classify(d.Step, rows);
    if (d.View) { rows.clear(); for (const [k, r] of Object.entries(d.View.rows)) rows.set(k, r); }
    else { for (const k of d.Step.gone) rows.delete(k); for (const [k, r] of d.Step.set) rows.set(k, r); }
    return { desc: `recorded ${i + 1}`, cls, clock: l.t, msg: l.m, check: (i + 1) % every === 0 || i === rest.length - 1 };
  });
  return { name: "recorded", open: { clock: open.t, msg: open.m }, steps };
}
// What a recorded Step changed, as the design's Step classes name it.
function classify(step, rows) {
  const done = (t) => t?.waiting?.kind === "done";
  for (const k of step.gone) if (k.startsWith("task:") || k.startsWith("legs:")) return "structural";
  for (const [k, r] of step.set) {
    if (r.Legs) return "structural";
    if (!r.Task) continue;
    const old = rows.get(k)?.Task;
    if (!old || done(old) !== done(r.Task) || SHAPE.some((f) => JSON.stringify(old[f]) !== JSON.stringify(r.Task[f]))) return "structural";
  }
  return step.set.some(([, r]) => JSON.stringify(r).length > 100_000) ? "big-row" : "appearance";
}

function synthetic() {
  const saved = fs.existsSync(viewFile) ? JSON.parse(fs.readFileSync(viewFile, "utf8")) : JSON.parse(JSON.parse(fs.readFileSync(stepsFile, "utf8").split("\n")[0]).m).View;
  const [writer, seq0] = saved.as_of.split(".");
  let seq = +seq0;
  const cur = new Map(Object.entries(saved.rows));
  const tasks = [...cur.values()].filter((r) => r.Task).map((r) => r.Task);
  const byId = new Map(tasks.map((t) => [t.id, t]));
  let clock = Math.max(...tasks.map((t) => t.waiting?.since ?? 0)) + 60_000;
  const open = { clock, msg: JSON.stringify({ View: { as_of: saved.as_of, standing: { upto: 0, refused: {} }, rows: saved.rows } }) };
  const steps = [];
  const task = (id) => structuredClone(cur.get(`task:${id}`).Task);
  const put = (t) => [`task:${t.id}`, { Task: t }];
  const step = (desc, cls, set, gone = [], more = {}) => {
    clock += more.advance ?? 1000;
    for (const k of gone) cur.delete(k);
    for (const [k, r] of set) cur.set(k, r);
    steps.push({ desc, cls, clock, check: true, ...more, msg: JSON.stringify({ Step: { as_of: `${writer}.${++seq}`, standing: null, set, gone } }) });
  };
  let n = 0;
  const hex = () => (++n).toString(16).padStart(64, "0");
  const newId = () => `d0d0d0d0d0d0d0d0.${++n}.0`;
  // The families, roughly: tasks under one root by owner or from.
  const rootOf = (t) => { for (let i = 0; i < 100; i++) { const p = t.owner ?? t.from; if (!p || !byId.has(p)) return t.id; t = byId.get(p); } return t.id; };
  const groups = new Map();
  for (const t of tasks) (groups.get(rootOf(t)) ?? groups.set(rootOf(t), []).get(rootOf(t))).push(t);
  const live = (t) => t.waiting?.kind !== "done" && t.leg;
  const bySize = [...groups].sort((a, b) => a[1].length - b[1].length || (a[0] < b[0] ? -1 : 1));
  const pick = (what, ok) => { const g = bySize.find(([, ts]) => ok(ts)); if (!g) throw new Error(`${viewFile} has no ${what}: give another --view`); return g; };
  const [g1, ts1] = pick("small family with a live task", (ts) => ts.length >= 2 && ts.length <= 40 && ts.some(live));
  const [g2, ts2] = pick("second small family with a live task", (ts) => ts !== ts1 && ts.length >= 1 && ts.length <= 40 && ts.some(live) && !ts.some((t) => (t.work ?? []).some((w) => w.running)));
  const maxDone = (x, ts) => !x.owner && x.waiting?.kind === "done" && !ts.some((y) => y.from === x.id && y.origin === "resume");
  const [, tsM] = pick("small family with a finished chat of Max's", (ts) => ts !== ts1 && ts.length <= 40 && ts.some((x) => maxDone(x, ts)));
  const [, tsF] = pick("small family with one live task and nothing running", (ts) => ts !== ts1 && ts !== ts2 && ts.length <= 40 && ts.filter((t) => t.waiting?.kind !== "done").length === 1 && ts.find((t) => t.waiting?.kind !== "done").leg && !ts.some((t) => (t.work ?? []).some((w) => w.running)));
  const biggest = bySize.at(-1)[1];
  const S1 = ts1.find(live).id, S2 = ts2.find(live).id, F = tsF.find((t) => t.waiting?.kind !== "done").id, B = biggest.find(live)?.id;
  if (!B) throw new Error(`${viewFile}: the biggest family has no live task`);
  const bigRow = tasks.reduce((a, t) => (JSON.stringify(t).length > JSON.stringify(a).length ? t : a));
  console.log(`  synthetic from ${fs.existsSync(viewFile) ? path.basename(viewFile) : "the recorded View"}: small families ${g1} (${ts1.length} tasks), ${g2} (${ts2.length}); folding ${tsF[0].id}; biggest ${biggest.length} tasks; big row ${(JSON.stringify(bigRow).length / 1e3).toFixed(0)} kB`);
  const newLeg = (t, began, on) => { const key = `${t.id}/${began}:${hex()}`; t.legs = [...t.legs, { key, began, first: hex(), at: clock, on: on.map((leg) => ({ leg, at: hex() })) }]; t.leg = key; t.head = hex(); return t; };
  const sameProject = (a, b) => (r) => { const ca = r.model.taskComp[a], cb = r.model.taskComp[b]; return ca !== undefined && ca === cb ? null : `${a} and ${b} are not in one project`; };
  const apart = (a, b) => (r) => (sameProject(a, b)(r) === null ? `${a} and ${b} are still in one project` : null);
  const hasNode = (id) => (r) => (r.model.nodes[id] ? null : `no node ${id}`);
  const noNode = (id) => (r) => (r.model.nodes[id] ? `node ${id} is still there` : null);

  let t = task(S1);
  t.waiting = { kind: "model", call: newId(), since: clock, streaming: true };
  step("a small family's task starts writing", "appearance", [put(t)], [], { drop: "row" });
  t = task(S1); t.waiting = { kind: "max", since: clock, calls: [] };
  step("it waits on Max", "appearance", [put(t)]);
  t = structuredClone(bigRow); t.head = hex(); t.waiting = { ...t.waiting, since: clock };
  step(`the biggest row (${(JSON.stringify(t).length / 1e3).toFixed(0)} kB) resent`, "big-row", [put(t)]);
  step("a new leg in a small family", "structural-small", [put(newLeg(task(S1), "carry", [task(S1).leg]))], [], { expect: hasNode(S1) });
  step("a new leg in the biggest family", "structural-biggest", [put(newLeg(task(B), "carry", [task(B).leg]))], [], { expect: hasNode(B) });
  const parent = task(S1), K1 = newId(), K2 = newId();
  const kid = (id, i, due) => ({ ...structuredClone(parent), id, name: `${parent.name}-kid${i}`, created: { seq: 1e9 + i, at: clock }, origin: "fresh", from: null, owner: parent.id, due,
    legs: [{ key: `${id}/start`, began: "start", first: hex(), at: clock, on: [{ leg: parent.leg, at: hex() }] }], leg: `${id}/start`, work: [], head: hex(), waiting: { kind: "model", call: newId(), since: clock, streaming: false }, outcome: null, mandate: "a kid" });
  step("a spawn: two members", "structural-small", [put(kid(K1, 1, false)), put(kid(K2, 2, true))], [], { drop: "nodes", expect: (r) => hasNode(K1)(r) ?? hasNode(K2)(r) ?? sameProject(S1, K1)(r) });
  const call = newId();
  t = task(S1); t.work = [...(t.work ?? []), { call, name: "build", leg: t.leg, at: hex(), running: true, ended: null, failed: false, stopped: false, holder: S1, passed: [], due: true }];
  step("background work added", "structural-small", [put(t)], [], { expect: hasNode(`w:${call}`) });
  t = task(S1); t.work = t.work.map((w) => (w.call === call ? { ...w, holder: S2, passed: [{ to: S2, at: clock }] } : w));
  step("the work passed to another task", "structural-small", [put(t)], [], { expect: hasNode(`w:${call}:0`) });
  t = task(S1); t.work = t.work.map((w) => (w.call === call ? { ...w, running: false, ended: clock, due: false } : w));
  step("the work finished", "structural-small", [put(t)]);
  t = task(K1); t.waiting = { kind: "done", since: clock }; t.outcome = { kind: "result" }; t.due = true;
  step("a member finishes and becomes due", "structural-small", [put(t)]);
  const D1 = biggest.find((x) => x.waiting?.kind === "done" && x.outcome?.kind === "result");
  if (!D1) throw new Error(`${viewFile}: the biggest family has no finished task to recolour`);
  t = task(D1.id); t.outcome = { kind: "failed" };
  step("a finished task turns out failed: its node's mark goes red", "appearance", [put(t)]);
  t = task(F); t.waiting = { kind: "done", since: clock }; t.outcome = { kind: "result" };
  step("a small family's last live task finishes", "structural-small", [put(t)]);
  clock += 31 * 60_000;
  steps.push({ desc: "31 minutes on, no Step: the finished family folds", cls: "clock", clock, check: true, msg: null, expect: (r) => (r.model.folded.includes(rootOf(byId.get(F))) || r.model.folded.some((root) => r.model.compTasks[root]?.includes(F)) ? null : `${F}'s project did not fold`) });
  steps.push({ desc: `${S1}'s card opened`, cls: "open", clock, check: true, msg: null, open: S1 });
  t = task(S1); t.name = `${t.name} renamed`;
  step("a parent renamed: its members' labels change", "structural-small", [put(t)]);
  const kept = task(K2);
  step("a member's row gone", "structural-small", [], [`task:${K2}`], { expect: noNode(K2) });
  step("and back", "structural-small", [put(kept)], [], { expect: hasNode(K2) });
  const before = task(S2);
  step("a new dependency joins two families", "structural-small", [put(newLeg(task(S2), "join", [task(S2).leg, task(S1).leg]))], [], { expect: sameProject(S1, S2) });
  step("and is removed: they split", "structural-small", [put(before)], [], { expect: apart(S1, S2) });
  const queue = structuredClone(cur.get("queue"));
  step("the queue reordered, with a new entry", "appearance", [["queue", { Queue: [{ task: S1, since: clock, why: "Do: look at this" }, ...queue.Queue.slice().reverse()] }]]);
  step("the queue gone", "appearance", [], ["queue"]);
  step("the queue back", "appearance", [["queue", queue]]);
  const u = structuredClone(cur.get("usage") ?? { Usage: {} }); u.Usage.at = clock;
  step("a usage reading", "appearance", [["usage", u]]);
  const draftKey = [...cur.keys()].find((k) => k.startsWith("draft:"));
  const newDraft = `draft:${newId()}`;
  step("a draft set", "appearance", [[newDraft, structuredClone(cur.get(draftKey))]]);
  step("and gone", "appearance", [], [newDraft]);
  step("an as-of-only Step", "appearance", []);
  // A relink: the whole view again, a few rows changed and one gone, keys shuffled.
  t = task(S1); t.waiting = { kind: "model", call: newId(), since: clock, streaming: false }; cur.set(`task:${S1}`, { Task: t });
  t = task(K1); t.name = `${t.name} again`; cur.set(`task:${K1}`, { Task: t });
  cur.delete(`task:${K2}`);
  clock += 1000;
  steps.push({ desc: "a relink: a whole View, rows changed, one gone, keys shuffled", cls: "relink", clock, check: true, expect: noNode(K2),
    msg: JSON.stringify({ View: { as_of: `${writer}.${++seq}`, standing: { upto: 0, refused: {} }, rows: Object.fromEntries(shuffled([...cur])) } }) });
  t = task(S1); t.waiting = { kind: "max", since: clock, calls: [] };
  step("a Step after the relink", "appearance", [put(t)]);
  // Max sends into his finished chat: its resume is a task the map has no
  // place for until its layout lands, and the card moves to it after that.
  const M = tsM.find((x) => maxDone(x, tsM)).id, R = newId();
  steps.push({ desc: `${M}'s card opened: one of Max's finished chats`, cls: "open", clock, check: true, msg: null, open: M });
  t = { ...task(M), id: R, origin: "resume", from: M, owner: null, created: { seq: 1e9 + 3, at: clock }, legs: [{ key: `${R}/start`, began: "start", first: hex(), at: clock, on: [{ leg: task(M).leg, at: hex() }] }],
    leg: `${R}/start`, work: [], head: hex(), waiting: { kind: "model", call: newId(), since: clock, streaming: false }, outcome: null };
  step(`Max resumes it: the card moves to ${R}, staying open`, "structural-small", [put(t)], [], { opens: R, keepsCard: true, expect: hasNode(R) });
  const serve = rowsAsServed();
  return { name: "synthetic", open: { ...open, msg: serve(open.msg) }, steps: steps.map((s) => ({ ...s, msg: serve(s.msg) })) };
}
// A fixed shuffle, so runs repeat.
function shuffled(xs) {
  let s = 12345;
  const out = [...xs];
  for (let i = out.length - 1; i > 0; i--) { s = (s * 1103515245 + 12345) % 2147483648; const j = s % (i + 1); [out[i], out[j]] = [out[j], out[i]]; }
  return out;
}

// The rows a stream holds after its first `upto` Steps, as one View, its
// keys shuffled: derived from the stream alone, never from a page.
function viewAfter(stream, upto) {
  const v = JSON.parse(stream.open.msg).View;
  const rows = new Map(Object.entries(v.rows));
  let { as_of, standing } = v;
  for (const s of stream.steps.slice(0, upto)) {
    const d = JSON.parse(s.msg);
    if (!d) continue;
    if (d.View) { rows.clear(); for (const [k, r] of Object.entries(d.View.rows)) rows.set(k, r); ({ as_of, standing } = d.View); continue; }
    for (const k of d.Step.gone) rows.delete(k);
    for (const [k, r] of d.Step.set) rows.set(k, r);
    as_of = d.Step.as_of;
    if (d.Step.standing) standing = d.Step.standing;
  }
  return JSON.stringify({ View: { as_of, standing, rows: Object.fromEntries(shuffled([...rows])) } });
}

// ─── The pages ─────────────────────────────────────────────────────────────
// Before the page's first script: Date frozen at CLOCK (moved by
// `__clock`), and the `/link` socket a replay socket that `__feed` drives.
const init = (clock) => `(() => {
  let now = ${clock};
  const D = Date;
  window.Date = class extends D { constructor(...a) { if (a.length) super(...a); else super(now); } static now() { return now; } };
  // Timers keep real time, and a timer the clock's move made due runs then.
  const timers = new Map(), T = setTimeout, C = clearTimeout;
  window.setTimeout = (f, ms = 0, ...a) => { const id = T(() => { timers.delete(id); f(...a); }, ms); timers.set(id, { due: now + ms, f: () => f(...a) }); return id; };
  window.clearTimeout = (id) => { timers.delete(id); C(id); };
  window.__clock = (t) => { now = t; for (const [id, x] of timers) if (x.due <= now) { clearTimeout(id); T(x.f); } };
  const links = window.__links = [];
  window.__sent = 0;
  class Replay {
    constructor(url) { this.url = url; this.readyState = 0; links.push(this); setTimeout(() => { this.readyState = 1; this.onopen?.({}); }); }
    send() { window.__sent++; }
    close() { this.readyState = 3; }
    addEventListener() {}
    removeEventListener() {}
  }
  // The open card's log is the brain's: here every context is empty, and
  // so is every task's list of versions.
  const F = window.fetch;
  window.fetch = (u, o) => {
    const at = new URL(u instanceof Request ? u.url : String(u), location.href).pathname;
    if (at.startsWith("/context/")) return Promise.resolve(new Response('{"at":0,"length":0,"reset":false,"entries":[]}', { headers: { "content-type": "application/json" } }));
    if (at.startsWith("/versions/")) return Promise.resolve(new Response("{}", { headers: { "content-type": "application/json" } }));
    return F(u, o);
  };
  // How long the tab's wasm takes to open (reading the rows kept, on a warm
  // open) and to read a message, and how long the rows that changed take to
  // reach the page's JavaScript: the export, its output decoded and parsed.
  const stages = window.__stages = { open: [], down: [], changed: [], read: [] };
  // What the page keeps on the device (kept.js): how long each read of what
  // it kept takes to answer, and how many of its writes are still to land.
  const OS = IDBObjectStore.prototype;
  for (const m of ["get", "getAll"]) {
    const g = OS[m];
    OS[m] = function (...a) {
      const r = g.apply(this, a), t = performance.now();
      r.addEventListener("success", () => stages.read.push({ ms: performance.now() - t }));
      return r;
    };
  }
  window.__writing = 0;
  const X = IDBDatabase.prototype.transaction;
  IDBDatabase.prototype.transaction = function (...a) {
    const tx = X.apply(this, a);
    if (a[1] === "readwrite") { window.__writing++; const end = () => window.__writing--; tx.addEventListener("complete", end); tx.addEventListener("abort", end); }
    return tx;
  };
  const P = JSON.parse;
  let parsing = null;
  JSON.parse = (...a) => { const v = P(...a); if (parsing) { parsing.at(-1).ms += performance.now() - parsing.at(-1).t; parsing = null; console.timeStamp("tojs-end"); } return v; };
  const timed = (name, f) => (...a) => { if (name === "changed") console.timeStamp("tojs"); const t = performance.now(); const r = f(...a); const ms = performance.now() - t; stages[name].push({ ms, wasm: ms, t: performance.now() }); if (name === "changed") parsing = stages.changed; return r; };
  const I = WebAssembly.instantiateStreaming;
  WebAssembly.instantiateStreaming = async (...a) => {
    const r = await I(...a), x = r.instance.exports;
    if (!x.changed) return r;
    const exports = { ...x, open: timed("open", x.open), down: timed("down", x.down), changed: timed("changed", x.changed) };
    return { module: r.module, instance: { exports } };
  };
  window.WebSocket = new Proxy(WebSocket, { construct(W, a) { return String(a[0]).includes("/link?") ? new Replay(a[0]) : new W(...a); } });
  // A message, delivered in a task of its own as a socket's is.
  window.__feed = (data, label) => new Promise((ok, no) => setTimeout(() => {
    if (data === null) { console.timeStamp(label); return ok(); }
    const l = links.at(-1);
    if (!l || l.readyState !== 1) return no(new Error("the page has no open link"));
    console.timeStamp(label);
    try { l.onmessage({ data }); ok(); } catch (e) { no(e); }
  }));
  // Until what the message started has drawn: fonts, then (with \`drain\`)
  // the map drawn from a layout begun after the message, then frames. From
  // a frame on, so its reads are not counted in the message's task.
  // When the map was first drawn: the end of the first frame with a node.
  const seen = new MutationObserver(() => {
    if (!document.getElementById("nodes")?.firstChild) return;
    seen.disconnect();
    requestAnimationFrame(() => setTimeout(() => { window.__mapDrawn = performance.now(); }));
  });
  seen.observe(document, { childList: true, subtree: true });
  window.__settle = async (drain) => {
    await new Promise((r) => requestAnimationFrame(() => setTimeout(r)));
    await document.fonts.ready;
    if (drain) await (await import("/page/" + document.documentElement.innerHTML.match(/\\/page\\/([0-9a-f]+)\\//)[1] + "/draw.js")).refresh();
    for (let i = 0; i < 4; i++) await new Promise((r) => requestAnimationFrame(() => setTimeout(r, 60)));
  };
})()`;

// What a page holds and shows, canonical, read through its own modules.
// `cam`: the camera to show the offscreen marks from.
const READ = `async (cam, detail) => {
  const B = document.documentElement.innerHTML.match(/\\/page\\/([0-9a-f]+)\\//)[1];
  const M = await import("/page/" + B + "/map.js"), D = await import("/page/" + B + "/draw.js"), C = await import("/page/" + B + "/camera.js");
  const v = M.view;
  const rows = new Map();
  for (const t of v.tasks) rows.set("task:" + t.id, t);
  if (v.queue.length) rows.set("queue", v.queue);
  for (const { id, ...d } of v.drafts) rows.set("draft:" + id, d);
  const harness = Object.fromEntries(Object.entries(v).filter(([k]) => !["as_of", "seq", "tasks", "queue", "drafts", "usage"].includes(k)).sort());
  rows.set("harness", harness);
  if (v.usage) rows.set("usage", v.usage);
  const lit = () => [...document.querySelectorAll("#edges path")].filter((p) => p.getAttribute("d"));
  if (detail?.row) return rows.get(detail.row) ?? null;
  if (detail?.edge !== undefined) return lit()[detail.edge]?.getAttribute("d").split(/(?=M)/).sort() ?? null;
  const hash = (s) => { let x = 2166136261; for (let i = 0; i < s.length; i++) { x ^= s.charCodeAt(i); x = Math.imul(x, 16777619); } return (x >>> 0).toString(16) + "/" + s.length; };
  const r2 = (k, x) => (typeof x === "number" ? Math.round(x * 100) / 100 : x);
  const sortMap = (m, f) => Object.fromEntries([...m].sort((a, b) => (a[0] < b[0] ? -1 : 1)).map(([k, x]) => [k, f(x)]));
  const ids = (ts) => [...ts].map((t) => t.id ?? t);
  const out = { model: {}, visible: {} }, m = out.model, s = out.visible;
  m.rows = sortMap(rows, (r) => hash(JSON.stringify(r)));
  m.order = v.tasks.map((t) => t.id);
  m.byId = Object.keys(M.byId).filter((id) => M.byId[id] !== rows.get("task:" + id)).concat(v.tasks.filter((t) => M.byId[t.id] !== t).map((t) => t.id)).sort();
  m.nodes = sortMap(M.graph.nodes, (n) => ({ kind: n.kind, task: n.t?.id, life: n.life, line: n.line, big: !!n.big, solid: n.solid ?? null, end: n.end ?? null, old: !!n.old, pips: n.pips ?? null, running: !!n.running, yours: !!n.yours, deps: [...n.deps] }));
  m.comps = M.graph.comps.map((c) => ({ root: c.root.id, tasks: ids(c.tasks), nodes: c.nodes.map((n) => n.id).sort(), live: !!c.live, last: c.last, folded: !!c.folded }));
  m.folded = m.comps.filter((c) => c.folded).map((c) => c.root);
  m.taskComp = {}; m.compTasks = {};
  m.comps.forEach((c, i) => { m.compTasks[c.root] = c.tasks; for (const t of c.tasks) m.taskComp[t] = i; });
  m.sigs = Object.fromEntries(M.graph.comps.filter((c) => !c.folded).map((c) => [c.root.id, hash(JSON.stringify(M.nodesOf(c), r2))]));
  m.positions = sortMap(M.positions, (p) => JSON.stringify(p, r2));
  m.routes = sortMap(M.routes, ({ P, W, sheet, gaps, colour, dashed }) => hash(JSON.stringify({ P, W, sheet, gaps, colour, dashed }, r2)));
  s.shown = sortMap(M.shown, (p) => JSON.stringify(p, r2));
  s.nodes = sortMap(D.nodeEls, (a) => ({ cls: a.className, text: a.textContent, transform: a.style.transform, width: a.style.width, st: a.style.getPropertyValue("--st") }));
  if (!D.sessions || !D.handles) throw new Error("draw.js exports no sessions and handles to read the blobs from");
  s.blobs = Object.fromEntries([...D.handles.keys()].sort().map((id) => { const b = D.sessions.get(M.graph.nodes.get(id)?.t?.id); return [id, b ? [b.state, b.letter, b.hollow, b.pips].join(" ") : "no session"]; }));
  const P = document.querySelector("#panel");
  s.panel = P.hidden ? null : [...P.querySelectorAll("*")].filter((e) => !e.closest("[hidden]")).map((e) => [e.tagName.toLowerCase(), e.className?.baseVal ?? e.className, e.title, e.style.width, e.children.length ? "" : e.textContent].join(" | "));
  s.strays = [...document.querySelectorAll("#nodes > *")].filter((e) => ![...D.nodeEls.values()].includes(e)).length;
  // Each path: the masks over it, by kind (their ids are only names), where
  // its groups move it, and its own attributes.
  const over = (p) => { const m = [], at = []; for (let e = p.parentElement; e && e.id !== "edges"; e = e.parentElement) { const k = e.getAttribute("mask"), t = e.getAttribute("transform"); if (k) m.push(k.replace(/^url\\(#(dashes|sheet)\\d+/, "$1")); if (t && t !== "translate(0 0)") at.push(t); } return [m.join(","), at.join(",")]; };
  s.edges = lit().map((p) => [...over(p), ...[...p.attributes].filter((a) => a.name !== "d").map((a) => a.name + "=" + a.value).sort(), hash(p.getAttribute("d").split(/(?=M)/).sort().join(""))].join(" "));
  // The canvas's marks as it was last given them (pageOn keeps a copy):
  // each one's place and what it shows, in any order; a ring drawn with no
  // alpha is no ring.
  const given = window.__marks;
  if (given) s.canvas = Array.from({ length: given.n }, (_, i) => Array.from(given.m.subarray(i * given.MARK, (i + 1) * given.MARK), (x) => Math.round(x * 100) / 100)).map((k) => (k[11] ? k : [...k.slice(0, 3), 0, ...k.slice(4, 8), 0, 0, 0, 0, 0, ...k.slice(13)]).join(" ")).sort();
  if (cam) { Object.assign(C.cam, cam); D.placeMarks(); }
  s.marks = [...document.querySelectorAll("#marks > *")].map((e) => [e.className, e.textContent, e.style.cssText].join(" | ")).sort();
  s.title = document.title;
  s.bottom = document.querySelector("#bottom").textContent;
  s.empty = document.querySelector("#empty").hidden;
  out.as_of = v.as_of;
  out.cam = { ...C.cam };
  return out;
}`;
const read = (tab, cam = null, detail = null) => evaluate(tab.S, `(${READ})(${JSON.stringify(cam)}, ${JSON.stringify(detail)})`);

// Every difference between a and b, as paths, up to `limit`.
function differences(a, b, at = "", out = [], limit = 5) {
  if (out.length >= limit) return out;
  if (a !== null && b !== null && typeof a === "object" && typeof b === "object") {
    for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) differences(a[k], b[k], `${at}${Array.isArray(a) ? `[${k}]` : `.${k}`}`, out, limit);
  } else if (a !== b) out.push(`${at}: ${short(a)} patched, ${short(b)} fresh`);
  return out;
}
const short = (x) => { const s = JSON.stringify(x) ?? "absent"; return s.length > 120 ? s.slice(0, 117) + "..." : s; };
// The differences between a patched and a fresh page's readings, the
// model first; a differing row named field by field.
async function compare(patched, fresh) {
  const a = await read(patched), b = await read(fresh, a.cam);
  const { cam: _a, ...ra } = a, { cam: _b, ...rb } = b;
  // Up to three differences in each part, so one part's cannot hide another's.
  const ds = [];
  for (const side of ["model", "visible"]) for (const k of new Set([...Object.keys(ra[side]), ...Object.keys(rb[side])])) ds.push(...differences(ra[side][k], rb[side][k], `.${side}.${k}`, [], 3));
  ds.push(...differences(ra.as_of, rb.as_of, ".as_of"));
  const row = ds.map((d) => d.match(/^\.model\.rows\.([^:]+:?[^:]*?): /)?.[1]).find(Boolean);
  if (row) ds.unshift(...differences(await read(patched, null, { row }), await read(fresh, null, { row }), `.rows["${row}"]`, [], 3));
  // A path whose every coordinate is within a quarter pixel of the other
  // page's draws the same: a glide ends a float's rounding away from where
  // it was going, and the path's numbers are rounded to a tenth.
  const out = [];
  // The canvas's marks as those on one page alone.
  if (ds.some((d) => d.startsWith(".visible.canvas"))) {
    const left = new Map();
    for (const k of ra.visible.canvas ?? []) left.set(k, (left.get(k) ?? 0) + 1);
    const fresh = [];
    for (const k of rb.visible.canvas ?? []) if (left.get(k)) left.set(k, left.get(k) - 1); else fresh.push(k);
    const patched = [...left].flatMap(([k, n]) => Array(n).fill(k));
    out.push(`.visible.canvas: ${patched.length} marks on the patched page alone, ${fresh.length} on the fresh one: [${patched.slice(0, 2).join("; ")}] patched, [${fresh.slice(0, 2).join("; ")}] fresh`);
  }
  for (const d of ds) {
    if (d.startsWith(".visible.canvas")) continue;
    const edge = d.match(/^\.visible\.edges\[(\d+)\]/)?.[1];
    if (edge === undefined) { out.push(d); continue; }
    const pa = await read(patched, null, { edge: +edge }), pb = await read(fresh, null, { edge: +edge });
    const nums = (ps) => (ps ?? []).map((p) => p.match(/-?[\d.]+(e-?\d+)?/g).map(Number));
    const a = nums(pa), b = nums(pb);
    const far = a.length !== b.length ? `${a.length} pieces patched, ${b.length} fresh` : a.map((x, i) => (x.length !== b[i].length || x.some((v, j) => Math.abs(v - b[i][j]) > 0.25) ? `piece ${pa[i].slice(0, 60)}... patched, ${pb[i].slice(0, 60)}... fresh` : null)).find(Boolean);
    if (far) out.push(`.visible.edges[${edge}] (${d.split(": ")[1].split(" ").slice(0, -1).join(" ")}): ${far}`);
  }
  return out;
}

const all = streams.map((s) => ({ recorded, synthetic }[s] ?? (() => { throw new Error(`--streams: no stream ${s}`); }))());
for (const s of all) console.log(`stream ${s.name}: ${s.steps.length} Steps (${[...Map.groupBy(s.steps, (x) => x.cls)].map(([k, v]) => `${v.length} ${k}`).join(", ")})`);
const ITS = await launch(here);
const run = (cmd) => execFileSync("node", ["dev/drive.mjs", ...cmd, "--brain", brainName], { cwd: repo, encoding: "utf8" });
console.log(`brain: ${run(["up"]).split("\n")[0]}`);
const HOME = `http://127.0.0.1:${fs.readFileSync(path.join(repo, ".drive.ignore", brainName, "port"), "utf8").trim()}`;
const source = await (await fetch(`${HOME}/wiring`)).json();
console.log(`page from ${repo} (${execFileSync("git", ["-C", repo, "rev-parse", "--short", "HEAD"], { encoding: "utf8" }).trim()}${execFileSync("git", ["-C", repo, "status", "--porcelain", "crates/face-web/src/page"], { encoding: "utf8" }).trim() ? "+dirty" : ""}, build ${source.build}); phone profile, ${motion ? "motion for the cost" : "reduced motion"}; load ${load()}`);

// A page in a context of its own, opened on `msg` (a View) at `clock`; one
// not `moving` keeps a copy of the marks it gives the canvas, for `read`.
async function pageOn(msg, clock, moving = false) {
  const { browserContextId } = await ITS.send("Target.createBrowserContext", { disposeOnDetach: true });
  const tab = await tabIn(ITS, browserContextId, PHONE, init(clock));
  tab.context = browserContextId;
  await tab.S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: moving ? "no-preference" : "reduce" }] });
  await tab.S("Page.navigate", { url: `${HOME}/` });
  for (let i = 0; ; i++) {
    if (await evaluate(tab.S, `!!window.__links && __links.at(-1)?.readyState === 1`).catch(() => false)) break;
    if (i > 600) throw new Error("the page did not open its link in a minute");
    await wait(100);
  }
  if (!moving) await hookMarks(tab);
  await feed(tab, msg, clock, "open");
  return tab;
}
// A copy of the marks the page gives the canvas from now on, for `read`, and
// of those it gave before (a map drawn from what the page kept).
const hookMarks = (tab) => evaluate(tab.S, `(async () => {
  const B = document.documentElement.innerHTML.match(/\\/page\\/([0-9a-f]+)\\//)[1];
  const D = await import("/page/" + B + "/draw.js"), { MARK } = await import("/page/" + B + "/blobs.js");
  if (!D.blobs) throw new Error("the page has no canvas to read the marks from");
  const give = D.blobs.marks.bind(D.blobs);
  D.blobs.marks = (m, n) => { window.__marks = { m: m.slice(0, n * MARK), n, MARK }; give(m, n); };
  if (D.nodeEls.size) D.drawNodes();
})()`);
// `drain`: until the map is drawn from it, however long its layout takes;
// a traced Step leaves that to the second after it, which is measured.
async function feed(tab, msg, clock, label, drain = true) {
  await evaluate(tab.S, `__clock(${clock}); __feed(${JSON.stringify(msg)}, ${JSON.stringify(label)}).then(() => __settle(${drain}))`);
  if (tab.errors.length) throw new Error(`the page failed at ${label}: ${tab.errors.join("; ")}`);
}
// The card for task `id` opened, as Max's click on its node opens it.
async function openCard(tab, id) {
  const got = await evaluate(tab.S, `(async () => {
    const B = document.documentElement.innerHTML.match(/\\/page\\/([0-9a-f]+)\\//)[1];
    const K = await import("/page/" + B + "/card.js");
    location.hash = "#" + ${JSON.stringify(id)};
    for (let i = 0; i < 100 && K.openId !== ${JSON.stringify(id)}; i++) { await new Promise((r) => setTimeout(r, 50)); await K.moving; }
    await K.moving;
    await __settle(true);
    return K.openId;
  })()`);
  if (got !== id) throw new Error(`the card for ${id} did not open: ${got} is open`);
  if (tab.errors.length) throw new Error(`the page failed opening ${id}'s card: ${tab.errors.join("; ")}`);
}
// Whether the card's panel hid while `act` ran, however briefly.
async function hidPanel(tab, act) {
  await evaluate(tab.S, `(() => { const p = document.querySelector("#panel"); window.__hid = false;
    window.__watch = new MutationObserver((rs) => { if (rs.some((r) => r.oldValue === null)) __hid = true; });
    __watch.observe(p, { attributes: true, attributeFilter: ["hidden"], attributeOldValue: true }); })()`);
  await act();
  return evaluate(tab.S, `(() => { __watch.takeRecords().some((r) => r.oldValue === null) && (__hid = true); __watch.disconnect(); return __hid; })()`);
}
// The card open after a stream's first `upto` Steps, or null.
const openAfter = (stream, upto) => { const s = stream.steps.slice(0, upto).findLast((s) => s.open || s.opens); return s ? s.open ?? s.opens : null; };
async function close(tab) { await ITS.send("Target.closeTarget", { targetId: tab.targetId }); await ITS.send("Target.disposeBrowserContext", { browserContextId: tab.context }).catch(() => {}); }

// ─── Compare ───────────────────────────────────────────────────────────────
// Feed `stream` to a page, skipping Step `skip`, comparing at each checkpoint
// (or only at `skip`'s). After a difference the fresh page goes on as the
// patched one, so each later difference is one of its own. Returns the
// first checkpoint's differences, or null.
async function compareStream(stream, { skip = -1, quiet = false } = {}) {
  let patched = await pageOn(stream.open.msg, stream.open.clock), first = null;
  const checks = [];
  try {
    for (const [i, s] of stream.steps.entries()) {
      const act = () => (s.open ? openCard(patched, s.open) : feed(patched, s.msg, s.clock, s.desc));
      if (i !== skip && !s.keepsCard) await act();
      else if (i !== skip && await hidPanel(patched, act)) failed(`${stream.name} step ${i + 1} (${s.desc}): the card closed on the way`);
      if (skip >= 0 ? i !== skip : !s.check) continue;
      const fresh = await pageOn(viewAfter(stream, i + 1), s.clock);
      if (openAfter(stream, i + 1)) await openCard(fresh, openAfter(stream, i + 1));
      const ds = await compare(patched, fresh);
      const wrong = s.expect && skip < 0 ? s.expect(await read(fresh)) : null;
      if (wrong) failed(`${stream.name} step ${i + 1} (${s.desc}) did not do what it says: ${wrong}`);
      checks.push(!ds.length);
      if (!ds.length) {
        await close(fresh);
        if (!quiet) console.log(`  ${stream.name} step ${i + 1} (${s.cls}, ${s.desc}): patched equals fresh`);
        continue;
      }
      first ??= { at: i, ds };
      if (quiet) { await close(fresh); break; }
      failed(`${stream.name} step ${i + 1} (${s.cls}, ${s.desc}): patched differs from fresh:\n      ${ds.slice(0, 6).join("\n      ")}`);
      await close(patched);
      patched = fresh;
    }
  } finally { await close(patched); }
  if (!quiet) console.log(`  ${stream.name}: patched equals fresh at ${checks.filter(Boolean).length} of ${checks.length} checkpoints (load ${load()})`);
  return first;
}

// ─── Open ──────────────────────────────────────────────────────────────────
// A page opened in `context` at `clock` (a new tab there), traced until it
// has drawn `msg` (a View, fed once its link opens) and settled: when the map
// was first drawn after the navigation began, and the longest main-thread
// task in that time.
async function openIn(context, msg, clock, label) {
  let tab;
  const { events } = await traced(ITS, async () => {
    tab = await tabIn(ITS, context, PHONE, init(clock));
    tab.context = context;
    await tab.S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
    await tab.S("Page.navigate", { url: `${HOME}/` });
    for (let i = 0; !(await evaluate(tab.S, `!!window.__links && __links.at(-1)?.readyState === 1`).catch(() => false)); i++) {
      if (i > 600) throw new Error("the page did not open its link in a minute");
      await wait(20);
    }
    await hookMarks(tab);
    await feed(tab, msg, clock, "open");
    await evaluate(tab.S, `console.timeStamp("opened")`);
  }, TRACE ? ["disabled-by-default-devtools.timeline.stack", "disabled-by-default-v8.cpu_profiler"] : []);
  if (TRACE) fs.writeFileSync(path.join(TRACE, `open ${label}.json`), JSON.stringify({ traceEvents: events }));
  const { all, tops } = mainThread(events);
  const end = all.find((e) => e.name === "TimeStamp" && e.args?.data?.message === "opened")?.ts;
  if (end === undefined) throw new Error("no opened stamp in the open's trace");
  const within = tops.filter((t) => t.end <= end);
  const longest = within.reduce((a, t) => (t.cpu > a.cpu ? t : a));
  const what = [...new Set(events.filter((e) => e.ts >= longest.ts && e.ts < longest.end && e.tid === longest.e.tid && e.ph === "X" && e.dur > 8000 && e !== longest.e).map((e) => e.args?.data?.functionName || e.name))].slice(0, 4).join(", ");
  // The collector's time while rows reach JS each time: an incremental
  // mark finished there (it starts once the page and the wasm's memory
  // pass V8's first global limit) makes the stage tens of ms slower.
  const stamps = all.filter((e) => e.name === "TimeStamp" && e.args?.data?.message?.startsWith("tojs")).map((e) => [e.args.data.message, e.ts]);
  const gc = stamps.flatMap(([m, a], i) => m === "tojs" && stamps[i + 1]?.[0] === "tojs-end" ? [all.filter((e) => e.ph === "X" && /^(MajorGC|MinorGC|V8.GC_MC_INCREMENTAL)$/.test(e.name) && e.ts >= a && e.ts < stamps[i + 1][1]).reduce((t, e) => t + e.dur / 1000, 0)] : []);
  const stages = await evaluate(tab.S, "JSON.stringify({ ...Object.fromEntries(Object.entries(__stages).map(([k, v]) => [k, v.map((x) => x.ms)])), wasm: __stages.changed.map((x) => x.wasm) })").then(JSON.parse);
  stages.gc = gc;
  return { tab, map: await evaluate(tab.S, "window.__mapDrawn ?? null"), longest: longest.cpu, what, stages };
}
// What the page in `tab` kept on the device: each store as
// `db/store[/name]`, its entries, the bytes among them, and how long the
// store took to answer reading all of them.
const keptIn = (tab) => evaluate(tab.S, `(async () => {
  const asked = (r) => new Promise((ok, no) => { r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error); });
  const out = [];
  for (const { name } of await indexedDB.databases()) {
    if (name === "harness-tabs") continue;
    const d = await asked(indexedDB.open(name));
    for (const s of d.objectStoreNames) {
      const t = performance.now(), all = await asked(d.transaction(s).objectStore(s).getAll()), ms = performance.now() - t;
      for (const [k, xs] of Map.groupBy(all, (x) => x.name ?? "")) out.push([[name, s, k].filter(Boolean).join("/"), xs.length, xs.reduce((a, x) => a + (x.value?.byteLength ?? 0), 0), ms]);
    }
    d.close();
  }
  return out;
})()`);
async function opens(stream) {
  console.log(`open: cold, then warm, on ${stream.name} (load ${load()})`);
  const f = (x) => (x === null ? "never" : `${x.toFixed(0)} ms`);
  const { browserContextId: context } = await ITS.send("Target.createBrowserContext", { disposeOnDetach: true });
  const cold = await openIn(context, stream.open.msg, stream.open.clock, "cold");
  console.log(`  cold: map drawn ${f(cold.map)} after the navigation began; longest task ${f(cold.longest)} (${cold.what})`);
  // The hide, traced until every write it began has landed: the main
  // thread's CPU in that time is what keeping costs the page.
  const { events: hiding } = await traced(ITS, async () => {
    await evaluate(cold.tab.S, `(() => { Object.defineProperty(document, "hidden", { configurable: true, get: () => true });
      Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "hidden" });
      console.timeStamp("hide");
      document.dispatchEvent(new Event("visibilitychange", { bubbles: true })); })()`);
    for (let i = 0; i < 100 && (await evaluate(cold.tab.S, "__writing")) > 0; i++) await wait(50);
    await evaluate(cold.tab.S, `console.timeStamp("hidden")`);
  });
  const ht = mainThread(hiding), at = (m) => ht.all.find((e) => e.name === "TimeStamp" && e.args?.data?.message === m)?.ts;
  const hid = ht.tops.filter((t) => t.end >= at("hide") && t.ts <= at("hidden")).map((t) => t.cpu);
  const hideTask = ht.tops.find((t) => t.ts <= at("hide") && at("hide") <= t.end).cpu;
  // The rows are kept by a worker, whose writes the page's count misses.
  let kept = [];
  for (let i = 0; i < 100 && !(kept = await keptIn(cold.tab)).some(([k]) => k.endsWith("/rows")); i++) await wait(50);
  console.log(`  hidden: kept ${kept.length ? kept.map(([k, n, b]) => `${k} (${n} ${n === 1 ? "entry" : "entries"}${b ? `, ${(b / 1e6).toFixed(2)} MB of bytes` : ""})`).join(", ") : "nothing"}`);
  await ITS.send("Target.closeTarget", { targetId: cold.tab.targetId });
  const last = stream.steps.at(-1).clock, msg = viewAfter(stream, stream.steps.length);
  const warm = await openIn(context, msg, last, "warm");
  console.log(`  warm: map drawn ${f(warm.map)} after the navigation began; longest task ${f(warm.longest)} (${warm.what})`);
  const ms = (xs) => xs.map((x) => x.toFixed(0)).join(", ") || "none";
  for (const [name, o] of [["cold", cold], ["warm", warm]]) console.log(`  ${name} stages, ms: wasm open ${ms(o.stages.open)}; wasm reads a message ${ms(o.stages.down)}; rows to JS ${ms(o.stages.changed)} (of which the wasm ${ms(o.stages.wasm)}, the collector ${ms(o.stages.gc)})`);
  const sum = (xs) => xs.reduce((a, x) => a + x, 0);
  // What was kept, read again once the warm page has settled, so the
  // store's answer is not queued behind the open's own tasks.
  const stores = new Map((await keptIn(warm.tab)).map(([k, , , t]) => [k.split("/").slice(0, 2).join("/"), t])), read = stores.get("harness-kept/kept") ?? Infinity;
  console.log(`  read kept: in the open the store answered in ${ms(warm.stages.read)} (behind the open's tasks); read again settled: ${[...stores].map(([k, t]) => `${k} ${t.toFixed(0)} ms`).join(", ")}`);
  console.log(`  hide: its task ${hideTask.toFixed(0)} ms CPU; the main thread's ${hid.length} tasks until the writes it began landed (the page's frames among them) ${sum(hid).toFixed(0)} ms`);
  const hide = hideTask;
  // The warm open's first rows: the kept ones, read as the tab opens and
  // handed to the page before its link brings anything.
  const [wasm, toJs] = [warm.stages.open[0] ?? Infinity, warm.stages.changed[0] ?? Infinity];
  for (const [key, got, ms] of [["open-map", warm.map ?? Infinity, budgets["open-map"] ?? 300], ["open-longest", warm.longest, budgets["open-longest"] ?? 100],
    ["open-wasm", wasm, budgets["open-wasm"] ?? 70], ["open-tojs", toJs, budgets["open-tojs"] ?? 64],
    ["open-read", read, budgets["open-read"] ?? 50], ["hide-write", hide, budgets["hide-write"] ?? 20]]) {
    if (got > ms) failed(`budget ${key}=${ms}: the warm open's ${f(got)}`);
    else console.log(`  budget ${key}=${ms}: the warm open's ${f(got)}, within`);
  }
  const fresh = await pageOn(msg, last);
  const ds = await compare(warm.tab, fresh);
  if (ds.length) failed(`the warm open, settled, differs from a page opened fresh on its rows:\n      ${ds.slice(0, 6).join("\n      ")}`);
  else console.log("  the warm open, settled, equals a page opened fresh on its rows");
  await close(fresh);
  await close(warm.tab);
}

// ─── Hidden and closed at once ─────────────────────────────────────────────
async function closed(stream) {
  console.log(`close: opened on ${stream.name}, hidden and closed at once (load ${load()})`);
  const { browserContextId: context } = await ITS.send("Target.createBrowserContext", { disposeOnDetach: true });
  const cold = await openIn(context, stream.open.msg, stream.open.clock, "close");
  await evaluate(cold.tab.S, `(() => { Object.defineProperty(document, "hidden", { configurable: true, get: () => true });
    Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "hidden" });
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true })); })()`);
  await ITS.send("Target.closeTarget", { targetId: cold.tab.targetId });
  const tab = await tabIn(ITS, context, PHONE, init(stream.open.clock));
  tab.context = context;
  await tab.S("Page.navigate", { url: `${HOME}/` });
  let kept = [];
  for (let i = 0; i < 40 && !(kept = await keptIn(tab).catch(() => [])).some(([k]) => k.endsWith("/rows")); i++) await wait(50);
  const rows = kept.find(([k]) => k.endsWith("/rows"));
  if (rows) console.log(`  the next page found the rows kept: ${(rows[2] / 1e6).toFixed(2)} MB`);
  else failed(`the page hidden and closed at once kept no rows (the next page found ${kept.map(([k]) => k).join(", ") || "nothing"})`);
  await close(tab);
}

// ─── Cost ──────────────────────────────────────────────────────────────────
async function costStream(stream) {
  let tab;
  const { events } = await traced(ITS, async () => {
    tab = await pageOn(stream.open.msg, stream.open.clock, motion);
    await wait(1500);
    await evaluate(tab.S, `console.timeStamp("deltas idle")`);
    await wait(3000);
    for (const [i, s] of stream.steps.entries()) {
      if (s.open) { await evaluate(tab.S, `console.timeStamp("deltas step ${i}")`); await openCard(tab, s.open); }
      else await feed(tab, s.msg, s.clock, `deltas step ${i}`, false);
      await wait(1000);
    }
  });
  await close(tab);
  const { all, xs, tops } = mainThread(events);
  // A task's animation frame callbacks' CPU, or null for a task that ran none.
  const fires = xs.filter((e) => e.name === "FireAnimationFrame");
  const script = (t) => { const fs = fires.filter((e) => e.ts >= t.ts && e.ts < t.end); return fs.length ? fs.reduce((a, e) => a + (e.tdur ?? e.dur) / 1000, 0) : null; };
  const stamps = all.filter((e) => e.name === "TimeStamp" && /^deltas step \d+$/.test(e.args?.data?.message ?? "")).map((e) => ({ i: +e.args.data.message.split(" ")[2], ts: e.ts }));
  if (stamps.length !== stream.steps.length) throw new Error(`${stream.name}: the trace holds ${stamps.length} of ${stream.steps.length} Steps' stamps`);
  // What the page costs with nothing arriving (its frames: the blobs move),
  // per µs, taken off each Step's second after it.
  const idleAt = all.find((e) => e.name === "TimeStamp" && e.args?.data?.message === "deltas idle")?.ts;
  if (idleAt === undefined) throw new Error(`${stream.name}: no idle stamp in the trace`);
  const idle = tops.filter((t) => t.ts >= idleAt && t.end < stamps[0].ts).reduce((a, t) => a + t.cpu, 0) / (stamps[0].ts - idleAt);
  console.log(`  ${stream.name}: the page idle costs ${(idle * 1e6).toFixed(0)} ms CPU a second (load ${load()})`);
  const openAt = all.find((e) => e.name === "TimeStamp" && e.args?.data?.message === "open")?.ts;
  if (openAt === undefined) throw new Error(`${stream.name}: no open stamp in the trace`);
  const opened = tops.find((t) => t.ts <= openAt && openAt <= t.end), opening = tops.filter((t) => t.ts >= opened.ts && t.end < idleAt);
  const open = { cls: "load", task: opened.cpu, total: opening.reduce((a, t) => a + t.cpu, 0), longest: Math.max(...opening.map((t) => t.cpu)), layouts: 0, bytes: stream.open.msg.length, frames: [] };
  return [open, ...stamps.map(({ i, ts }, j) => {
    const end = Math.min(ts + 1e6, stamps[j + 1]?.ts ?? Infinity);
    const task = tops.find((t) => t.ts <= ts && ts <= t.end);
    if (!task) throw new Error(`${stream.name}: no task holds Step ${i + 1}'s stamp`);
    const after = tops.filter((t) => t.ts >= task.ts && t.ts < end);
    const frames = after.filter((t) => t !== task && t.ts < task.end + 6e5).map((t) => ({ t, script: script(t) })).filter((f) => f.script !== null);
    return { cls: stream.steps[i].cls, task: task.cpu, total: Math.max(task.cpu, after.reduce((a, t) => a + t.cpu, 0) - idle * (end - task.ts)), longest: Math.max(...after.map((t) => t.cpu)),
      layouts: xs.filter((e) => e.name === "Layout" && e.ts >= task.ts && e.ts < task.end).length, bytes: stream.steps[i].msg?.length ?? 0,
      frames: frames.map((f) => ({ script: f.script, cpu: f.t.cpu })) };
  })];
}
function printCost(rows) {
  const f = (x) => x.toFixed(x < 10 ? 1 : 0);
  const by = Map.groupBy(rows, (r) => r.cls);
  console.log(`cost per Step class, main-thread CPU ms (load ${load()}): the message's task p50/p95/max; with the second after it, less the page's idle cost, p50/p95/max; longest task; forced layouts in the message's task`);
  for (const [cls, rs] of by) {
    const t = rs.map((r) => r.task), w = rs.map((r) => r.total);
    console.log(`  ${cls.padEnd(19)} ${String(rs.length).padStart(3)} Steps (${f(rs.reduce((a, r) => a + r.bytes, 0) / rs.length / 1e3)} kB each): task ${spread(t, f)}; with after ${spread(w, f)}; longest ${f(Math.max(...rs.map((r) => r.longest)))}; layouts ${rs.reduce((a, r) => a + r.layouts, 0)}`);
  }
  if (motion) {
    console.log("frames in the 600 ms after each Step, with motion, main-thread CPU ms per frame: script p50/p95/max; whole frame p50/p95/max");
    for (const [cls, rs] of by) {
      const fr = rs.flatMap((r) => r.frames);
      console.log(`  ${cls.padEnd(19)} ${String(fr.length).padStart(4)} frames: script ${spread(fr.map((x) => x.script), f)}; whole ${spread(fr.map((x) => x.cpu), f)}`);
    }
  }
  for (const [key, ms] of Object.entries(budgets)) {
    if (key.startsWith("open-")) continue;
    const [kind, cls] = key.includes(":") ? key.split(":") : ["total", key], rs = by.get(cls);
    if (!["total", "frame", "longest"].includes(kind)) { failed(`budget ${key}: no measure ${kind}`); continue; }
    if (!rs) { failed(`budget ${key}: no Step of that class ran`); continue; }
    if (kind === "frame" && !motion) { failed(`budget ${key}: frames are measured only with --motion`); continue; }
    const xs = kind === "frame" ? rs.flatMap((r) => r.frames.map((x) => x.script)) : rs.map((r) => r[kind]);
    if (!xs.length) { failed(`budget ${key}: no frame ran after a Step of that class`); continue; }
    const p95 = quantile(xs, 0.95);
    if (p95 > ms) failed(`budget ${key}=${ms}: p95 ${f(p95)} ms`);
    else console.log(`  budget ${key}=${ms}: p95 ${f(p95)} ms, within`);
  }
}

// ─── A new page build ──────────────────────────────────────────────────────
// Max opens the app, leaves it, and a relaunch changes the page's files
// before he opens it again. The page links to the demo's brain itself, as
// it does to the home brain: a cold open, hidden (it keeps its rows), then a
// page file added under the brain's page directory, so the build changes,
// and a warm open in the same browser context. The warm open's link must
// bring a small Step, not every row: the rows an older build kept still
// make what the tab says it holds. Once that Step is in, the warm page must
// show the nodes the cold one did.
const FIRST = `(() => {
  const W = WebSocket;
  window.__first = null;
  window.__writing = 0;
  const X = IDBDatabase.prototype.transaction;
  IDBDatabase.prototype.transaction = function (...a) {
    const tx = X.apply(this, a);
    if (a[1] === "readwrite") { window.__writing++; const end = () => window.__writing--; tx.addEventListener("complete", end); tx.addEventListener("abort", end); }
    return tx;
  };
  window.WebSocket = class extends W {
    constructor(...a) { super(...a); if (String(a[0]).includes("/link?")) this.addEventListener("message", (m) => { if (m.data && window.__first === null) window.__first = m.data; }); }
  };
})()`;
async function rebuilt() {
  for (let i = 0; i < 3; i++) run(["chat", "engineer", repo, `A task for the new build's open, number ${i + 1}`]);
  console.log(`rebuild: cold, then warm on a new page build (load ${load()})`);
  const { browserContextId: context } = await ITS.send("Target.createBrowserContext", { disposeOnDetach: true });
  const openOn = async () => {
    const tab = await tabIn(ITS, context, PHONE, FIRST);
    await tab.S("Page.navigate", { url: `${HOME}/` });
    for (let i = 0; !(await evaluate(tab.S, `window.__first !== null && !!document.getElementById("nodes")?.firstChild`).catch(() => false)); i++) {
      if (i > 600) throw new Error("the page drew no map from its link in a minute");
      await wait(50);
    }
    await wait(500);
    const [first, nodes, build] = await evaluate(tab.S, `JSON.stringify([__first, document.getElementById("nodes").childElementCount, document.documentElement.innerHTML.match(/\\/page\\/([0-9a-f]+)\\//)[1]])`).then(JSON.parse);
    const down = JSON.parse(first), rows = down.View ? Object.keys(down.View.rows).length : down.Step.set.length;
    if (tab.errors.length) throw new Error(`the page failed: ${tab.errors.join("; ")}`);
    return { tab, kind: down.View ? "View" : "Step", rows, bytes: Buffer.byteLength(first), nodes, build };
  };
  const cold = await openOn();
  console.log(`  cold (build ${cold.build}): its link brought a ${cold.kind} of ${cold.rows} rows, ${kb(cold.bytes)}; ${cold.nodes} nodes`);
  await evaluate(cold.tab.S, `(() => { Object.defineProperty(document, "hidden", { configurable: true, get: () => true });
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true })); })()`);
  for (let i = 0; i < 100 && ((await evaluate(cold.tab.S, "__writing")) > 0 || !(await keptIn(cold.tab)).some(([k]) => k.endsWith("/rows"))); i++) await wait(50);
  await ITS.send("Target.closeTarget", { targetId: cold.tab.targetId });
  const added = path.join(repo, "crates/face-web/src/page/rebuilt.ignore.js");
  fs.writeFileSync(added, `// Added by demos/app-perf/deltas.mjs --only rebuild, to change the page's build.\n`);
  try {
    const warm = await openOn();
    console.log(`  warm (build ${warm.build}): its link brought a ${warm.kind} of ${warm.rows} rows, ${kb(warm.bytes)}; ${warm.nodes} nodes`);
    if (warm.build === cold.build) failed("the page file added did not change the build");
    if (warm.rows >= cold.rows) failed(`the warm open on a new build was sent every row (${warm.rows} of ${cold.rows}): it did not say it holds the rows kept`);
    else console.log(`  the warm open on a new build was sent ${warm.rows} of ${cold.rows} rows`);
    if (warm.nodes !== cold.nodes) failed(`the warm open shows ${warm.nodes} nodes, the cold one ${cold.nodes}`);
    await ITS.send("Target.closeTarget", { targetId: warm.tab.targetId });
  } finally {
    fs.rmSync(added);
  }
}

// ─── The run ───────────────────────────────────────────────────────────────
try {
  if (only === null || only === "rebuild") await rebuilt();
  if (only === null || only === "open") await opens(all[0]);
  if (only === null || only === "close") await closed(all[0]);
  if (only === null || only === "compare") {
    console.log("compare: patched against fresh");
    for (const s of all) await compareStream(s);
    const syn = all.find((s) => s.name === "synthetic");
    if (syn) for (const [kind, want] of [["row", /^\.rows\["task:|^\.model\.rows\.task:/], ["nodes", /^\.visible\.nodes\./]]) {
      const i = syn.steps.findIndex((s) => s.drop === kind);
      const r = await compareStream(syn, { skip: i, quiet: true });
      const hit = r?.ds.find((d) => want.test(d));
      if (hit) console.log(`  self-test: step ${i + 1} (${syn.steps[i].desc}) dropped: reported ${hit}`);
      else failed(`self-test: step ${i + 1} (${syn.steps[i].desc}) dropped, and the compare did not report ${kind === "row" ? "its row" : "the node elements"}${r ? `: it reported ${r.ds[0]}` : ""}`);
    }
  }
  if (only === null || only === "cost") {
    const rows = [];
    for (const s of all) rows.push(...await costStream(s));
    printCost(rows);
  }
} finally {
  ITS.close();
  if (!args.includes("--keep")) run(["down"]);
}
console.log(failures.length ? `${failures.length} failed` : "all passed");
process.exit(failures.length ? 1 : 0);
