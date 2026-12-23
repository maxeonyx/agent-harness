#!/usr/bin/env node
// Whether a page patched by each Step equals one opened fresh on the same
// rows, what a page keeps for its next open, and what the Steps weigh.
//
//   node demos/app-perf/deltas.mjs [--only compare|close|rebuild|steps] [--record SECS]
//
// All four, or the one --only names. The rows are the home brain's: what it
// sent a tab that shows the map, its messages as text, in steps.ignore.jsonl
// here, and every row, finished work unfolded, in view.ignore.json (for the
// pages compared, which are sent it all), recorded first (for SECS, or 60 s)
// with --record or when there is no such file, from $HOME_BRAIN or
// http://127.0.0.1:4320. Recording sends nothing, so the brain stores nothing
// of it. The page's files come from a brain of the demo's own.
//
// Compare: the page's `/link` is a replay socket, its clock the demo's. It is
// fed the View of five of the recorded families and then Steps made from it,
// one kind of change each (`episodes`). After each, a second page opens on the
// rows the demo itself accumulated, and both are read through the page's own
// modules: the model (rows, graph, places, routes) and what is on the screen
// (`READ`). A Step also checks that it did what it says, and two of them that
// the compare tells the page before the Step from the fresh one after it, so
// neither can pass by changing nothing. It takes about 3 minutes.
//
// It can't tell that the picture is right, as both pages derive it alike, nor
// what a blob's canvas draws, only what it was given. The card's log is empty.
//
// Close: a page hidden and at once closed, the way Max leaves one. The next
// page in that browser must find the rows it kept.
//
// Rebuild: a page linked to the demo's brain, hidden, and opened again once
// the page's build has changed. Its link must bring fewer rows than the first
// one's did, and it must show the same nodes. A stored build's page
// can't change, so it needs this clone's own (no HARNESS_BUILD).
//
// Steps (no page or brain): the bytes, in UTF-8 before they are deflated, of the
// recording's first rows and Steps, of the task rows' heaviest fields, and of the
// Steps on the hot task, the one set most often. Which is hot is the
// recording's luck, so each live task's rows are weighed too, a Step on it
// setting them whole. It fails over 1 MB for the first rows and 10 kB for a hot
// Step, the larger of the two p95s.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { evaluate, kb, launch, PHONE, PLAIN, quantile, spread, tabIn, until, wait } from "./chromium.mjs";

const here = path.dirname(new URL(import.meta.url).pathname), repo = path.join(here, "../..");
const args = process.argv.slice(2);
const opt = (name) => { const i = args.indexOf(name); return i < 0 ? null : args[i + 1]; };
const only = opt("--only");
if (only && !["compare", "close", "rebuild", "steps"].includes(only)) throw new Error(`--only ${only}: want compare, close, rebuild or steps`);
const stepsFile = path.join(here, "steps.ignore.jsonl"), viewFile = path.join(here, "view.ignore.json");
let failures = 0;
const failed = (what) => { failures++; console.log(`  FAIL ${what}`); };

// ─── The recording ─────────────────────────────────────────────────────────
if (opt("--record") || !fs.existsSync(stepsFile) || !fs.existsSync(viewFile)) await record(+(opt("--record") ?? 60));
async function record(secs) {
  const home = process.env.HOME_BRAIN ?? "http://127.0.0.1:4320";
  const id = [...crypto.getRandomValues(new Uint8Array(8))].map((b) => b.toString(16).padStart(2, "0")).join("");
  const lines = [];
  const ws = new WebSocket(`${home.replace(/^http/, "ws")}/link?replica=${id}&focus&folds&trail`);
  ws.onopen = () => ws.send(JSON.stringify({ Want: { n: 1, want: { focus: { visible: true, task: null, unfolded: [] }, held: [] } } }));
  ws.onmessage = (m) => { if (m.data) lines.push(JSON.stringify({ t: Date.now(), m: String(m.data) })); };
  ws.onerror = (e) => { throw new Error(`recording from ${home}: ${e.message}`); };
  await wait(secs * 1000);
  ws.close();
  if (!lines.length || !JSON.parse(lines[0]).m.startsWith('{"Step"')) throw new Error(`recording from ${home}: no rows in ${secs} s`);
  fs.writeFileSync(stepsFile, lines.join("\n") + "\n");
  fs.writeFileSync(viewFile, await (await fetch(`${home}/view`)).text());
  console.log(`recorded ${lines.length} messages from ${home} in ${secs} s to ${stepsFile}`);
}

// Each message, `{ t, m }`: the first is a Step that sets every row.
const recording = fs.readFileSync(stepsFile, "utf8").trim().split("\n").map((l) => JSON.parse(l));

