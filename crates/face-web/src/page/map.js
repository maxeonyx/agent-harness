import { ago, fail, fetched, when, windowSize } from "./base.js";
import { keepOnlyLayouts, keptLayouts } from "./kept.js";
import { carried, heardLayout, toldInput } from "./layout.js";
import { past } from "./clock.js";
import { measured } from "./health.js";

// ─── The model: the view as a map ──────────────────────────────────────────
// The map is a graph of how contexts began, compacted, forked, spawned,
// joined and were edited: each task's trail (its `trail:<id>/<n>` rows, each
// a few of its legs and of its background calls). A node is a leg, a stretch of one task's context; an edge points
// from the newer node back to what it depends on. Background work that is
// not a spawn is a chip, hung from the leg that started it through a ring
// for each time it was passed on, and a task with work out has a planned
// join under it, depending on the work whose results are still due to it
// (the view's `due`): running, or finished and not read yet. Work handed to
// Max is never joined. Each node is on a life: its task's (a
// resume of one of Max's chats carries on his chat's), an old version's,
// or its work's. Projects are the graph's connected pieces.
//
// Each live task is big: its planned join while it has work out, so it
// sits below what it will take in, hollow only while it waits on it; its
// current leg otherwise. Everything else is a small
// dot. A task's own node (big, or its last leg once it is done) has the
// task's id, so the card, the queue and the URL name it the way they name
// the task.
//
// Each stage below is a pure function of a declared input, kept until that
// input changes by value, so a Step costs what it changed:
//
//   rows ─▶ shapes ─▶ families ─▶ projects ─▶ layout inputs ─▶ layout
//
// - A task's shape is what the graph and its layout read of its task and
//   trail rows; the rest of the task row (its state, its words) only
//   drawing reads, through `byId`. A row whose shape is unchanged changes nothing here.
// - A family is a connected piece of tasks under every read the graph
//   makes across tasks (owner, from, held work, the nodes a task's legs
//   depend on), so a family's projects are a function of its shapes alone,
//   derived again only when one of them changed.
//
// Finished work folds on the brain (core's `attention::Folds`): a folded
// root's task row comes with `fold`, what it stands for, in place of the rows
// of everything it started, and is one node, `f:<root>`, named by the root's
// id. Lines into its legs (`fold.ends`) end at it, and its lines leave from
// it to the legs outside it that its own depended on (`fold.on`). A project
// that is folds alone shows as a card on the archive shelf.
export let view = null;
export let byId = {};
// The tab's rows, one per object, patched by what changed: a row's object
// is replaced only when its value is, and never mutated, so the same object
// means the same value. `view` is a new snapshot of them after each change.
const rows = new Map();
const drafts = new Map();
const shapes = new Map();   // task id -> its shape
const runs = new Map();     // task id -> its trail's rows, in order
const trails = new Map();   // task id -> its trail, joined from them
const details = new Map();  // task id -> its detail row, what only its card shows
const started = new Map();  // tool use id -> the ids of the tasks it started
// The tasks a call (its tool use id) started, unordered.
export const startedBy = (use) => [...(started.get(use) ?? [])].map((id) => byId[id]);
function startedFrom(task, on) {
  const use = task.started_by;
  if (use == null) return;
  const ids = started.get(use) ?? started.set(use, new Set()).get(use);
  if (on) ids.add(task.id);
  else if (ids.delete(task.id) && !ids.size) started.delete(use);
}
// A task's trail: its legs in the order they began, `leg`, its head's, and
// its background calls. A folded root's is empty, as its rows are not sent.
const NO_TRAIL = Object.freeze({ legs: [], leg: null, work: [] });
export const trailOf = (id) => trails.get(id) ?? NO_TRAIL;
// Row `n` of task `id`'s trail is now `run`, or gone.
function takeRun(key, run) {
  const [id, n] = key.slice("trail:".length).split("/");
  const of = runs.get(id) ?? runs.set(id, []).get(id);
  if (run) of[+n] = run; else delete of[+n];
  return id;
}
// The trail joined again, once every row that changed is in.
function joinTrail(id) {
  const of = runs.get(id)?.filter(Boolean) ?? [];
  if (of.length) trails.set(id, { legs: of.flatMap((r) => r.legs), leg: of.find((r) => r.leg)?.leg ?? null, work: of.flatMap((r) => r.work) });
  else { runs.delete(id); if (!rows.has(`legs:${id}`)) trails.delete(id); }
}
// What only a task's card shows of it: its sheet (`page`), the replies Max's
// Stop cut, what it has not read yet, and the round's calls that settled.
const NO_DETAIL = Object.freeze({ page: null, cuts: [], pending: [], settled: [] });
export const detailOf = (id) => details.get(id) ?? NO_DETAIL;
export function takeChange(change) {
  const moved = new Set();  // the tasks whose shape changed, or that went
  const dirty = new Set();  // the tasks whose task or trail rows were set
  const walked = new Set(); // those whose trail did
  let joined = false;       // whether a task came or went
  const idOf = (key) => key.slice(key.indexOf(":") + 1);
  for (const key of change.gone) {
    const row = rows.get(key);
    if (row?.Task) { startedFrom(row.Task, false); delete byId[row.Task.id]; reshape(row.Task.id, null); moved.add(row.Task.id); joined = true; }
    else if (row?.Trail) walked.add(takeRun(key, null));
    else if (row?.Legs) trails.delete(idOf(key)); // from a brain before trails, as below
    else if (row?.Detail) details.delete(idOf(key));
    else if (row?.Draft) drafts.delete(key);
    rows.delete(key);
  }
  for (const [key, row] of change.set) {
    rows.set(key, row);
    if (row.Task) {
      const was = byId[row.Task.id];
      joined ||= !was;
      if (was) startedFrom(was, false);
      startedFrom(row.Task, true);
      byId[row.Task.id] = row.Task;
      dirty.add(row.Task.id);
    } else if (row.Trail) walked.add(takeRun(key, row.Trail));
    // A brain of a build before trails (a rollback, until this tab reloads
    // onto it) sends a task's legs in one row, and its background calls on
    // its task row.
    else if (row.Legs) { trails.set(idOf(key), { ...row.Legs, work: [] }); dirty.add(idOf(key)); }
    else if (row.Detail) details.set(idOf(key), row.Detail);
    else if (row.Draft) drafts.set(key, { id: idOf(key), ...row.Draft });
  }
  for (const id of walked) { joinTrail(id); dirty.add(id); }
  for (const id of dirty) {
    if (byId[id]?.work && trails.has(id)) trails.set(id, { ...trails.get(id), work: byId[id].work });
    const s = byId[id] && shaped(byId[id]);
    if (s) { reshape(s.id, s); moved.add(s.id); }
  }
  const kinds = new Set([...change.gone, ...change.set.map(([key]) => key)].map((key) => key.split(":")[0]));
  const touched = (kind) => view === null || kinds.has(kind);
  view = {
    ...rows.get("harness")?.Harness,
    as_of: change.as_of,
    seq: Number(change.as_of.split(".")[1]),
    tasks: joined || !view ? Object.values(byId).sort(order) : touched("task") || touched("trail") ? view.tasks.map((t) => byId[t.id]) : view.tasks,
    queue: rows.get("queue")?.Queue ?? [],
    drafts: touched("draft") ? [...drafts].sort(([a], [b]) => (a < b ? -1 : 1)).map(([, d]) => d) : view.drafts,
    roles: rows.get("harness")?.Harness.roles ?? [],
    usage: rows.get("usage")?.Usage,
  };
  if (moved.size) regraph(moved);
}
// Text the rows name rather than hold, read when it is shown: `text` once
// `ready`. Each URL names what it serves for good (a mandate by its value,
// as an edit of the first message is a new one; a call's input by the
// call). Only what is shown is held: the hover's and the open card's, so
// the last few asked for; one let go before it came is `ready` with no text.
const texts = new Map(); // url -> { text, ready, abort }, the last asked for last
const TEXTS = 4;
function textAt(url, what) {
  let m = texts.get(url);
  if (m) { texts.delete(url); texts.set(url, m); return m; }
  if (texts.size >= TEXTS) { const [oldest, { abort }] = texts.entries().next().value; abort.abort(); texts.delete(oldest); }
  m = { text: undefined, abort: new AbortController() };
  m.ready = fetched(url, `reading ${what}`, m.abort.signal, "text").then((text) => { m.text = text ?? undefined; });
  texts.set(url, m);
  return m;
}
// Its agent has not read its mandate yet: no request has gone out, so its
// context ends where its first leg began.
export function unbegun(t) {
  const { legs } = trailOf(t.id);
  return !isDone(t) && (!t.head || (legs.length === 1 && legs[0].began === "start" && legs[0].first === t.head));
}
// A task's mandate.
export const mandateOf = (id) => textAt(`/mandate/${id}/${byId[id].mandate}`, `the mandate of task ${id}`);
// A call's input, as JSON text.
export const inputOf = (call) => textAt(`/input/${call}`, `the input of call ${call}`);
// The tab's rows came from another replica, which knew none of these.
export function forgetRows() { rows.clear(); drafts.clear(); shapes.clear(); runs.clear(); trails.clear(); details.clear(); started.clear(); for (const m of texts.values()) m.abort.abort(); texts.clear(); holders.clear(); shared.clear(); families = new Map(); byId = {}; view = null; graph = { nodes: new Map(), comps: [] }; }

