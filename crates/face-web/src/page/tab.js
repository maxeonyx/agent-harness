import { fail } from "./base.js";
import { render } from "./draw.js";
import { liveArrived } from "./log.js";
import { holding, restoreLocal } from "./compose.js";
import { viewArrived } from "./main.js";
import * as liveness from "./liveness.js";

// ─── This tab: a replica on the substrate ────────────────────────────────────
// The tab is the wasm build of harness-face-tab: its own records, kept in
// IndexedDB until the brain's standing covers them, and its replica of the
// rows the brain derives for it. This script is glue: the DOM, the link and
// IndexedDB. Whatever the tab says is parsed into core's facts by the wasm,
// stored, and only then shipped; what became of it is read off the tab's
// standing in a later view, so a refusal shows here, where it was made.

// The build this tab runs, `/page/<build>/`: the one its document named,
// which a relaunch onto a new build does not change, and whose scripts no
// longer read the rows the new one sends. The face says which build it
// serves (`can.build`); a tab on another reloads onto it once nothing would
// be lost or cut off: nothing `holding` in the box, every record the brain's,
// and Max not typing (a key in the last 10 s), or not looking. A focused box
// alone is no reason to wait: an open card focuses it, and the card and the
// words in it come back after the reload.
const build = new URL(".", import.meta.url).pathname.split("/").at(-2);
let stale = null;
let typedAt = 0;
addEventListener("input", () => { typedAt = Date.now(); }, true);
function reloadIfIdle() {
  const typing = !document.hidden && Date.now() - typedAt < 10_000;
  if (!typing && !holding() && tab?.settled()) location.reload();
}

// The face's wiring. Read again each time the tab links, since a brain that
// was checking a build (`checking`, its commit) holds what Max sends until one opens.
export let can = { dictation: false, sample: false, checking: null, build: null };
const wire = () => fetch("/wiring", { cache: "no-store" }).then((r) => r.json()).then((c) => {
  can = c;
  if (c.build && c.build !== build) stale ??= setInterval(reloadIfIdle, 2000);
  render();
});
wire();

const enc = new TextEncoder(), dec = new TextDecoder();
let wasm = null;
// One call into the tab: `input` (a string or bytes) in its I/O buffer,
// the export's JSON output back.
function tabCall(name, input, ...args) {
  if (input !== undefined) {
    const bytes = typeof input === "string" ? enc.encode(input) : input;
    const at = wasm.io(bytes.length);
    new Uint8Array(wasm.memory.buffer, at, bytes.length).set(bytes);
  }
  const ret = wasm[name](...args);
  const out = new Uint8Array(wasm.memory.buffer, wasm.io_ptr(), wasm.io_len());
  return { ret, out: out.length ? JSON.parse(dec.decode(out)) : null };
}
// What names a value in the facts: its digest, as the core computes it.
export const digest = (text) => tabCall("digest", text).out;

// IndexedDB: every replica's records this browser holds, by time (the
// newest stays when the brain has covered it, marked `covered`), and
// beside them, under `refused:<time>` and in no replica, each record the
// brain refused that is held until Max deals with it (`holdRefused`). The
// store is the one owner of what this browser holds: every tab reads it,
// and nothing is shown as held until a write to it has finished.
const db = new Promise((ok, fail) => {
  const open = indexedDB.open("harness-tabs", 2);
  open.onupgradeneeded = (e) => {
    // An older layout is dropped: the brain holds every record it took.
    if (e.oldVersion) open.result.deleteObjectStore("records");
    open.result.createObjectStore("records", { keyPath: "at" }).createIndex("replica", "replica");
  };
  open.onsuccess = () => ok(open.result);
  open.onerror = () => fail(open.error);
});
const done = (tx) => new Promise((ok, fail) => { tx.oncomplete = ok; tx.onerror = tx.onabort = () => fail(tx.error); });
async function loadReplica(replica) {
  const store = (await db).transaction("records").objectStore("records");
  const req = store.index("replica").getAll(replica);
  return request(req);
}
async function replicasHeld() {
  const req = (await db).transaction("records").objectStore("records").index("replica").getAllKeys();
  const keys = await new Promise((ok, fail) => { req.onsuccess = () => ok(req.result); req.onerror = () => fail(req.error); });
  return [...new Set(keys.map((at) => at.split(".")[0]))];
}
const request = (r) => new Promise((ok, fail) => { r.onsuccess = () => ok(r.result); r.onerror = () => fail(r.error); });
async function forget(replica) {
  const tx = (await db).transaction("records", "readwrite");
  const store = tx.objectStore("records");
  for (const at of await new Promise((ok) => { const r = store.index("replica").getAllKeys(replica); r.onsuccess = () => ok(r.result); })) store.delete(at);
  await done(tx);
}