function weigh() {
  const lines = recording.map((l) => l.m);
  const bytes = (x) => Buffer.byteLength(typeof x === "string" ? x : JSON.stringify(x));
  const span = (recording.at(-1).t - recording[0].t) / 1000;
  const view = lines[0], rows = Object.fromEntries(JSON.parse(view).Step.set);
  const fields = new Map();
  for (const r of Object.values(rows)) if (r.Task) for (const [k, v] of Object.entries(r.Task)) fields.set(k, (fields.get(k) ?? 0) + bytes(v));
  console.log(`recorded ${lines.length} messages over ${span.toFixed(0)} s in ${path.basename(stepsFile)}`);
  console.log(`  first rows: ${kb(bytes(view))}, ${Object.keys(rows).length} rows (${Object.values(rows).filter((r) => r.Task).length} tasks); task rows' heaviest fields: ${[...fields].sort((a, b) => b[1] - a[1]).slice(0, 6).map(([k, b]) => `${k} ${kb(b)}`).join(", ")}`);
  const steps = lines.slice(1).filter((m) => m.startsWith('{"Step"')).map((m) => ({ bytes: bytes(m), keys: JSON.parse(m).Step.set.map(([k]) => k) }));
  console.log(`  Steps: ${steps.length}, p50/p95/max ${spread(steps.map((s) => s.bytes), kb)}`);
  const sets = new Map();
  for (const s of steps) for (const k of s.keys) if (k.startsWith("task:")) sets.set(k, (sets.get(k) ?? 0) + 1);
  const [hot, n] = [...sets].sort((a, b) => b[1] - a[1])[0] ?? [];
  const hots = n >= 3 ? steps.filter((s) => s.keys.includes(hot)).map((s) => s.bytes) : [];
  console.log(hots.length ? `  the hot task ${hot.slice(5)}: ${n} Steps set its row, p50/p95/max ${spread(hots, kb)}` : "  no hot task: no task's row is set in 3 Steps");
  const pieces = lines.filter((m) => m.startsWith('{"Live"'));
  console.log(`  Live: ${pieces.length} pieces, ${kb(pieces.reduce((a, m) => a + bytes(m), 0))}`);
  const live = Object.entries(rows).filter(([, r]) => r.Task && r.Task.waiting?.kind !== "done").map(([k, r]) => {
    // Its trail's last run: where a leg or a call joins it.
    const runs = Object.entries(rows).filter(([j]) => j.startsWith(`trail:${k.slice(5)}/`)).sort(([a], [b]) => a.split("/")[1] - b.split("/")[1]);
    return { name: r.Task.name, bytes: bytes([k, r]) + (runs.length ? bytes(runs.at(-1)) : 0) };
  }).sort((a, b) => b.bytes - a.bytes);
  console.log(`  a Step on each of the ${live.length} live tasks sets its task row and its trail's last run: p50/p95/max ${spread(live.map((r) => r.bytes), kb)}; heaviest ${live.slice(0, 3).map((r) => `${r.name} ${kb(r.bytes)}`).join(", ")}`);
  const hotStep = Math.max(live.length ? quantile(live.map((r) => r.bytes), 0.95) : 0, hots.length ? quantile(hots, 0.95) : 0);
  for (const [what, v, bar] of [["the first rows", bytes(view), 1e6], ["a hot Step (p95, the larger of the live tasks' rows and the hot task's Steps)", hotStep, 10e3]]) {
    if (v > bar) failed(`${what} ${kb(v)}: budget ${kb(bar)}`); else console.log(`  ${what} ${kb(v)}: within ${kb(bar)}`);
  }
}