// nodes: id -> node; comps: the projects, in the order their roots began.
// A node's `t` and a project's `root` and `tasks` are the current rows.
export let graph = { nodes: new Map(), comps: [] };
class Node {
  constructor(fields) { Object.assign(this, fields); }
  get t() { return byId[this.task]; }
}
class Project {
  constructor(fields) { Object.assign(this, fields); }
  get root() { return byId[this.rootId]; }
  get tasks() { return this.ids.map((id) => byId[id]); }
}

// What a task is doing, as the map shows it: classes for its dot, and the
// words its hover says.
export function look(t) {
  const w = waitingOf(t);
  const since = w.since != null ? ` for ${ago(w.since)}` : "";
  const pausing = t.pause ? ", then paused" : "";
  const stopping = t.stop && w.kind !== "done" ? " cancelling" : "";
  switch (w.kind) {
    case "model": return { cls: (w.streaming ? "working streaming" : "working") + stopping, text: (stopping ? "Abandoning: " : "") + (w.streaming ? "Writing" : "Thinking") + since + pausing };
    case "calls": {
      if (waitsOnKids(t)) return { cls: "children" + stopping, text: waitingOn(t).text + since };
      const c = w.calls[0] || {};
      return { cls: "working tool" + stopping, text: `${c.tool || "Tools"}${pausing}` };
    }
    case "max": return { cls: "needs" + stopping, text: "Your turn" + since };
    case "starting": return { cls: "starting", text: w.limbs.length ? `Making ${w.limbs.join(", ")}` : "Starting" };
    case "harness": return { cls: "working" + stopping, text: "In the harness" + since };
    case "held": { const h = heldBy(t); return { cls: "paused", text: h && h !== t ? `Paused with ${h.name}` : "Paused" }; }
    case "stopped": return { cls: "needs", text: "Stopped" + since };
    case "limited": return { cls: "stuck", text: `Limited until ${when(w.until)}` };
    case "capped": return { cls: "stuck", text: `At your cap until ${when(w.until)}` };
    case "signedOut": return { cls: "stuck", text: "Waits for a sign-in" };
    case "listening": return { cls: "listening" + stopping, text: (waitingOn(t).text || "Listening") + since };
    case "done": {
      const o = t.outcome || {};
      if (o.kind === "failed") return { cls: "done failed", text: `Failed ${ago(w.since)} ago` };
      if (o.kind === "abandoned") return { cls: "done cancelled", text: `Abandoned ${ago(w.since)} ago` };
      return { cls: "done", text: `Done ${ago(w.since)} ago` };
    }
  }
  return { cls: "", text: w.kind || "" };
}
// What holds every ready task at the clock, as the brain orders it: a
// sign-in, then the plan's limit, then Max's cap, each while the instant it
// lifts is ahead. Null when nothing does.
export function holdOf(u) {
  if (u?.signedOut != null) return { kind: "signedOut" };
  if (u?.limited != null && !past(u.limited)) return { kind: "limited", until: u.limited };
  if (u?.capped != null && !past(u.capped)) return { kind: "capped", until: u.capped };
  return null;
}
// What a task waits on at the clock: a ready one on the account while it is
// held, and on the harness, which sends its request, otherwise.
function waitingOf(t) {
  const w = t.waiting || {};
  if (w.kind !== "ready") return w;
  return { ...(holdOf(view?.usage) ?? { kind: "harness" }), since: w.since };
}
// The relations between tasks read the tasks `get` finds: the rows by
// default, a family's shapes while its graph is derived.
const row = (id) => byId[id];
// Under its owner, a task's name without the owner's name it starts with.
export const shortName = (t, get = row) => { const o = get(parentOf(t, get)); return o && t.name.startsWith(o.name + "-") ? t.name.slice(o.name.length + 1) : t.name; };
export const glyph = (t) => (t.role || t.name || "?").trim()[0].toUpperCase();
// Tasks in the order they were created.
export const order = (a, b) => a.created.seq - b.created.seq || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
export const isDone = (t) => t.waiting?.kind === "done";
// A resume Max made of one of his own chats: the same chat, continued.
const chained = (t, get = row) => t.origin === "resume" && !t.owner && get(t.from) && !get(t.from).owner;
// Who a task belongs to: its scope's owner, or the task a resume (not one
// of Max's own chats continued) carries on from.
export const parentOf = (t, get = row) => t.owner ? t.owner : t.from && get(t.from) && !chained(t, get) ? t.from : null;
// Where one of Max's chats went on, among `tasks`: the newest resume of it,
// followed.
export function successor(id, tasks = view.tasks, get = row) {
  for (let seen = 0, next = id; seen < 50; seen++) {
    const r = tasks.filter((t) => t.from === next && chained(t, get)).sort(order).at(-1);
    if (!r) return next;
    next = r.id;
  }
  return id;
}
export const ancestry = (t) => { const out = []; for (let p = parentOf(t); p && byId[p] && out.length < 50; p = parentOf(byId[p])) out.unshift(byId[p]); return out; };
// What pauses a task: itself, or the nearest paused task above it.
export const heldBy = (t) => !t.pause ? null : t.pause.by === t.id ? t : ancestry(t).find((a) => a.id === t.pause.by) || null;