// A replica: a tab's handle in the wasm and its link to the brain. `link`
// hears the link's traffic: the main tab's is the page's liveness.
const unheard = { received() {}, sent() {}, dropped() {} };
class Replica {
  constructor(id, handle, onView, link, covered) { this.id = id; this.h = handle; this.onView = onView; this.link = link; this.covered = covered; this.ws = null; this.waiting = []; this.flushing = Promise.resolve(); }
  static async open(id, onView, link = unheard) {
    const entries = await loadReplica(id);
    const { ret, out } = tabCall("open", JSON.stringify({ replica: id, records: entries.map((e) => e.record) }));
    if (ret === 0xffffffff) throw new Error(out.error);
    return new Replica(id, ret, onView, link, new Set(entries.filter((e) => e.covered).map((e) => e.at)));
  }
  // What the brain made of each record not yet known covered: "pending",
  // "included" or `{ refused }`.
  uncovered() {
    return this.records().filter((r) => !this.covered.has(r.at)).map((record) => ({ record, status: this.status(Number(record.at.split(".")[1])) }));
  }
  // Make the tab's writes durable, in order, in one transaction with
  // `also`: entries put (`{ put }`) or removed (`{ drop }`) with them. A
  // write that fails, or has not finished in 10 s, leaves a record in the
  // tab that this browser may not hold: from then on the replica ships
  // nothing, so that record never reaches the brain, and each later `keep`
  // returns why, so what is typed stays where it was typed, saying it was
  // not kept, until the page is reloaded. A write that hangs still settles
  // its promise only when the store does, so whoever waits on it (a lock)
  // waits until the reload ends it.
  persist(also = []) {
    if (this.broken) return Promise.reject(this.broken);
    const writes = tabCall("writes", undefined, this.h).out;
    if (!writes.length && !also.length) return this.flushing;
    const broke = (e) => { this.broken ??= new Error(`this tab could not store what was said in it (${e?.message ?? e}); reload the page`); };
    this.flushing = this.flushing.then(async () => {
      const tx = (await db).transaction("records", "readwrite");
      const store = tx.objectStore("records");
      // All or none: a put that throws must not leave the rest to commit.
      try {
        for (const a of also) if (a.put) store.put(a.put); else store.delete(a.drop);
        for (const w of writes) {
          if (w.Put) store.put({ at: w.Put.at, replica: this.id, record: w.Put });
          else store.delete(w.Drop);
        }
      } catch (e) {
        tx.abort();
        throw e;
      }
      const late = setTimeout(() => broke("it did not finish in 10 s"), 10_000);
      try { await done(tx); } finally { clearTimeout(late); }
    }).catch((e) => {
      broke(e);
      throw this.broken;
    });
    return this.flushing;
  }
  // Only the replica's newest link speaks for it: one it has replaced,
  // by a relink or a reconnect, is closed as it opens and heard no more.
  connect() {
    const ws = this.ws = new WebSocket(`wss://${location.host}/link?replica=${this.id}`);
    ws.onopen = () => {
      if (this.ws !== ws) return ws.close();
      this.link.received();
      this.shipUnsent();
      if (this === tab) wire();
    };
    ws.onmessage = (m) => {
      if (this.ws !== ws) return;
      this.link.received();
      if (!m.data) return; // the brain's keepalive
      const before = this.uncovered().filter((r) => r.status === "pending").map((r) => r.record);
      const { out } = tabCall("down", m.data, this.h);
      if (out.error) return fail("reading a message from the brain", out.error);
      if (out.live) return liveArrived(out.live.live);
      const fresh = m.data.startsWith('{"View"');
      // As the brain covers a record: one it refused that is held until
      // Max deals with it gets its own entry, in the same transaction that
      // drops it from the replica; the newest, which the replica keeps, is
      // marked covered, so it is neither shown as waiting nor held again.
      const kept = new Set(this.records().map((r) => r.at));
      const also = before.flatMap((record) => {
        const s = this.status(Number(record.at.split(".")[1]));
        if (s === "pending") return [];
        const out = s.refused && holders.some((f) => f(record)) ? [{ put: { at: `refused:${record.at}`, record, why: s.refused } }] : [];
        if (kept.has(record.at)) { this.covered.add(record.at); out.push({ put: { at: record.at, replica: this.id, record, covered: true } }); }
        return out;
      });
      // What the brain sends only drops records it holds; a failed write
      // has made the replica stop shipping, and the next `keep` says why.
      this.persist(also).catch(() => {});
      this.waiting = this.waiting.filter((w) => {
        const s = this.status(w.n);
        if (s === "pending") return true;
        w.ok(s === "included" ? null : s.refused);
        return false;
      });
      this.onView?.(fresh);
    };
    ws.onclose = () => { this.link.dropped(); if (this.ws === ws) { setTimeout(() => this.reconnect(ws), 1000); } };
  }
  // Behind a login such as Cloudflare Access, a link that drops may be a
  // session that expired: the login redirects the brain's requests away.
  // Then reload, so the page goes through the login; otherwise link again.
  async reconnect(dropped) {
    const probe = await fetch("/wiring", { redirect: "manual", cache: "no-store" }).catch(() => null);
    if (probe?.type === "opaqueredirect" || probe?.status === 401 || probe?.status === 403) return location.reload();
    if (this.ws === dropped) this.connect();
  }
  // Link afresh, without waiting for the old link to be seen to drop.
  relink() { const old = this.ws; old.onclose = null; this.connect(); old.close(); }
  close() { const ws = this.ws; this.ws = null; ws?.close(); tabCall("close", undefined, this.h); }
  shipUnsent() {
    const { out } = tabCall("unsent", undefined, this.h);
    if (out.restored) return restored(this);
    for (const up of out.ups) this.send(up);
  }
  send(up) { if (this.broken) return; this.ws?.send(JSON.stringify(up)); this.link.sent(); }
  status(n) { return tabCall("status", undefined, this.h, n).out; }
  view() { return tabCall("view", undefined, this.h).out; }
  next() { return tabCall("next", undefined, this.h).out; }
  records() { return tabCall("records", undefined, this.h).out; }
  settled() { return wasm.settled(this.h) === 1; }
  // Say a batch: stored, then shipped. Resolves with null once the brain
  // includes it, or with why it refused it; until then it is pending.
  async say(batch) {
    const kept = await this.keep(batch);
    return kept.error ?? kept.included;
  }
  // Say a batch, resolving once it is stored in this browser, with the
  // promise of what the brain makes of it. `also` is stored with it.
  async keep(batch, also = []) {
    if (this.broken) return { error: this.broken.message };
    const { out } = tabCall("say", JSON.stringify(batch), this.h, Date.now());
    if (out.error) { fail(`saying facts ${JSON.stringify(batch.facts)}`, out.error); return { error: out.error }; }
    await this.persist(also);
    if (this.ws?.readyState === WebSocket.OPEN) this.send(out.up);
    return { included: new Promise((ok) => this.waiting.push({ n: out.n, ok })) };
  }
}