// ─── The episodes ──────────────────────────────────────────────────────────
// The View it opens on and its Steps, each `{ desc, clock, msg }`, or `open`
// for a card opened; some with `expect`, what is wrong with the fresh page if
// the Step did not do what it says.
function episodes() {
  const saved = JSON.parse(fs.readFileSync(viewFile, "utf8"));
  const [writer, seq0] = saved.as_of.split(".");
  let seq = +seq0;
  const cur = new Map(Object.entries(saved.rows));
  const tasks = [...cur.values()].filter((r) => r.Task).map((r) => r.Task);
  const byId = new Map(tasks.map((t) => [t.id, t]));
  let clock = Math.max(...tasks.map((t) => t.waiting?.since ?? 0)) + 60_000;
  const steps = [];
  // A task and its trail, from its rows, and those rows set again: the
  // trail in one run here, whose length is the brain's to choose.
  const runsOf = (id) => [...cur].filter(([k]) => k.startsWith(`trail:${id}/`)).sort(([a], [b]) => a.split("/")[1] - b.split("/")[1]).map(([, r]) => r.Trail);
  const task = (id) => structuredClone({ ...cur.get(`task:${id}`).Task, legs: runsOf(id).flatMap((r) => r.legs), leg: runsOf(id).find((r) => r.leg)?.leg ?? null, work: runsOf(id).flatMap((r) => r.work) });
  const put = ({ legs, leg, work, ...t }) => [[`task:${t.id}`, { Task: t }], ...(leg ? [[`trail:${t.id}/0`, { Trail: { legs, leg, work } }]] : [])];
  const step = (desc, set, gone = [], { advance = 1000, ...more } = {}) => {
    clock += advance;
    for (const k of gone) cur.delete(k);
    for (const [k, r] of set) cur.set(k, r);
    steps.push({ desc, clock, ...more, msg: JSON.stringify({ Step: { as_of: `${writer}.${++seq}`, standing: null, set, gone } }) });
  };
  let n = 0;
  const hex = () => (++n).toString(16).padStart(64, "0");
  const newId = () => `d0d0d0d0d0d0d0d0.${++n}.0`;
  // The families, roughly: tasks under one root by owner or from.
  const rootOf = (t) => { for (let i = 0; i < 100; i++) { const p = t.owner ?? t.from; if (!p || !byId.has(p)) return t.id; t = byId.get(p); } return t.id; };
  const groups = new Map();
  for (const t of tasks) (groups.get(rootOf(t)) ?? groups.set(rootOf(t), []).get(rootOf(t))).push(t);
  const bySize = [...groups.values()].sort((a, b) => a.length - b.length || (a[0].id < b[0].id ? -1 : 1));
  // The biggest that thirty pages can open on in the time an agent's run has.
  const biggest = bySize.findLast((ts) => ts.length <= 300), small = bySize.filter((ts) => ts.length <= 40 && ts !== biggest);
  const take = (what, ok) => { const i = small.findIndex(ok); if (i < 0) throw new Error(`the recording has no small family left with ${what}`); return small.splice(i, 1)[0]; };
  const done = (t) => t.waiting?.kind === "done", idle = (ts) => ts.every((t) => done(t) && !task(t.id).work.some((w) => w.running));
  const maxDone = (x, ts) => !x.owner && done(x) && !ts.some((y) => y.from === x.id && y.origin === "resume");
  const ts1 = take("two tasks", (ts) => ts.length >= 2), tsM = take("a finished chat of Max's", (ts) => ts.some((x) => maxDone(x, ts)));
  const ts2 = take("nothing running", idle), tsF = take("nothing running", idle);
  // One task at work in each of the four the episodes change, whichever the
  // recording found so.
  const wake = (ts) => { const t = ts.findLast((x) => runsOf(x.id).length); Object.assign(t, { waiting: { kind: "max", since: clock, calls: [] }, outcome: null }); return t.id; };
  const [S1, S2, F, B] = [ts1, ts2, tsF, biggest].map(wake);
  // The families it changes, and no other.
  const used = new Set([ts1, ts2, tsF, tsM, biggest].flat().map((t) => t.id));
  for (const k of cur.keys()) if (/^(task|trail|detail):/.test(k) && !used.has(k.slice(k.indexOf(":") + 1).split("/")[0])) cur.delete(k);
  // Each trail in one run, as `put` sets it.
  for (const id of used) { const t = task(id); for (const k of [...cur.keys()]) if (k.startsWith(`trail:${id}/`)) cur.delete(k); for (const [k, r] of put(t)) cur.set(k, r); }
  const open = { clock, msg: JSON.stringify({ View: { as_of: saved.as_of, standing: { upto: 0, refused: {} }, rows: Object.fromEntries(cur) } }) };
  const bigRow = [ts1, ts2, tsF, tsM, biggest].flat().reduce((a, t) => (JSON.stringify(t).length > JSON.stringify(a).length ? t : a));
  console.log(`rows: families of ${[ts1, ts2, tsF, tsM, biggest].map((ts) => ts.length).join(", ")} tasks, ${cur.size} rows`);
  const newLeg = (t, began, on) => { const key = `${t.id}/${began}:${hex()}`; t.legs = [...t.legs, { key, began, first: hex(), at: clock, on: on.map((leg) => ({ leg })) }]; t.leg = key; t.head = hex(); return t; };
  const sameProject = (a, b) => (r) => (r.model.comps.some((c) => c.tasks.includes(a) && c.tasks.includes(b)) ? null : `${a} and ${b} are not in one project`);
  const apart = (a, b) => (r) => (sameProject(a, b)(r) === null ? `${a} and ${b} are still in one project` : null);
  const hasNode = (id) => (r) => (r.model.nodes[id] ? null : `no node ${id}`);
  const noNode = (id) => (r) => (r.model.nodes[id] ? `node ${id} is still there` : null);

  let t = task(S1);
  t.waiting = { kind: "model", call: newId(), since: clock, streaming: true };
  step("a small family's task starts writing", put(t), [], { tells: /^\.model\.rows\.task:/ });
  t = task(S1); t.waiting = { kind: "max", since: clock, calls: [] };
  step("it waits on Max", put(t));
  t = structuredClone(bigRow); t.head = hex(); t.waiting = { ...t.waiting, since: clock };
  step(`the biggest row (${(JSON.stringify(t).length / 1e3).toFixed(0)} kB) resent`, put(t));
  step("a new leg in a small family", put(newLeg(task(S1), "carry", [task(S1).leg])), [], { expect: hasNode(S1) });
  step("a new leg in the biggest family", put(newLeg(task(B), "carry", [task(B).leg])), [], { expect: hasNode(B) });
  const parent = task(S1), K1 = newId(), K2 = newId();
  const kid = (id, i, due) => ({ ...structuredClone(parent), id, name: `${parent.name}-kid${i}`, created: { seq: 1e9 + i, at: clock }, origin: "fresh", from: null, owner: parent.id, due,
    legs: [{ key: `${id}/start`, began: "start", first: hex(), at: clock, on: [{ leg: parent.leg }] }], leg: `${id}/start`, work: [], head: hex(), waiting: { kind: "model", call: newId(), since: clock, streaming: false }, outcome: null, mandate: hex() });
  step("a spawn: two members", [...put(kid(K1, 1, false)), ...put(kid(K2, 2, true))], [], { tells: /^\.visible\.nodes\./, expect: (r) => hasNode(K1)(r) ?? hasNode(K2)(r) ?? sameProject(S1, K1)(r) });
  const call = newId();
  t = task(S1); t.work = [...t.work, { call, name: "build", leg: t.leg, at: hex(), running: true, ended: null, failed: false, stopped: false, holder: S1, passed: [], due: true }];
  step("background work added", put(t), [], { expect: hasNode(`w:${call}`) });
  t = task(S1); t.work = t.work.map((w) => (w.call === call ? { ...w, holder: S2, passed: [{ to: S2, at: clock }] } : w));
  step("the work passed to another task", put(t), [], { expect: hasNode(`w:${call}:0`) });
  t = task(S1); t.work = t.work.map((w) => (w.call === call ? { ...w, running: false, ended: clock, due: false } : w));
  step("the work finished", put(t));
  t = task(K1); t.waiting = { kind: "done", since: clock }; t.outcome = { kind: "result" }; t.due = true;
  step("a member finishes and becomes due", put(t));
  const D1 = biggest.find((x) => x.waiting?.kind === "done" && x.outcome?.kind === "result");
  if (!D1) throw new Error(`the recorded View: the biggest family has no finished task to recolour`);
  t = task(D1.id); t.outcome = { kind: "failed" };
  step("a finished task turns out failed: its node's mark goes red", put(t));
  t = task(F); t.waiting = { kind: "done", since: clock }; t.outcome = { kind: "result" };
  step("a small family's last live task finishes", put(t));
  // The brain folds it (core's attention::Folds): its root's summary in
  // place of every row of the family.
  const fr = task(rootOf(byId.get(F)));
  fr.fold = { tasks: tsF.length, last: clock, new: false, on: [], ends: [] };
  step("the finished family folds: its root's summary in place of its rows", put(fr),
    tsF.flatMap((x) => [x.id !== fr.id && `task:${x.id}`, `trail:${x.id}/0`, `detail:${x.id}`].filter((k) => k && cur.has(k))),
    { advance: 31 * 60_000, expect: (r) => (r.model.comps.some((c) => c.folded && c.root === fr.id) ? null : `${fr.id}'s project did not fold`) });
  steps.push({ desc: `${S1}'s card opened`, clock, msg: null, open: S1 });
  t = task(S1); t.name = `${t.name} renamed`;
  step("a parent renamed: its members' labels change", put(t));
  const kept = task(K2);
  step("a member's row gone", [], [`task:${K2}`], { expect: noNode(K2) });
  step("and back", put(kept), [], { expect: hasNode(K2) });
  const before = task(S2);
  step("a new dependency joins two families", put(newLeg(task(S2), "join", [task(S2).leg, task(S1).leg])), [], { expect: sameProject(S1, S2) });
  step("and is removed: they split", put(before), [], { expect: apart(S1, S2) });
  const queue = structuredClone(cur.get("queue"));
  step("the queue reordered, with a new entry", [["queue", { Queue: [{ task: S1, since: clock, why: "Do: look at this" }, ...queue.Queue.slice().reverse()] }]]);
  step("the queue gone", [], ["queue"]);
  step("the queue back", [["queue", queue]]);
  const u = structuredClone(cur.get("usage") ?? { Usage: {} }); u.Usage.at = clock;
  step("a usage reading", [["usage", u]]);
  const newDraft = `draft:${newId()}`;
  step("a draft set", [[newDraft, { Draft: { session: S1, at: null, text: null } }]]);
  step("and gone", [], [newDraft]);
  step("an as-of-only Step", []);
  // A relink: the whole view again, a few rows changed and one gone, keys shuffled.
  t = task(S1); t.waiting = { kind: "model", call: newId(), since: clock, streaming: false }; cur.set(`task:${S1}`, { Task: t });
  t = task(K1); t.name = `${t.name} again`; cur.set(`task:${K1}`, { Task: t });
  cur.delete(`task:${K2}`);
  clock += 1000;
  steps.push({ desc: "a relink: a whole View, rows changed, one gone, keys shuffled", clock, expect: noNode(K2),
    msg: JSON.stringify({ View: { as_of: `${writer}.${++seq}`, standing: { upto: 0, refused: {} }, rows: Object.fromEntries(shuffled([...cur])) } }) });
  t = task(S1); t.waiting = { kind: "max", since: clock, calls: [] };
  step("a Step after the relink", put(t));
  // Max sends into his finished chat: its resume is a task the map has no
  // place for until its layout lands, and the card moves to it after that.
  const M = tsM.find((x) => maxDone(x, tsM)).id, R = newId();
  steps.push({ desc: `${M}'s card opened: one of Max's finished chats`, clock, msg: null, open: M });
  t = { ...task(M), id: R, origin: "resume", from: M, owner: null, created: { seq: 1e9 + 3, at: clock }, legs: [{ key: `${R}/start`, began: "start", first: hex(), at: clock, on: [{ leg: task(M).leg }] }],
    leg: `${R}/start`, work: [], head: hex(), waiting: { kind: "model", call: newId(), since: clock, streaming: false }, outcome: null };
  step(`Max resumes it: the card moves to ${R}, staying open`, put(t), [], { opens: R, keepsCard: true, expect: hasNode(R) });
  return { open, steps };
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
  class Replay {
    constructor(url) { this.url = url; this.readyState = 0; links.push(this); setTimeout(() => { this.readyState = 1; this.onopen?.({}); }); }
    send() {}
    close() { this.readyState = 3; }
    addEventListener() {}
    removeEventListener() {}
  }
  // The open card's log is the brain's: here every context is one empty turn.
  const F = window.fetch;
  window.fetch = (u, o) => {
    const url = new URL(u instanceof Request ? u.url : String(u), location.href), at = url.pathname;
    if (at.startsWith("/context/")) {
      const read = !!url.searchParams.get("after");
      return Promise.resolve(Response.json({ at: +read, length: 1, reset: false, entries: read ? [] : [{ id: "turn", role: "assistant", content: [] }] }));
    }
    // A brain that sends every row whatever is shown: the page waits on no
    // answer to what it shows, which nothing here would give.
    if (at === "/wiring") return F(u, o).then(async (r) => new Response(JSON.stringify({ ...await r.json(), focus: false, deflate: false })));
    return F(u, o);
  };
  window.WebSocket = new Proxy(WebSocket, { construct(W, a) { return String(a[0]).includes("/link?") ? new Replay(a[0]) : new W(...a); } });
  // A message, delivered in a task of its own as a socket's is.
  window.__feed = (data) => new Promise((ok, no) => setTimeout(() => {
    const l = links.at(-1);
    if (!l || l.readyState !== 1) return no(new Error("the page has no open link"));
    try { l.onmessage({ data }); ok(); } catch (e) { no(e); }
  }));
  // Until what was done to the page has drawn: its fonts, the map from a layout
  // begun after it, then frames.
  window.__settle = async () => {
    await new Promise((r) => requestAnimationFrame(() => setTimeout(r)));
    await document.fonts.ready;
    await (await __module("draw")).refresh();
    for (let i = 0; i < 4; i++) await new Promise((r) => requestAnimationFrame(() => setTimeout(r, 60)));
  };
  window.__module = (name) => import("/page/" + document.documentElement.innerHTML.match(/\\/page\\/([0-9a-f]+)\\//)[1] + "/" + name + ".js");
})()`;

// What a page holds and shows, read through its own modules. `cam`: the
// camera to show the offscreen marks from.
const READ = `async (cam) => {
  const M = await __module("map"), D = await __module("draw"), C = await __module("camera");
  const v = M.view, m = {}, s = {};
  const { tasks, queue, drafts, usage, as_of, seq, ...harness } = v;
  const r2 = (k, x) => (typeof x === "number" ? Math.round(x * 100) / 100 : x);
  const plain = (x) => JSON.parse(JSON.stringify(x, r2));
  const byKey = (map, f) => Object.fromEntries([...map].map(([k, x]) => [k, f(x)]));
  m.rows = { harness, queue, usage, ...byKey(tasks.map((t) => ["task:" + t.id, t]), (t) => t), ...byKey(drafts.map((d) => ["draft:" + d.id, d]), (d) => d) };
  m.order = tasks.map((t) => t.id);
  m.byId = [...new Set([...Object.keys(M.byId), ...m.order])].filter((id) => M.byId[id] !== m.rows["task:" + id]).sort();
  m.nodes = byKey(M.graph.nodes, (n) => ({ kind: n.kind, task: n.t?.id, life: n.life, line: n.line, big: !!n.big, solid: n.solid ?? null, end: n.end ?? null, old: !!n.old, pips: n.pips ?? null, running: !!n.running, yours: !!n.yours, deps: [...n.deps] }));
  m.comps = M.graph.comps.map((c) => ({ root: c.root.id, tasks: c.tasks.map((t) => t.id ?? t), nodes: c.nodes.map((n) => n.id).sort(), live: !!c.live, last: c.last, folded: !!c.folded }));
  m.input = byKey(M.graph.comps.filter((c) => !c.folded).map((c) => [c.root.id, c]), (c) => plain(M.nodesOf(c)));
  m.positions = byKey(M.positions, plain);
  m.routes = byKey(M.routes, ({ P, W, sheet, gaps, colour, dashed }) => plain({ P, W, sheet, gaps, colour, dashed }));
  s.shown = byKey(M.shown, plain);
  s.nodes = byKey(D.nodeEls, (a) => ({ cls: a.className, text: a.textContent, transform: a.style.transform, width: a.style.width, st: a.style.getPropertyValue("--st") }));
  s.blobs = byKey(D.handles, () => null);
  for (const id of D.handles.keys()) { const b = D.sessions.get(M.graph.nodes.get(id)?.t?.id); s.blobs[id] = b ? [b.state, b.letter, b.hollow, b.pips].join(" ") : "no session"; }
  const P = document.querySelector("#panel");
  s.panel = P.hidden ? null : [...P.querySelectorAll("*")].filter((e) => !e.closest("[hidden]")).map((e) => [e.tagName.toLowerCase(), e.className?.baseVal ?? e.className, e.title, e.style.width, e.children.length ? "" : e.textContent].join(" | "));
  s.strays = [...document.querySelectorAll("#nodes > *")].filter((e) => ![...D.nodeEls.values()].includes(e)).length;
  // The lines of each project, by where it is: its kinds of path in the order
  // they are stacked, each one's pieces in any order, as they are one colour.
  // The projects are in any order too: they never overlap, and a page adds
  // one's group when it first draws it.
  s.lines = {};
  const at = (g) => g.getAttribute("transform");
  for (const layer of document.querySelector("#edges").children) for (const project of layer.children) {
    const kinds = [...project.children].filter((g) => g.firstChild).map((g) => {
      const pieces = [...g.children].flatMap((p) => p.getAttribute("d").split(/(?=M)/)).sort();
      return { ink: [...g.firstChild.attributes].filter((a) => a.name !== "d").map((a) => a.name + "=" + a.value).join(" "), count: pieces.length, pieces };
    });
    if (kinds.length) s.lines[at(layer) + " " + at(project)] = kinds;
  }
  // The canvas's marks as it was last given them (\`openPage\` keeps a copy),
  // in any order; a ring drawn with no alpha is no ring.
  const given = window.__marks;
  if (given) s.canvas = Array.from({ length: given.n }, (_, i) => Array.from(given.m.subarray(i * given.MARK, (i + 1) * given.MARK), (x) => r2("", x))).map((k) => (k[11] ? k : [...k.slice(0, 3), 0, ...k.slice(4, 8), 0, 0, 0, 0, 0, ...k.slice(13)]).join(" ")).sort();
  if (cam) { Object.assign(C.cam, cam); D.placeMarks(); }
  s.marks = [...document.querySelectorAll("#marks > *")].map((e) => [e.className, e.textContent, e.style.cssText].join(" | ")).sort();
  s.title = document.title;
  s.bottom = document.querySelector("#bottom").textContent;
  s.empty = document.querySelector("#empty").hidden;
  return { model: m, visible: s, as_of, cam: { ...C.cam } };
}`;
const read = (tab, cam = null) => evaluate(tab.S, `(${READ})(${JSON.stringify(cam)})`);

// The differences between two pages' readings: up to three in each part, so
// one part's can't hide another's.
function compare(patched, fresh) {
  const ds = patched.as_of === fresh.as_of ? [] : [`.as_of: ${patched.as_of} patched, ${fresh.as_of} fresh`];
  for (const side of ["model", "visible"]) for (const k of new Set([...Object.keys(patched[side]), ...Object.keys(fresh[side])])) {
    ds.push(...differences(patched[side][k], fresh[side][k], `.${side}.${k}`));
  }
  return ds;
}
function differences(a, b, at, out = []) {
  if (out.length >= 3) return out;
  if (a && b && typeof a === "object" && typeof b === "object") {
    for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) differences(a[k], b[k], `${at}${Array.isArray(a) ? `[${k}]` : `.${k}`}`, out);
  } else if (a !== b && !(at.startsWith(".visible.lines") && near(a, b))) out.push(`${at}: ${short(a)} patched, ${short(b)} fresh`);
  return out;
}
const short = (x) => { const s = JSON.stringify(x) ?? "absent"; return s.length > 120 ? `${s.slice(0, 117)}...` : s; };
// Two paths whose every coordinate is within a quarter pixel draw the same: a
// glide ends a float's rounding away from where it was going.
function near(a, b) {
  const [x, y] = [a, b].map((d) => String(d).match(/-?[\d.]+(e-?\d+)?/g) ?? []);
  return x.length > 0 && x.length === y.length && x.every((v, i) => Math.abs(v - y[i]) <= 0.25);
}

// ─── The browser and the brain ─────────────────────────────────────────────
let ITS, HOME;
const drive = (...cmd) => execFileSync("node", ["dev/drive.mjs", ...cmd, "--brain", "deltas"], { cwd: repo, encoding: "utf8" });

const newContext = async () => (await ITS.send("Target.createBrowserContext", { disposeOnDetach: true })).browserContextId;
async function tabAt(context, script) {
  const tab = await tabIn(ITS, context, { ...PHONE, cpu: 1 }, script);
  tab.context = context;
  await tab.S("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await tab.S("Page.navigate", { url: `${HOME}/` });
  return tab;
}
const closeTab = (tab) => ITS.send("Target.closeTarget", { targetId: tab.targetId });
async function close(tab) { await closeTab(tab); await ITS.send("Target.disposeBrowserContext", { browserContextId: tab.context }); }
// Runs `script`, a promise, in the page, and fails if the page logged an error.
async function act(tab, what, script) {
  const got = await evaluate(tab.S, script);
  if (tab.errors.length) throw new Error(`the page failed at ${what}: ${tab.errors.join("; ")}`);
  return got;
}
const feed = (tab, { desc, msg, clock }) => act(tab, desc, `__clock(${clock}); __feed(${JSON.stringify(msg)}).then(__settle)`);
// A page in a browser of its own, opened on a View at `clock`. It keeps a copy
// of the marks it gives its canvas, for `READ`.
async function openPage(msg, clock) {
  const tab = await tabAt(await newContext(), init(clock));
  await until(tab.S, "window.__links?.at(-1)?.readyState === 1", 60);
  await act(tab, "its canvas", `(async () => {
    const D = await __module("draw"), { MARK } = await __module("blobs");
    if (!D.blobs) throw new Error("the page has no canvas to read the marks from");
    const give = D.blobs.marks.bind(D.blobs);
    D.blobs.marks = (m, n) => { window.__marks = { m: m.slice(0, n * MARK), n, MARK }; give(m, n); };
  })()`);
  await feed(tab, { desc: "its View", msg, clock });
  return tab;
}
// The card for task `id` opened, as Max's click on its node opens it.
async function openCard(tab, id) {
  const got = await act(tab, `opening ${id}'s card`, `(async () => {
    const K = await __module("card"), id = ${JSON.stringify(id)};
    location.hash = "#" + id;
    for (let i = 0; i < 100 && K.openId !== id; i++) { await new Promise((r) => setTimeout(r, 50)); await K.moving; }
    await K.moving;
    await __settle();
    return K.openId;
  })()`);
  if (got !== id) throw new Error(`the card for ${id} did not open: ${got} is open`);
}
// Whether the card's panel hid while `act` ran, however briefly.
async function hidPanel(tab, act) {
  await evaluate(tab.S, `(() => { const p = document.querySelector("#panel"); window.__hid = false;
    window.__watch = new MutationObserver((rs) => { if (rs.some((r) => r.oldValue === null)) __hid = true; });
    __watch.observe(p, { attributes: true, attributeFilter: ["hidden"], attributeOldValue: true }); })()`);
  await act();
  return evaluate(tab.S, `(() => { __watch.takeRecords().some((r) => r.oldValue === null) && (__hid = true); __watch.disconnect(); return __hid; })()`);
}

// ─── Compare ───────────────────────────────────────────────────────────────
// After a difference the fresh page goes on as the patched one, so each later
// difference is one of its own.
async function compared() {
  const stream = episodes(), { open, steps } = stream;
  // A page opened after the first `n` Steps, with the card they leave open.
  const pageAfter = async (n) => {
    const tab = await openPage(viewAfter(stream, n), steps[n - 1]?.clock ?? open.clock);
    const s = steps.slice(0, n).findLast((s) => s.open || s.opens);
    if (s) await openCard(tab, s.open ?? s.opens);
    return tab;
  };
  let patched = await pageAfter(0);
  for (const [i, s] of steps.entries()) {
    const name = `step ${i + 1} (${s.desc})`, before = s.tells && await read(patched);
    const hid = await hidPanel(patched, () => (s.open ? openCard(patched, s.open) : feed(patched, s)));
    if (s.keepsCard && hid) failed(`${name}: the card closed on the way`);
    const fresh = await pageAfter(i + 1), a = await read(patched), b = await read(fresh, a.cam), ds = compare(a, b);
    const wrong = s.expect?.(b);
    if (wrong) failed(`${name} did not do what it says: ${wrong}`);
    if (before && !compare(before, b).some((d) => s.tells.test(d))) failed(`${name}: the compare doesn't tell the page before it from the fresh one`);
    if (ds.length) failed(`${name}: patched differs from fresh:\n      ${ds.join("\n      ")}`);
    else console.log(`  ${name}: patched equals fresh`);
    await close(ds.length ? patched : fresh);
    if (ds.length) patched = fresh;
  }
  await close(patched);
}