// What a task's blob shows (blobs.js's states). Paused, it waits on Max
// to resume it, not on its children, though they finish what they run;
// stopped, it waits on his words, as on its turn.
export function stateOf(t) {
  const w = waitingOf(t);
  switch (w.kind) {
    case "model": return w.streaming ? "streaming" : "first";
    case "calls": return !waitsOnKids(t) ? "tools" : t.pause ? "paused" : "children";
    case "max": case "stopped": return "max";
    case "done": return ended(t);
    case "starting": return "starting";
    case "held": return "paused";
    case "limited": case "capped": case "signedOut": return "held";
    case "listening": return "listening";
  }
  return "brain";
}
// What a task waits on that still runs, as its hollow node's number and in
// words: its agents, its background tasks (not those passed on) and its
// other tool calls.
export function waitingOn(t) {
  const w = t.waiting || {};
  const agents = index().agents.get(t.id) ?? 0;
  const out = held(t).filter((b) => b.running && b.due);
  const background = out.length;
  const tools = w.kind === "calls" ? w.calls.filter((c) => !c.children?.length && c.status !== "settled" && c.tool !== "wait").length : 0;
  const n = agents + background + tools;
  const parts = [[agents, "agent"], [background, "background task"], [tools, "tool call"]]
    .filter(([k]) => k).map(([k, what]) => `${k} ${what}${k === 1 ? "" : "s"}`);
  return { n, text: !n ? "" : parts.length === 1 ? `Waiting on ${parts[0]}` : `Waiting on ${n}: ${parts.join(", ")}` };
}
// Across the tasks, once for each list of them: the background work each
// holds (`by`), and how many of its members are due to it and still run
// (`agents`).
let indexed = { of: null, by: new Map(), agents: new Map() };
function index() {
  if (indexed.of === view.tasks) return indexed;
  indexed = { of: view.tasks, by: new Map(), agents: new Map() };
  for (const m of view.tasks) {
    for (const w of trailOf(m.id).work) (indexed.by.get(w.holder) ?? indexed.by.set(w.holder, []).get(w.holder)).push(w);
    if (m.owner && m.due && !isDone(m)) indexed.agents.set(m.owner, (indexed.agents.get(m.owner) ?? 0) + 1);
  }
  return indexed;
}
// The background work a task holds now: its own, and what was passed to it.
const held = (t) => index().by.get(t.id) ?? [];
// Waiting on its children: on a spawn, or a `wait` on one.
export const waitsOnKids = (t) => t.waiting?.kind === "calls" && t.waiting.calls.some((c) => c.children?.length);
// How a finished task shows, whoever started it: done green, failed red,
// abandoned grey.
const ended = (t) => ({ failed: "failed", result: "done" }[t.outcome?.kind]) || "ended";
// Waiting on its work: its planned join is big and hollow.
const waitsOnWork = (t) => t.waiting?.kind === "listening" || waitsOnKids(t);