// Which records, if the brain refuses them, this browser holds until Max
// deals with them: each a test of a record.
const holders = [];
export function holdRefused(f) { holders.push(f); }

// What this browser holds, read from its store: the records of every
// replica, open or closed, that the brain has not yet covered, and the
// refused ones held, each `{ at, record }` (and `why`, if refused).
export async function stored() {
  const all = await request((await db).transaction("records").objectStore("records").getAll());
  const waiting = [], refused = [];
  for (const e of all) {
    if (e.replica && !e.covered) waiting.push({ at: e.at, record: e.record });
    else if (e.at.startsWith("refused:")) refused.push({ at: e.at.slice(8), record: e.record, why: e.why });
  }
  return { waiting, refused };
}
// A refused record Max has dealt with: let go of it.
export async function letGo(at) {
  const tx = (await db).transaction("records", "readwrite");
  tx.objectStore("records").delete(`refused:${at}`);
  await done(tx);
}

// This tab's replica: kept in sessionStorage across reloads, and held by a
// Web Lock, so a duplicated tab (which copies sessionStorage) becomes a
// replica of its own. A replica is per tab per brain: IndexedDB is per origin.
const mintReplica = () => [...crypto.getRandomValues(new Uint8Array(8))].map((b) => b.toString(16).padStart(2, "0")).join("");
function hold(id) {
  return new Promise((ok) => navigator.locks.request(`replica:${id}`, { ifAvailable: true }, (lock) => {
    ok(!!lock);
    return lock ? new Promise(() => {}) : null;
  }));
}
export let tab = null;
export async function boot() {
  wasm = (await WebAssembly.instantiateStreaming(fetch(new URL("tab.wasm", import.meta.url)))).instance.exports;
  let id = sessionStorage.getItem("replica");
  if (!id || !(await hold(id))) { do id = mintReplica(); while (!(await hold(id))); }
  sessionStorage.setItem("replica", id);
  tab = await Replica.open(id, viewArrived, liveness);
  restoreLocal();
  tab.connect();
  adoptOrphans();
  setInterval(adoptOrphans, 3000);
}
// A phone that slept, or moved between networks, can come back with a link
// that looks open while nothing reaches it. Back after a while, the page
// links afresh rather than trust it.
let hiddenAt = 0;
addEventListener("visibilitychange", () => {
  if (document.hidden) {
    hiddenAt = Date.now();
    if (stale) reloadIfIdle();
  } else if (tab?.ws && Date.now() - hiddenAt > 30_000) tab.relink();
});
// A closed tab's replica, whose lock is free: ship what it had not, then
// forget it, so nothing typed in a tab that was closed offline is lost.
// Looked for while the tab is open, since another tab may close at any
// time. What the brain refused of it is held (`holdRefused`) in the write
// before it is forgotten.
const adopted = new Set();
export const replicas = () => [tab, ...adopted].filter(Boolean);
let adopting = false;
async function adoptOrphans() {
  if (adopting) return;
  adopting = true;
  try {
    for (const id of await replicasHeld()) {
      if (id === tab.id || [...adopted].some((r) => r.id === id) || !(await hold(id))) continue;
      const orphan = await Replica.open(id, () => {
        if (!orphan.settled() || !adopted.delete(orphan)) return;
        orphan.persist().then(() => { orphan.close(); return forget(id); }, () => {});
      });
      adopted.add(orphan);
      orphan.connect();
    }
  } finally { adopting = false; }
}
// The brain holds more of this replica than this browser does: its storage
// was restored or lost. It goes on as a new replica.
async function restored(replica) {
  if (replica !== tab) { adopted.delete(replica); replica.close(); return forget(replica.id); }
  tab.close();
  await forget(tab.id);
  let id; do id = mintReplica(); while (!(await hold(id)));
  sessionStorage.setItem("replica", id);
  tab = await Replica.open(id, viewArrived, liveness);
  tab.connect();
}

// Max's facts, in one record at this tab. `facts` may be a function of the
// record's time, `replica.n`, which names what the record creates
// (`${at}.0`). Values are the texts the facts name. Resolves with null once
// included, or the brain's reason for refusing it.
export async function act(facts, values = []) {
  const kept = await keep(facts, values);
  return kept.error ?? kept.included;
}
// The same, resolving once the record is stored in this browser, before it
// reaches the brain: `{ included }`, the promise `act` resolves with, or
// `{ error }`.
// `also` is stored in the same write (see `persist`).
export async function keep(facts, values = [], also = []) {
  if (!tab) return { error: "this tab has not started" };
  const at = tab.next();
  const made = typeof facts === "function" ? facts(at) : facts;
  return tab.keep({ values, facts: Array.isArray(made) ? made : [made] }, also);
}