// ─── What a page keeps ─────────────────────────────────────────────────────
const hide = (tab) => evaluate(tab.S, `(() => { Object.defineProperty(document, "hidden", { configurable: true, get: () => true });
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "hidden" });
  document.dispatchEvent(new Event("visibilitychange", { bubbles: true })); })()`);
// Whether the rows' store (kept.js) holds any.
const KEPT = `(async () => {
  if (!(await indexedDB.databases()).some((d) => d.name === "harness-rows")) return false;
  const asked = (r) => new Promise((ok, no) => { r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error); });
  const d = await asked(indexedDB.open("harness-rows"));
  try { return d.objectStoreNames.contains("rows") && await asked(d.transaction("rows").objectStore("rows").count()) > 0; } finally { d.close(); }
})()`;

async function closed() {
  const { open } = episodes(), tab = await openPage(open.msg, open.clock);
  await hide(tab);
  await closeTab(tab);
  const next = await tabAt(tab.context, init(open.clock));
  await until(next.S, "window.__links?.at(-1)?.readyState === 1", 60);
  if (await evaluate(next.S, KEPT)) console.log("close: the next page found the rows kept");
  else failed("close: the page hidden and closed at once kept no rows");
  await close(next);
}

// The first message of the page's link.
const FIRST = PLAIN + `(() => {
  const W = WebSocket;
  window.__first = null;
  window.WebSocket = class extends W {
    constructor(...a) { super(...a); if (String(a[0]).includes("/link?")) this.addEventListener("message", (m) => { if (m.data) window.__first ??= m.data; }); }
  };
})()`;
async function rebuilt() {
  for (let i = 0; i < 3; i++) drive("chat", "engineer", repo, `A task for the new build's open, number ${i + 1}`);
  const context = await newContext();
  const openOn = async (name) => {
    const tab = await tabAt(context, FIRST);
    await until(tab.S, `!!window.__first && !!document.getElementById("nodes")?.firstChild`, 60);
    await wait(500);
    const [first, nodes, build] = await act(tab, "its open", `[__first, document.getElementById("nodes").childElementCount, document.documentElement.innerHTML.match(/\\/page\\/([0-9a-f]+)\\//)[1]]`);
    const down = JSON.parse(first), rows = down.View ? Object.keys(down.View.rows).length : down.Step.set.length;
    console.log(`rebuild: ${name} (build ${build}): its link brought ${rows} rows, ${kb(Buffer.byteLength(first))}; ${nodes} nodes`);
    return { tab, rows, nodes, build };
  };
  const cold = await openOn("cold");
  await hide(cold.tab);
  await until(cold.tab.S, KEPT, 20);
  await closeTab(cold.tab);
  // The page the brain serves is what dev/drive.mjs builds there.
  fs.writeFileSync(path.join(repo, ".drive.ignore/deltas/page/rebuilt.js"), "// Added to change the page's build.\n");
  const warm = await openOn("warm");
  if (warm.build === cold.build) failed("the page file added did not change the build");
  if (warm.rows >= cold.rows) failed(`the warm open on a new build was sent every row (${warm.rows} of ${cold.rows}): it did not say it holds the rows kept`);
  if (warm.nodes !== cold.nodes) failed(`the warm open shows ${warm.nodes} nodes, the cold one ${cold.nodes}`);
  await close(warm.tab);
}

// ─── The run ───────────────────────────────────────────────────────────────
if (!only || only === "steps") weigh();
if (only !== "steps") {
  // However it ends, by a timeout's SIGTERM too, the brain does.
  process.on("SIGTERM", () => process.exit(143)).on("exit", () => drive("down"));
  drive("down", "--wipe");
  console.log(drive("up").split("\n")[0]);
  ITS = await launch(here);
  HOME = `http://127.0.0.1:${fs.readFileSync(path.join(repo, ".drive.ignore/deltas/port"), "utf8").trim()}`;
  if (!only || only === "close") await closed();
  if (!only || only === "rebuild") await rebuilt();
  if (!only || only === "compare") await compared();
}
console.log(failures ? `${failures} failed` : "all passed");
process.exit(failures ? 1 : 0);