// ─── Shapes: what the graph reads of a task ────────────────────────────────
// A task's shape, with `key` (its value as JSON), `protos`, and `needs`
// (the keys of others' nodes its own depend on), or null when it equals the
// shape held: so the same shape object means the same shape.
function shaped(t) {
  const done = isDone(t);
  const s = t.fold ? { id: t.id, name: t.name, created: t.created, origin: t.origin ?? null, owner: t.owner ?? null, from: t.from ?? null, due: false,
    legs: [], leg: `f:${t.id}`, work: [], done: true, outcome: t.outcome?.kind ?? null, ended: t.fold.last, waits: false, fold: t.fold } : { id: t.id, name: t.name, created: t.created, origin: t.origin ?? null, owner: t.owner ?? null, from: t.from ?? null, due: !!t.due,
    ...trailOf(t.id), done, outcome: done ? t.outcome?.kind ?? null : null,
    ended: done ? t.waiting.since ?? null : null, waits: !done && waitsOnWork(t) };
  const key = JSON.stringify(s);
  if (shapes.get(t.id)?.key === key) return null;
  const protos = protoNodes(s), own = new Set(protos.map((p) => p.id));
  return Object.freeze({ ...s, key, protos, needs: [...new Set(protos.flatMap((p) => p.deps).filter((d) => !own.has(d)))] });
}
// A task's own nodes, before the graph joins them to anyone else's: a node
// for each leg, a ring for each time its work was passed on, a chip for
// each piece of work, each with the keys it depends on. A leg's life is its
// task's (`life: null`, filled in by its family) or an old version's.
// A leg's `time` runs from when it began to when the next of its task's
// legs began, or the task finished, or `null` while it is the newest leg of
// a live task.
function protoNodes(s) {
  if (s.fold) return [{ id: s.leg, kind: "leg", life: null, line: "ink", fold: s.fold, at: s.created.at, time: [s.created.at, s.fold.last], deps: s.fold.on }];
  const out = [];
  const mine = new Set(s.legs.map((l) => l.key));
  // The path to the head: from its leg, back along its own legs. Any
  // other leg of it is an old version.
  const path = new Set();
  for (let k = s.leg; k && !path.has(k);) {
    path.add(k);
    k = s.legs.find((l) => l.key === k)?.on.find((d) => mine.has(d.leg))?.leg;
  }
  const ats = [...new Set(s.legs.map((l) => l.at).filter((a) => typeof a === "number"))].sort((a, b) => a - b);
  const until = new Map(ats.map((a, i) => [a, i + 1 < ats.length ? ats[i + 1] : s.done ? Math.max(a, s.ended ?? a) : null]));
  // An old version is a life of its own, from where it branched.
  const oldLife = new Map();
  for (const l of s.legs) {
    const old = !path.has(l.key);
    let life = null;
    if (old) {
      const before = l.on.find((d) => mine.has(d.leg))?.leg;
      life = oldLife.get(before) ?? `o:${l.key}`;
      oldLife.set(l.key, life);
    }
    out.push({ id: l.key, kind: "leg", life, line: old ? "faint" : "ink", began: l.began, at: l.at, open: l.first, old, fork: s.origin === "fork",
      carry: l.began === "carry" && path.has(l.key), time: typeof l.at === "number" ? [l.at, until.get(l.at)] : undefined,
      deps: l.on.map((d) => d.leg ?? `w:${d.work}`) });
  }
  for (const w of s.work) {
    const life = `w:${w.call}`;
    // Work handed to Max is his from when it was: his line, and while
    // it runs his card. It opens at its call.
    const his = w.holder === "max", open = w.at;
    let before = w.leg;
    (w.passed || []).forEach((p, i) => {
      const id = `${life}:${i}`;
      out.push({ id, kind: "ring", life, line: i && w.passed[i - 1].to === "max" ? "max" : "tool", time: [p.at, p.at], open, deps: [before] });
      before = id;
    });
    out.push({ id: life, kind: "chip", life, line: his ? "max" : "tool", end: w.running ? null : w.stopped ? "faint" : w.failed ? "red" : "green",
      work: w, running: w.running, yours: his && w.running, open, deps: [before] });
  }
  return out;
}

// Which tasks have a node of each key, and the keys more than one has. A
// fold holds the keys of the legs it folds that others' depend on.
const holders = new Map(), shared = new Set();
const keysOf = (s) => [...s.protos.map((p) => p.id), ...(s.fold?.ends ?? [])];
// Task `id`'s shape replaced by `s`, or gone (null).
function reshape(id, s) {
  for (const key of shapes.has(id) ? keysOf(shapes.get(id)) : []) {
    const h = holders.get(key);
    if (!h) continue;
    h.delete(id);
    if (!h.size) holders.delete(key);
    if (h.size < 2) shared.delete(key);
  }
  if (!s) { shapes.delete(id); return; }
  shapes.set(id, s);
  for (const key of keysOf(s)) {
    const h = holders.get(key) ?? holders.set(key, new Set()).get(key);
    h.add(id);
    if (h.size > 1) shared.add(key);
  }
}

// ─── Families, and their projects ──────────────────────────────────────────
let families = new Map();   // task id -> its family: { ids, projects }
// The families again, whole, after the tasks in `moved` changed shape: a
// family keeps its projects when it holds exactly the tasks it held and
// none of them moved.
function regraph(moved) {
  const tasks = view.tasks.map((t) => shapes.get(t.id));
  const at = new Map(tasks.map((s, i) => [s.id, i]));
  const up = tasks.map((_, i) => i);
  const find = (i) => { while (up[i] !== i) { up[i] = up[up[i]]; i = up[i]; } return i; };
  const join = (i, id) => { const j = at.get(id); if (j !== undefined) up[find(i)] = find(j); };
  // Tasks sharing a key are one family; a key another task needs is one
  // node, any of its holders'.
  for (const key of shared) { const [a, ...rest] = holders.get(key); for (const b of rest) join(at.get(a), b); }
  tasks.forEach((s, i) => {
    join(i, s.owner);
    join(i, s.from);
    for (const w of s.work) join(i, w.holder);
    for (const d of s.needs) { const h = holders.get(d); if (h) join(i, h.values().next().value); }
  });
  const members = new Map();
  tasks.forEach((s, i) => { const r = find(i); (members.get(r) ?? members.set(r, []).get(r)).push(s.id); });
  const was = families;
  families = new Map();
  for (const ids of members.values()) {
    const old = was.get(ids[0]);
    const kept = old && old.ids.length === ids.length && ids.every((id) => !moved.has(id) && was.get(id) === old);
    const f = kept ? old : { ids, projects: projectsOf(ids.map((id) => shapes.get(id))) };
    for (const id of ids) families.set(id, f);
  }
  const comps = [...new Set(families.values())].flatMap((f) => f.projects).sort((a, b) => order(shapes.get(a.rootId), shapes.get(b.rootId)));
  const nodes = new Map();
  for (const c of comps) for (const n of c.nodes) nodes.set(n.id, n);
  graph = { nodes, comps };
}

// One family's tasks (shapes, in creation order) into its nodes, a planned
// join for work out, the chains of compactions folded, and the projects.
// Each node knows its life, the colour of its life's line into it (`line`:
// an agent's ink, an old version's faint, a call's blue, and Max's orange
// for an ask and from when work was handed to him), and, at the end of a
// finished life, how it ended (`end`: green done, red failed, none
// abandoned).
function projectsOf(tasks) {
  const by = new Map(tasks.map((s) => [s.id, s]));
  const get = (id) => by.get(id);
  const lifeOf = (s) => (chained(s, get) ? lifeOf(get(s.from)) : s.id);
  const nodes = new Map();
  // A leg is named by the entry that began it, so two fresh contexts that
  // open with the same words (a carry said twice) name one leg: it is one
  // node, the first.
  for (const s of tasks) {
    for (const p of s.protos) if (!nodes.has(p.id)) nodes.set(p.id, { ...p, task: s.id, life: p.life ?? lifeOf(s) });
    const own = nodes.get(s.leg);
    if (own && s.done) own.end = { result: "green", failed: "red" }[s.outcome];
  }
  // A line into a leg a fold holds ends at the fold.
  const folded = new Map(tasks.flatMap((s) => (s.fold?.ends ?? []).map((k) => [k, s.leg])));
  if (folded.size) for (const n of nodes.values()) n.deps = n.deps.map((d) => folded.get(d) ?? d);
  behind(tasks, get, nodes, lifeOf);
  // A planned join under each live task with work out: members and calls
  // whose results are still due to it.
  const members = new Map(), holds = new Map();
  for (const s of tasks) {
    if (s.owner && by.has(s.owner)) (members.get(s.owner) ?? members.set(s.owner, []).get(s.owner)).push(s);
    for (const w of s.work) (holds.get(w.holder) ?? holds.set(w.holder, []).get(w.holder)).push(w);
  }
  for (const s of tasks) {
    if (s.done || !s.leg) continue;
    const out = (members.get(s.id) || []).filter((m) => m.due && nodes.has(m.leg)).map((m) => m.leg);
    for (const w of holds.get(s.id) || []) if (w.due && nodes.has(`w:${w.call}`)) out.push(`w:${w.call}`);
    if (out.length) nodes.set(`p:${s.id}`, { id: `p:${s.id}`, kind: "planned", task: s.id, life: lifeOf(s), line: "ink", deps: [s.leg, ...out] });
  }
  // Big: each live task's own node. A task's own node, big or not, takes
  // the task's id. A planned join big while its task runs on is solid, and
  // so is its line to that task's leg.
  const rename = new Map(), ownOf = new Map();
  for (const s of tasks) {
    const planned = nodes.get(`p:${s.id}`);
    const own = !s.done && planned ? planned : nodes.get(s.leg);
    if (!own) continue;
    if (!s.done) own.big = true;
    if (own === planned && !s.waits) own.solid = s.leg;
    rename.set(own.id, s.id);
    ownOf.set(s.leg, own.id);
  }
  // A planned join waits on each member's own node, so joins chain through
  // members that wait on their own work.
  for (const n of nodes.values()) {
    if (n.kind === "planned") n.deps = n.deps.map((d) => d === get(n.task).leg ? d : ownOf.get(d) ?? d);
  }
  // Nodes after everything they depend on: depth first, in the order they
  // began. Then the chains of compactions fold: a carry absorbs the leg
  // before it when that is its own task's, small, and nothing else hangs
  // from it.
  const began = (n) => n.at ?? get(n.task).created.at ?? 0;
  const sorted = [], state = new Map();
  const visit = (n) => {
    if (state.get(n.id)) return;
    state.set(n.id, 1);
    for (const d of n.deps) { const m = nodes.get(d); if (m) visit(m); }
    sorted.push(n);
  };
  for (const n of [...nodes.values()].sort((a, b) => began(a) - began(b))) visit(n);
  const uses = new Map();
  for (const n of sorted) for (const d of n.deps) uses.set(d, (uses.get(d) ?? 0) + 1);
  const kept = new Map();
  for (const n of sorted) {
    n.deps = n.deps.filter((d) => nodes.has(d));
    if (n.kind === "leg" && n.began === "carry") {
      const pd = n.deps.find((d) => kept.get(d)?.task === n.task);
      const p = pd && kept.get(pd);
      if (p && p.kind === "leg" && !p.big && !rename.has(p.id) && uses.get(p.id) === 1) {
        kept.delete(p.id);
        n.deps = [...p.deps, ...n.deps.filter((d) => d !== p.id)];
      }
    }
    kept.set(n.id, n);
  }
  // Renamed, labelled, and the pips: the compactions on the path to its head.
  const out = new Map();
  for (const n of kept.values()) {
    n.id = rename.get(n.id) ?? n.id;
    n.deps = n.deps.map((d) => rename.get(d) ?? d);
    if (n.big) n.pips = get(n.task).legs.filter((l) => l.began === "carry" && nodes.get(l.key)?.carry).length;
    n.label = n.big ? shortName(get(n.task), get) : n.past ? (n.past.n ? `${n.past.n.toLocaleString("en-NZ")} finished` : "") : n.fold ? foldLabel(get(n.task), get) : n.kind === "chip" && n.running ? n.work.name || "Background" : "";
    out.set(n.id, new Node(n));
  }
  // Projects: the connected pieces.
  const up = new Map([...out.keys()].map((k) => [k, k]));
  const find = (k) => { while (up.get(k) !== k) { up.set(k, up.get(up.get(k))); k = up.get(k); } return k; };
  for (const n of out.values()) for (const d of n.deps) if (out.has(d)) up.set(find(n.id), find(d));
  const comps = new Map();
  for (const n of out.values()) {
    const c = find(n.id);
    if (!comps.has(c)) comps.set(c, { nodes: [], tasks: new Set() });
    comps.get(c).nodes.push(n);
    comps.get(c).tasks.add(n.task);
  }
  return [...comps.values()].map((c) => {
    const ts = [...c.tasks].map(get).sort(order);
    const root = ts[0];
    // Open while anything in it runs, a server handed to Max included.
    const live = ts.some((s) => !s.done || s.work.some((w) => w.running));
    // `size`: how many tasks it stands for, its folds' included; `folded`:
    // it is folds alone, a card on the archive shelf.
    return new Project({ rootId: root.id, ids: ts.map((s) => s.id), nodes: c.nodes, live, name: shortName(root, get),
      last: Math.max(0, ...ts.map((s) => s.ended ?? 0)), size: ts.reduce((k, s) => k + (s.fold?.tasks ?? 1), 0), folded: c.nodes.every((n) => n.fold) });
  });
}

// What is behind each live chat is one mark, `past:<id>`: its finished
// agents, their calls and its own earlier legs, named by how many finished.
// So the map shows what goes on now, and its size is what is live. A click
// opens the last DAY of what a mark holds, below it (`openPast`).
const DAY = 86_400_000;
const opened = new Map(); // a live task -> since when its past is shown
export function openPast(id) {
  const p = graph.nodes.get(`past:${id}`)?.past;
  if (p) { opened.set(id, p.last - DAY); regraph(new Set(families.get(id).ids)); }
}
export function closePasts() {
  const ids = [...opened.keys()].filter((id) => families.has(id));
  opened.clear();
  if (ids.length) regraph(new Set(ids.flatMap((id) => families.get(id).ids)));
}
function behind(tasks, get, nodes, lifeOf) {
  const live = tasks.filter((s) => !s.done);
  if (!live.length) return;
  // A chat Max went on with as another is behind that one; what no live
  // task started, behind the family's first.
  const next = new Map(tasks.filter((s) => chained(s, get)).map((s) => [s.from, s]));
  const homes = new Map();
  const homeOf = (s, n = 0) => {
    if (!s.done || n > 50) return s.done ? live[0] : s;
    if (!homes.has(s.id)) { const up = next.get(s.id) ?? get(parentOf(s, get)); homes.set(s.id, up ? homeOf(up, n + 1) : live[0]); }
    return homes.get(s.id);
  };
  const into = new Map(), marks = new Map();
  for (const n of nodes.values()) {
    const s = get(n.task), home = homeOf(s);
    // When it ended: its task, or its leg, or when its call was made.
    const at = [s.done && s.ended, n.time?.[1], n.work?.at, n.at, s.created.at].find((t) => typeof t === "number");
    if (n.kind === "chip" ? n.running : n.id === s.leg && !s.done) continue;
    if (n.kind === "ring" && nodes.get(n.life)?.running) continue;
    if (at >= (opened.get(home.id) ?? Infinity)) continue;
    const id = `past:${home.id}`, m = marks.get(id) ?? marks.set(id, { home, n: 0, first: Infinity, last: 0 }).get(id);
    into.set(n.id, id);
    if (s.done && n.id === s.leg) m.n += s.fold?.tasks ?? 1;
    m.first = Math.min(m.first, typeof n.at === "number" ? n.at : at);
    m.last = Math.max(m.last, at);
  }
  for (const id of into.keys()) nodes.delete(id);
  // A mark with nothing finished in it shows only when another's line needs it.
  const needed = new Set([...nodes.values()].flatMap((n) => n.deps.map((d) => into.get(d)).filter((m) => m && marks.get(m).home.id !== n.task)));
  const markOf = (id) => { const m = marks.get(id); return m && (m.n || needed.has(id)) ? id : null; };
  const above = (home) => { for (let p = get(parentOf(home, get)); p; p = get(parentOf(p, get))) { const h = homeOf(p); if (h !== home) return markOf(`past:${h.id}`); } return null; };
  for (const n of nodes.values()) n.deps = [...new Set(n.deps.map((d) => { const m = into.get(d); return m ? markOf(m) ?? above(marks.get(m).home) : d; }).filter(Boolean))];
  for (const [id, m] of marks) {
    if (!markOf(id)) continue;
    nodes.set(id, { id, kind: "leg", task: m.home.id, life: lifeOf(m.home), line: "ink", fold: { tasks: m.n, new: false }, past: m, at: m.first, time: [m.first, m.last], deps: [above(m.home)].filter(Boolean) });
  }
}
// A fold's name: its root's, how many tasks it folds when that is more,
// and `new` while Max hasn't seen it.
const foldLabel = (t, get) => `${shortName(t, get)}${t.fold.tasks > 1 ? ` · ${t.fold.tasks}` : ""}${t.fold.new ? " · New" : ""}`;
export const cardStatus = (c) => `Finished ${ago(c.last)} ago`;

// ─── Layout: laid out again only where the shape changes ──────────────────
// A node's size, from what it is: a big node is a blob (blobs.js) in a
// BIG px box, reaching 12 px above its centre, 8 below and 21 to each side;
// its label sits to its right.
export const BIG = 64;
const BIG_REACH = { top: 12, foot: 8, side: 21 };
const SERIF = getComputedStyle(document.documentElement).getPropertyValue("--serif") || "Georgia, serif";
const SANS = getComputedStyle(document.documentElement).getPropertyValue("--sans") || "sans-serif";
const LABEL_FONT = `600 12.5px ${SERIF}`, CHIP_FONT = `12px ${SANS}`;
export const radius = (n) => (n.kind === "chip" ? (n.running ? 7.5 : 3) : n.kind === "planned" ? 4.6 : 3.4);
// The labels' widths, as measured in the fonts there are: `epoch` moves
// when a face arrives that changes them. Only what the last layout and this
// one measured is held (`fresh`, the widths measured since `layout` began).
let widths = new Map(), fresh = new Map();
let epoch = 0;
const ctx2d = document.createElement("canvas").getContext("2d");
function measure(text, font) {
  const k = font + "\n" + text;
  let w = fresh.get(k);
  if (w !== undefined) return w;
  w = widths.get(k);
  if (w === undefined) {
    if (ctx2d.font !== font) ctx2d.font = font;
    w = ctx2d.measureText(text).width;
  }
  fresh.set(k, w);
  return w;
}
// Faces that arrived: whether the map measures with any of them, and if so
// the widths forgotten.
export function remeasure(faces) {
  const fonts = `${SERIF},${SANS}`.split(",").map((f) => f.trim().replace(/^["']|["']$/g, ""));
  if (!faces.some((f) => fonts.includes(f.family.replace(/^["']|["']$/g, "")))) return false;
  widths = new Map(); fresh = new Map();
  epoch++;
  return true;
}
// How far a node reaches, from its centre: across (its label to the right)
// and along the flow, and where lines meet it.
function extent(n) {
  const r = n.big ? BIG_REACH.side : radius(n), l = n.label;
  const lw = l ? measure(l, n.big ? LABEL_FONT : CHIP_FONT) + 7 : 0;
  return { r, big: !!n.big, lo: r + 3, hi: r + 3 + lw, along: n.big ? 2 * BIG_REACH.side - 6 : 2 * r + (l ? 4 : 0),
    top: n.big ? BIG_REACH.top : r + 2, foot: n.big ? BIG_REACH.foot : r + 3,
    now: (!!n.big && (n.kind !== "planned" || !!n.solid)) || (n.kind === "chip" && n.running),
    planned: n.kind === "planned" && !n.solid };
}

export let positions = new Map();   // id -> {x, y, w, h, top}: its box laid out; its centre is (x + w / 2, y + top)
export const shown = new Map();       // id -> {x, y, w, h, top}: drawn now (tweened)
export let routes = new Map();      // "from>to" -> {P, W, gaps: [{over, P, W}], colour, dashed}: an edge's line, laid out in its project's own frame (its layout's `dx` to the left of where it sits and `y0` below), with the pieces of the lines over it where they cross
export const centre = (p) => ({ x: p.x + p.w / 2, y: p.y + p.top });
let shape = [];
export const laid = new Map();      // a project's input's version -> it laid out (layout.js's `project`), with its `boxes` where it sits
// A project's nodes, as layout.js takes them, kept for the project and the
// widths they were measured in. A leg still
// going has no end (`time: [began, null]`), so its layout is a function of
// the project's graph alone: nothing in it moves with the clock.
const inputs = new WeakMap();
function input(c) {
  let m = inputs.get(c);
  if (m?.epoch === epoch) return m;
  const ns = c.nodes.map((n) => ({ id: n.id, deps: n.deps, ...extent(n), time: n.time, kind: n.kind,
    light: n.kind === "chip" || n.kind === "ring", life: n.life, line: n.line, end: n.end, old: n.old, solid: n.solid, fork: n.kind === "leg" && n.fork }));
  inputs.set(c, m = { epoch, ns });
  return m;
}
export const nodesOf = (c) => input(c).ns;

// Projects are laid out off the page's thread, by a few workers
// (layout-worker.js), so a big project's layout never holds up a frame.
// Each worker answers in the order it was asked; a project goes to the one
// that laid it last, which keeps its composition and the last of it that
// crossed (layout.js's `toldInput`), or else to the one with the fewest
// nodes still to lay, and a version of a project already being laid is
// asked for once. A worker that throws, dies, or gives no answer in HUNG ms
// fails everything it holds, and the next project asked of it gets a new
// one, told it whole. A project whose layout failed, there or as the page
// took the answer in, is asked for whole once more, so the map heals.
const HUNG = 60_000;
const POOL = Math.max(1, Math.min(4, (navigator.hardwareConcurrency ?? 2) - 1));
const workers = [];
// Each project shown, by its root: its nodes now (`ns`) and their version
// (`v`, new as they change, and never one another project's had), the change since the version before when
// that was what its worker last heard (`d`), its worker (`s`) and the
// nodes it told it last with their version (`told`), its newest layout heard
// or drawn from those kept (`l`), and the version asked for last (`asked`) with that layout landing (`landing`).
const projects = new Map();
let versions = 0;
function worker(i) {
  const w = new Worker(new URL("./layout-worker.js", import.meta.url), { type: "module" });
  const s = { w, jobs: [], size: 0, due };
  let timer = null;
  // HUNG ms from now for its next answer, in two halves: of a page that slept
  // only the first runs out at once, before what it missed is heard.
  function due() {
    clearTimeout(timer);
    if (s.jobs.length) timer = setTimeout(() => { timer = setTimeout(() => failed(`no answer in ${HUNG / 1000} s`), HUNG / 2); }, HUNG / 2);
  }
  function failed(what) {
    clearTimeout(timer);
    w.onmessage = null;
    w.terminate();
    workers[i] = null;
    for (const j of s.jobs) j.no(new Error(`the worker laying it out failed: ${what}`));
  }
  w.onmessage = (e) => {
    if (e.data.unkept) return fail("keeping a layout for the next open", e.data.unkept);
    if (e.data.toldMisplaced) return fail("laying out the map, which drew some dots on their block's top row", e.data.toldMisplaced);
    const j = s.jobs.shift();
    s.size -= j.size;
    due();
    j.ok(e.data);
  };
  // An error event without a message is the worker's module failing to load.
  w.onerror = (e) => { e.preventDefault(); failed(`${e.message || "it failed to load"}${e.filename ? ` (${e.filename}:${e.lineno})` : ""}`); };
  w.onmessageerror = () => failed("its answer could not be read");
  return s;
}
// The project's nodes now, a new version when they changed.
function versioned(id, ns) {
  let r = projects.get(id);
  if (!r) projects.set(id, (r = { ns: null, v: null, d: null, s: null, told: null, l: null, asked: null, landing: null }));
  if (r.ns === ns) return r;
  const d = r.ns && toldInput(r.ns, ns);
  if (d && !d.put.length && !d.gone.length && !d.keys) { r.ns = ns; return r; }
  r.d = d && r.told?.ns === r.ns ? d : null;
  r.ns = ns;
  r.v = ++versions;
  return r;
}
// Its layout, laid by its worker; whole again, once, when that fails.
function lay(id, r) {
  const v = r.v;
  if (r.asked === v) return r.landing;
  r.asked = v;
  r.landing = ask(id, r).catch((e) => {
    fail("laying out a project of the map, which is asked for again whole", e);
    return ask(id, r);
  });
  r.landing.catch(() => { if (r.asked === v) r.asked = null; });
  return r.landing;
}
// Its worker asked for its layout from what changed since it told it last,
// and the answer taken in. Nothing told is counted on after a failure.
// Each landing is measured (`layout ROOT: N of M dots and lines posted`).
async function ask(id, r) {
  try {
    for (let i = 0; i < POOL; i++) workers[i] ??= worker(i);
    const s = r.s && workers.includes(r.s) ? r.s : workers.reduce((a, b) => (b.size < a.size ? b : a));
    const was = s === r.s ? r.told : null, size = r.ns.length, t0 = performance.now();
    s.w.postMessage({ id, v: r.v, on: was?.v ?? null, mark: r.l?.mark ?? null, ...(was ? r.d ?? toldInput(was.ns, r.ns) : toldInput([], r.ns)) });
    Object.assign(r, { s, told: { ns: r.ns, v: r.v }, d: null });
    const d = await new Promise((ok, no) => {
      s.jobs.push({ size, ok, no });
      s.size += size;
      if (s.jobs.length === 1) s.due();
    });
    r.l = heardLayout(r.l, d);
    measured(`layout ${id}: ${carried(d)} of ${r.l.at.size + r.l.lines.length} dots and lines posted`, t0);
    return r.l;
  } catch (e) {
    r.told = null;
    throw e;
  }
}
// `run` is called when a project already drawn lays out differently.
let relaid = () => {};
export function whenRelaid(run) { relaid = run; }
// A project drawn from a layout kept, laid by its worker too, so the first
// change to it crosses as what it changed. The same nodes lay out the same,
// so what was drawn stands; should it not, what the worker laid is drawn.
async function layKept({ id, r, v, l }) {
  if (r.v !== v || projects.get(id) !== r) return;
  const now = await lay(id, r);
  if (now.mark === l.mark || r.v !== v || projects.get(id) !== r) return;
  fail("drawing a project from its kept layout, so it is drawn again", new Error(`the project ${id} was kept in one layout and lays out in another`));
  r.v = ++versions;
  await relaid();
}

// Each project laid out on its own, and again only when its input changes. Projects sit side
// by side in the order they began, PROJECT px apart, their present rows on
// one line, y = 0. Finished projects' cards shelve below.
// Null when nothing would move; otherwise the layouts it `waits` for,
// biggest first, `ready` once they have landed, and then `place()` puts
// everything where it goes, unless a later call has been made since: the
// map never shows a layout older than one it showed.
const PROJECT = 56, CARD_H = 34, NEW_ROOM = 26;
let asked = 0;
export function layout() {
  const gen = ++asked;
  widths = fresh; fresh = new Map();
  const parts = graph.comps.map((c) => {
    if (c.folded) {
      // A card Max hasn't seen keeps NEW_ROOM px clear for its `new` (map.css).
      const w = Math.min(240, Math.max(120, measure(c.name, `500 13px ${SERIF}`) + 34)) + (graph.nodes.get(c.rootId)?.fold?.new ? NEW_ROOM : 0);
      return { c, sig: `card ${c.rootId} ${Math.round(w)}`, w };
    }
    const { ns } = input(c), r = versioned(c.rootId, ns);
    return { c, ns, r, sig: r.v };
  });
  const sigs = [...parts.map((p) => p.sig), windowSize.w > 760];
  if (sigs.length === shape.length && sigs.every((s, i) => s === shape[i])) return null;
  const was = new Map(laid), landed = new Map(), kept = [];
  if (laidBefore.size) for (const p of parts) if (!p.c.folded && !was.has(p.sig)) {
    const l = laidBefore.get(JSON.stringify(p.ns));
    if (!l) continue;
    was.set(p.sig, l);
    p.r.l = l;
    kept.push({ id: p.c.rootId, r: p.r, v: p.r.v, l });
  }
  const missing = parts.filter((p) => !p.c.folded && !was.has(p.sig)).sort((a, b) => b.ns.length - a.ns.length);
  const ready = Promise.all(missing.map(async (p) => landed.set(p.sig, await lay(p.c.rootId, p.r))));
  return { waits: missing.length > 0, ready, place: () => gen === asked && place(parts, sigs, was, landed, kept) };
}
function place(parts, sigs, was, landed, kept) {
  shape = sigs;
  keepOnly(parts.filter((p) => !p.c.folded).map((p) => p.c.rootId));
  laidBefore.clear();
  // Once these are drawn.
  if (kept.length) setTimeout(() => { for (const k of kept) layKept(k).catch((e) => fail("laying out again a project drawn from its kept layout", e)); });
  laid.clear();
  positions = new Map();
  routes = new Map();
  let x = 0, y1 = 0;
  for (const p of parts) {
    if (p.c.folded) continue;
    const l = was.get(p.sig) ?? landed.get(p.sig);
    laid.set(p.sig, l);
    // Its boxes where it sits, dx to the right of its own frame and y0 up
    // (its frame counts rows from its top, and its present row sits at y0),
    // kept while it sits there; its lines are in its own frame, so they are
    // drawn once wherever it sits.
    const dx = x - l.x0;
    if (l.dx !== dx) {
      l.dx = dx;
      l.boxes = p.ns.map((n) => { const q = l.at.get(n.id), r = n.lo - 3; return [n.id, { x: q.x + dx - r, y: q.y - l.y0 - n.top, w: 2 * r, h: n.top + n.foot, top: n.top }]; });
    }
    for (const [id, b] of l.boxes) positions.set(id, b);
    for (const [k, r] of l.lines) routes.set(k, r);
    y1 = Math.max(y1, l.y1 - l.y0);
    x = l.x1 + dx + PROJECT;
  }
  // The archive: its cards, most recently finished first, on shelves below.
  const cards = parts.filter((p) => p.c.folded).sort((a, b) => b.c.last - a.c.last);
  const room = Math.max(360, windowSize.w - 40);
  // Shelved just below the fold of the first framing, which puts the present row two thirds down.
  let cx = 0, cy = Math.max(y1 + 80, windowSize.h / 3 + 40);
  for (const p of cards) {
    if (cx && cx + p.w > room) { cx = 0; cy += CARD_H + 14; }
    positions.set(p.c.rootId, { x: cx, y: cy, w: p.w, h: CARD_H, top: CARD_H / 2, card: true });
    cx += p.w + 14;
  }
  return true;
}
// The layouts this build laid on this device (kept.js, kept by the worker
// that laid each), by their input as JSON, for the first placing to take
// rather than lay again.
// Those of projects the map stops showing are dropped as it stops.
const laidBefore = new Map();
keptLayouts().then((ls) => { if (!shape.length) for (const [sig, l] of ls) laidBefore.set(sig, l); },
  (e) => fail("reading the layouts this device kept, so this open lays them again", e));
let keptIds = null;
function keepOnly(ids) {
  const key = ids.join();
  if (key === keptIds) return;
  keptIds = key;
  for (const s of workers) s?.w.postMessage({ keep: ids });
  for (const id of projects.keys()) if (!ids.includes(id)) projects.delete(id);
  keepOnlyLayouts(new Set(ids)).catch((e) => fail("dropping the layouts the map no longer shows", e));
}
// The fonts the labels are measured in, found while the view is on its way:
// the first measure of each can take a while.
setTimeout(() => { for (const f of [LABEL_FONT, CHIP_FONT, `500 13px ${SERIF}`]) measure("Harness", f); });
