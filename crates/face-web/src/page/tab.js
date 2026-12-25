import { fail } from "./base.js";
import { render } from "./draw.js";
import { liveArrived, liveHeld, liveReset } from "./log.js";
import { wanted } from "./card.js";
import { holding, restoreLocal } from "./compose.js";
import { viewArrived } from "./main.js";
import * as liveness from "./liveness.js";
import { build, connection, done, keepRows, rowsAtOpen } from "./kept.js";
import { now, waker } from "./clock.js";
import { count, measuresWasm, staged } from "./health.js";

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
// alone is no reason to wait: an open card focuses it, and the card, the words
// in it and his place come back after the reload (`left`, camera.js). A name
// or a search he is typing would not, so it waits while he is in one. Asked again as each of those can
// change: as the brain answers, as Max stops typing, and as the page hides. A
// page an agent built, open before him (closeup.js), would begin again, so it
// waits on that too, asked again every 10 s.
let stale = false;
let typedAt = -Infinity;
addEventListener("input", () => { typedAt = now(); }, true);
const askAgain = waker(reloadIfIdle);
function reloadIfIdle() {
  if (!stale) return;
  const typing = !document.hidden && now() - typedAt < 10_000;
  const framed = !document.hidden && !!document.querySelector(".closeup iframe");
  askAgain.set(typing ? typedAt + 10_000 : framed ? now() + 10_000 : Infinity);
  if (!typing && !document.activeElement?.matches("input, [contenteditable]") && !holding() && !framed && tab?.settled()) location.reload();
}

// The face's wiring. Read again each time the tab links, since a brain that
// was checking a build (`checking`, its commit) holds what Max sends until one opens.
// A brain that resumes links (`hold`) is told first what the tab holds; a link
// made before it was heard, or to a brain rolled back, gets a whole view. A
// brain that cuts what it sends to what the tab shows (`focus`) is told that
// as the tab links and as it changes; one that does not sends everything.
// One that folds finished work (`folds`) sends a folded root's summary in
// place of its rows to a tab that links with `&folds`, and takes `Shown`.
// One that sends a task's trail in runs (`trail`) reads what this tab says it
// holds; one of a build before can't, and is asked for everything, as text,
// until this tab reloads onto its build. One that deflates (`deflate`) sends
// a tab that links with `&deflate` its messages in binary frames.
export let can = { dictation: false, checking: null, build: null, hold: false, focus: false, folds: false, trail: false, deflate: false };
const wire = () => fetch("/wiring", { cache: "no-store" }).then((r) => r.json()).then((c) => {
  if (c.build && c.build !== build) { stale = true; reloadIfIdle(); }
  if (JSON.stringify(c) === JSON.stringify(can)) return; // drawing an open card again lays out its whole log
  can = c;
  render();
});
const wired = wire().catch(() => {});

// A socket to `path`, given to `hear` as each is made. A connection can be
// taken and never answered (WSL's from Windows, a phone between networks),
// and the browser waits half a minute on it. One not open by its deadline is
// closed, since the browser opens one socket at a time to a host, and another
// made, with twice as long: a slow network gets the time it needs, and the
// next socket at least twice what this one took. No more than SLOW, which is
// also how long he waits when a network that was gone is back and the device
// doesn't say so (`online`).
const SLOW = 10_000;
let patience = 3000;
export function dial(path, hear) {
  const ws = new WebSocket(`${location.protocol.replace("http", "ws")}//${location.host}${path}`), from = performance.now(), done = new AbortController();
  ws.binaryType = "arraybuffer";
  hear(ws);
  const again = () => {
    if (ws.readyState !== WebSocket.CONNECTING) return;
    count("sockets made again: never answered");
    done.abort();
    ws.onclose = null;
    ws.close();
    dial(path, hear);
  };
  const late = setTimeout(() => { patience = Math.min(2 * patience, SLOW); again(); }, patience);
  done.signal.addEventListener("abort", () => clearTimeout(late));
  ws.addEventListener("open", () => { patience = Math.min(Math.max(3000, 2 * (performance.now() - from)), SLOW); done.abort(); });
  ws.addEventListener("close", () => done.abort());
  addEventListener("online", again, { signal: done.signal });
}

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
// What the call wrote, as it is, until the next call: text, or its bytes.
function tabBytes(name, handle, small) {
  wasm[name](handle, small);
  const out = new Uint8Array(wasm.memory.buffer, wasm.io_ptr(), wasm.io_len());
  return small ? out : dec.decode(out);
}
// What names a value in the facts: its digest, as the core computes it.
export const digest = (text) => tabCall("digest", text).out;

// IndexedDB: every replica's records this browser holds, by time.
const db = connection("harness-tabs", (d, held) => {
  // An older layout is dropped: the brain holds every record it took.
  if (held) d.deleteObjectStore("records");
  d.createObjectStore("records", { keyPath: "at" }).createIndex("replica", "replica");
}, 2);
async function loadReplica(replica) {
  const store = (await db()).transaction("records").objectStore("records");
  const req = store.index("replica").getAll(replica);
  return new Promise((ok, fail) => { req.onsuccess = () => ok(req.result.map((r) => r.record)); req.onerror = () => fail(req.error); });
}
async function replicasHeld() {
  const req = (await db()).transaction("records").objectStore("records").index("replica").getAllKeys();
  const keys = await new Promise((ok, fail) => { req.onsuccess = () => ok(req.result); req.onerror = () => fail(req.error); });
  return [...new Set(keys.map((at) => at.split(".")[0]))];
}
async function forget(replica) {
  const tx = (await db()).transaction("records", "readwrite");
  const store = tx.objectStore("records");
  for (const at of await new Promise((ok) => { const r = store.index("replica").getAllKeys(replica); r.onsuccess = () => ok(r.result); })) store.delete(at);
  await done(tx);
}

// A replica: a tab's handle in the wasm and its link to the brain. `link`
// hears the link's traffic: the main tab's is the page's liveness.
const unheard = { received() {}, sent() {}, dropped() {} };
// How often a tab keeps the rows that changed, at most: the store need only
// hold them at the next open, and the brain's answer to that open sends
// every row it lags in.
const KEEP_EVERY = 5000;
// What a weak network's uplink takes, in bytes a ms (240 kbit/s): what waits
// on something this page sent allows it this pace.
export const UPLINK = 30;
class Replica {
  constructor(id, handle, onView, link) {
    this.id = id; this.h = handle; this.onView = onView; this.link = link; this.ws = null; this.waiting = []; this.writes = []; this.unwritten = false; this.flushing = Promise.resolve(); this.keeping = null; this.keptOnce = false;
    this.frames = []; this.stated = 0; this.asked = null; this.brought = false; this.out = 0; this.heardOut = 0; this.asking = 0; this.unread = 0; this.unreadAt = 0; this.current = false;
  }
  // `rows`: the rows this device kept (kept.js `keptRows`), which the tab
  // holds and says it holds as it links. Rows the wasm cannot read are not
  // held.
  static async open(id, onView, link = unheard, rows = null) {
    const records = await loadReplica(id);
    const opening = (r) => {
      // Each piece written straight into the tab's buffer: one string of
      // the kept rows here would be megabytes more for the collector. The
      // rows are bytes, copied as they are; the text around them takes at
      // most 3 bytes a UTF-16 unit.
      /** @type {(string | Uint8Array)[]} */
      const pieces = [JSON.stringify({ replica: id, records }).slice(0, -1) + ',"kept":'];
      if (r) {
        pieces.push(`{"as_of":${JSON.stringify(r.as_of)},"rows":{`);
        r.keys.forEach((k, i) => pieces.push(i ? `,${k}:` : `${k}:`, r.rows[i]));
        pieces.push("}}");
      } else pieces.push("null");
      pieces.push("}");
      const room = pieces.reduce((n, p) => n + (typeof p === "string" ? 3 * p.length : p.byteLength), 0);
      const at = wasm.io(room), io = new Uint8Array(wasm.memory.buffer, at, room);
      let len = 0;
      for (const p of pieces) {
        if (typeof p === "string") len += enc.encodeInto(p, io.subarray(len)).written;
        else { io.set(p, len); len += p.byteLength; }
      }
      return tabCall("open", undefined, len);
    };
    let { ret, out } = staged("opening the replica", () => opening(rows));
    if (ret === 0xffffffff && rows) {
      fail("opening on the rows kept from the last open, so this open waits for all the brain's", out.error);
      rows = null;
      ({ ret, out } = opening(null));
    }
    if (ret === 0xffffffff) throw new Error(out.error);
    const replica = new Replica(id, ret, onView, link);
    replica.held = rows !== null; // it holds rows before the brain's arrive
    return replica;
  }
  // Keep the rows that changed for the next open (kept.js): the first time
  // at once, so a tab closed soon after it opened cold leaves its rows, then
  // at most once every KEEP_EVERY ms, all that changed meanwhile together.
  keep() {
    if (this.keeping !== null || this !== tab) return;
    this.keeping = setTimeout(() => this.keepChanged(), this.keptOnce ? KEEP_EVERY : 0);
  }
  // What changed since the last write, read from the tab now: its output is
  // fields split by U+001E (no JSON holds one), a header, then each row's
  // key and bytes, no bytes for a row gone. Each row is copied out of the
  // tab's memory as bytes, decoded never.
  async keepChanged() {
    this.keeping = null;
    this.keptOnce = true;
    if (this !== tab) return;
    wasm.keep(this.h);
    const len = wasm.io_len(), out = new Uint8Array(wasm.memory.buffer, wasm.io_ptr(), len);
    if (!len) return;
    const end = (from) => { const i = out.indexOf(0x1e, from); return i < 0 ? len : i; };
    let i = end(0);
    const { as_of, fresh } = JSON.parse(dec.decode(out.subarray(0, i))), set = [], gone = [];
    while (i < len) {
      const k = end(i + 1), r = end(k + 1), key = dec.decode(out.subarray(i + 1, k));
      if (r > k + 1) set.push([key, out.slice(k + 1, r)]);
      else gone.push(key);
      i = r;
    }
    try {
      await keepRows({ as_of, fresh, set, gone });
    } catch (e) {
      fail("keeping the rows for the next open", e);
    }
  }
  // Make the tab's writes durable, in order. Those the browser cannot write
  // are tried again with the next, and what the tab says is sent all the same.
  persist() {
    this.writes.push(...tabCall("writes", undefined, this.h).out);
    if (!this.writes.length) return this.flushing;
    this.flushing = this.flushing.then(async () => {
      const writes = this.writes.splice(0);
      if (!writes.length) return;
      try {
        const tx = (await db()).transaction("records", "readwrite");
        const store = tx.objectStore("records");
        for (const w of writes) {
          if (w.Put) store.put({ at: w.Put.at, replica: this.id, record: w.Put });
          else store.delete(w.Drop);
        }
        tx.commit(); // now: a page on its way out hears of no write, and waits for none
        await done(tx);
        this.unwritten = false;
      } catch (e) {
        this.writes.unshift(...writes);
        if (!this.unwritten) fail("keeping what this tab said, so a reload before the brain has it loses it", e);
        this.unwritten = true;
      }
    });
    return this.flushing;
  }
  // A link's messages count only while it is this replica's link. Its first
  // rows are the brain's answer to a new link: a whole view, or the step that
  // answers the rows the tab said it holds. The frames that arrive before the
  // next animation frame are applied together, then (`apply`); at once while
  // the page is hidden, when none comes.
  connect() {
    const trail = can.trail === true, hold = trail && can.hold === true, focus = trail && can.focus === true, folds = focus && can.folds === true, deflate = can.deflate === true;
    const says = Object.entries({ hold, focus, folds, trail, deflate }).filter(([, on]) => on).map(([k]) => k === "deflate" ? "&deflate=pieces" : `&${k}`).join("");
    tabCall("linking", undefined, this.h);
    this.frames = [];
    this.focusing = focus;
    this.out = this.heardOut = 0; // the bytes sent on this link, and those of them the brain is known to have
    this.answered = false;
    this.asked = null;
    this.unreadable = false;
    dial(`/link?replica=${this.id}${says}`, (ws) => this.hear(ws, { hold, deflate }));
  }
  hear(ws, { hold, deflate }) {
    this.ws = ws;
    ws.onopen = () => {
      this.link.received();
      if (hold) { ws.send(tabBytes("hold", this.h, deflate)); this.link.sent(); }
      if (this.focusing) this.state(); else this.answer(); // a brain that cuts nothing is never behind
      this.shipUnsent();
      if (this === tab) wire().catch(() => {}); // asked again at the next link
    };
    ws.onmessage = (m) => {
      if (this.ws !== ws) return;
      this.link.received();
      if (!m.data) { if (this === tab) this.unstored(); return; } // the brain's keepalive
      count("bytes in", m.data.length ?? m.data.byteLength);
      this.brought = true;
      if (!this.frames.length) {
        this.arrived = performance.now();
        if (document.hidden) setTimeout(() => this.apply(ws));
        else requestAnimationFrame(() => this.apply(ws));
      }
      this.frames.push(m.data);
    };
    ws.onclose = () => {
      this.link.dropped();
      if (this.ws !== ws) return;
      clearTimeout(this.behind); clearTimeout(this.lost); // linking again states it again
      count("reconnects: closed");
      setTimeout(() => this.reconnect(ws), 1000);
    };
  }
  // The frames that arrived, written straight into the tab's buffer: one
  // copy from the socket into the wasm, the bytes of a deflated link's, or
  // each text and a newline. The
  // frames are only ever the current link's (`connect` empties them), so a
  // call for a link since replaced, such as the animation frame an old link
  // asked for before a relink, leaves them to the new link's own call.
  apply(ws) {
    if (this.ws !== ws || ws.readyState !== WebSocket.OPEN) return; // a link put off reads no more
    const frames = this.frames;
    this.frames = [];
    if (!frames.length) return;
    const deflated = typeof frames[0] !== "string";
    const room = frames.reduce((n, f) => n + (deflated ? f.byteLength : 3 * f.length + 1), 0);
    const at = wasm.io(room), io = new Uint8Array(wasm.memory.buffer, at, room);
    let len = 0;
    for (const f of frames) {
      if (deflated) { io.set(new Uint8Array(f), len); len += f.byteLength; continue; }
      len += enc.encodeInto(f, io.subarray(len)).written;
      io[len++] = 0x0a;
    }
    const { out } = staged("applying frames", () => tabCall("down", undefined, this.h, len, deflated));
    if (out.error) { fail("reading messages from the brain", out.error); this.unreadable = true; return this.relink(); }
    for (const e of out.errors) fail("reading a message from the brain", e);
    if (out.errors.length) this.unreadable = true;
    const fresh = out.rows && !this.answered;
    if (out.rows) this.answered = true;
    // The brain's answer is the first word of how far it holds this replica.
    // Past what this browser does, anything said here from now on would take
    // times the brain has, and be skipped as sent before.
    if (fresh && tabCall("unsent", undefined, this.h).out.restored) return restored(this);
    if (this === tab) {
      if (fresh) liveReset(!this.focusing);
      for (const l of out.live) if (!liveArrived(l)) { count("reconnects: a gap in live text"); return this.relink(); }
    }
    if (out.answers !== null && out.answers >= this.asked) { this.heardOut = this.asking; this.answer(); }
    if (out.rows) {
      if (fresh) count("resyncs");
      if (this === tab) this.link.unstored(false);
      this.keep();
      this.persist();
      this.waiting = this.waiting.filter((w) => {
        const s = this.status(w.n);
        if (s === "pending") return true;
        if (s !== "included") count("acts refused");
        w.ok(s === "included" ? null : s.refused);
        return false;
      });
      this.onView?.(this.arrived);
      reloadIfIdle();
    }
    // A step followed rows this tab doesn't hold: linking again says which it does.
    if (out.missed) { count("reconnects: a missed step"); this.relink(); }
  }
  // A link with a frame the tab couldn't read relinks later: the steps after
  // that frame miss, and the answer it carried may never come. A brain on a
  // later build sends what this build can't read on every fold, and the tab
  // reloads onto that build once Max is idle; meanwhile each link waits
  // twice as long as the last, up to a minute, rather than resyncing on
  // every fold. A minute with every frame read starts over from a second.
  relinkLater(old) {
    if (now() - this.unreadAt > 60_000) this.unread = 0;
    this.unreadAt = now();
    const wait = Math.min(1000 * 2 ** this.unread++, 60_000);
    count("links put off: an unreadable frame");
    old.onclose = null;
    old.close();
    clearTimeout(this.behind); clearTimeout(this.lost);
    this.link.dropped();
    clearTimeout(this.later);
    this.later = setTimeout(() => { if (this.ws === old) this.connect(); }, wait);
  }
  // Tell the brain what this replica shows (core's `Focus`) and how much of
  // each stream it holds. The step that answers names the statement's number;
  // with none by 1 s the main tab shows its view behind, and once the link has
  // brought nothing for 5 s, and as long as a weak network takes over what this
  // page sent ahead of it, it links afresh, which states it again. A view on
  // its way, or a picture he attached, would start over on a new link. A
  // hidden page runs no timers, so it waits on nothing: the brain pings it.
  state() {
    if (document.hidden) this.current = false;
    if (this.ws?.readyState !== WebSocket.OPEN || !this.focusing) return;
    const main = this === tab, visible = main && !document.hidden;
    const focus = main
      ? { visible, task: wanted(), unfolded: [] }
      : { visible: false, task: null, unfolded: [] };
    const n = ++this.stated;
    this.send({ Want: { n, want: { focus, held: main ? liveHeld() : [] } } });
    count("focus stated");
    if (this.asked === null) this.asked = n;
    if (!visible) return;
    this.asked = n;
    const ws = this.ws;
    clearTimeout(this.behind); clearTimeout(this.lost);
    this.behind = setTimeout(() => { if (this.ws === ws) this.link.behind?.(true); }, 1000);
    this.asking = this.out;
    const givesUp = (ms) => {
      this.brought = false;
      this.lost = setTimeout(() => {
        if (this.ws !== ws) return;
        if (this.brought) return givesUp(5000);
        count("reconnects: focus unanswered");
        this.relink();
      }, ms);
    };
    givesUp(5000 + Math.min((this.out - this.heardOut) / UPLINK, 60_000));
  }
  // The brain has been quiet for a while. If what this tab said is not in by
  // now, ask whether the brain is held up storing a record, as a full disk
  // holds it up; only its face still answers then.
  async unstored() {
    if (this.settled()) return this.link.unstored(false);
    const wiring = await fetch("/wiring", { cache: "no-store" }).then((r) => r.json()).catch(() => null);
    this.link.unstored(wiring?.storing_for >= 4 && !this.settled());
  }
  // `current`: the rows it holds are the brain's now. A page he can't see is
  // sent few of them, and none shows what its own records did until he can.
  answer() {
    this.asked = null;
    this.current = !document.hidden || !this.focusing;
    clearTimeout(this.behind); clearTimeout(this.lost);
    this.link.behind?.(false);
  }
  // Behind a login such as Cloudflare Access, a link that drops may be a
  // session that expired: the login redirects the brain's requests away.
  // Then reload, so the page goes through the login; otherwise link again,
  // unless the tab has linked afresh since `dropped` did.
  async reconnect(dropped) {
    if (this.ws !== dropped) return;
    const probe = await fetch("/wiring", { redirect: "manual", cache: "no-store", signal: AbortSignal.timeout(SLOW) }).catch(() => null);
    if (probe?.type === "opaqueredirect" || probe?.status === 401 || probe?.status === 403) return location.reload();
    // The brain may be another build now (a relaunch, or a rollback): link as it can.
    if (probe?.ok) can = await probe.json().catch(() => can);
    if (this.ws === dropped) this.connect();
  }
  // Link afresh, without waiting for the old link to be seen to drop.
  // What arrived on the old link is taken in first: the new one is told it is held.
  relink() {
    const old = this.ws;
    old.onclose = null;
    this.apply(old);
    if (this.ws !== old) return; // what arrived had a gap, and relinked
    if (this.unreadable) return this.relinkLater(old);
    clearTimeout(this.behind); clearTimeout(this.lost); // still behind until the new link answers
    this.connect();
    old.close();
  }
  close() { const ws = this.ws; this.ws = null; clearTimeout(this.keeping); this.answer(); ws?.close(); tabCall("close", undefined, this.h); }
  shipUnsent() {
    const { out } = tabCall("unsent", undefined, this.h);
    if (out.restored) return restored(this);
    if (out.ups.length) count("acts sent again", out.ups.length);
    for (const up of out.ups) this.send(up);
  }
  send(up) { const text = JSON.stringify(up); this.ws?.send(text); this.out += text.length; count("bytes out", text.length); this.link.sent(); }
  status(n) { return tabCall("status", undefined, this.h, n).out; }
  // The rows that changed since the last call: `{as_of, set, gone}`.
  changed() {
    const { out } = tabCall("changed", undefined, this.h);
    if (out.error) throw new Error(`reading what changed in the view: ${out.error}`);
    return out;
  }
  next() { return tabCall("next", undefined, this.h).out; }
  records() { return tabCall("records", undefined, this.h).out; }
  settled() { return wasm.settled(this.h) === 1; }
  // Say a batch: stored, then shipped. Resolves with null once the brain
  // includes it, or with why it refused it; until then it is pending.
  async say(batch) {
    const { out } = tabCall("say", JSON.stringify(batch), this.h, now());
    if (out.error) { fail(`saying facts ${JSON.stringify(batch.facts)}`, out.error); return out.error; }
    await this.persist();
    if (this.ws?.readyState === WebSocket.OPEN) this.send(out.up);
    return new Promise((ok) => this.waiting.push({ n: out.n, ok }));
  }
}

// This tab's replica: kept in sessionStorage across reloads, and held by a
// Web Lock, so a duplicated tab (which copies sessionStorage) becomes a
// replica of its own. A replica is per tab per brain: IndexedDB is per origin.
const mintReplica = () => [...crypto.getRandomValues(new Uint8Array(8))].map((b) => b.toString(16).padStart(2, "0")).join("");
// The lock is held until the page goes. A browser that ends before its page
// does breaks it, which Chromium words as another request's `steal`: that
// AbortError is the page going, not a fault.
function hold(id) {
  return new Promise((ok, no) => navigator.locks.request(`replica:${id}`, { ifAvailable: true }, (lock) => {
    ok(!!lock);
    return lock ? new Promise(() => {}) : null;
  }).catch((e) => { if (e.name !== "AbortError") no(e); }));
}
export let tab = null;
// The rows kept from the last open on this device are what the tab says it
// holds as it links, so the brain sends only the rows that differ. This
// build draws them at once if it kept them; rows an older build kept are
// drawn only once the brain's answer arrives.
export async function boot() {
  const read = rowsAtOpen.catch((e) => { fail("reading the rows this device kept, so this open waits for all the brain's", e); return null; });
  const [instance, rows] = await Promise.all([window.tabWasm, read]);
  wasm = instance.instance.exports;
  measuresWasm(() => wasm.memory.buffer.byteLength);
  let id = sessionStorage.getItem("replica");
  // One with no record here has never spoken, or another tab took it for
  // closed and sent what it had (`adoptOrphans`): the brain would skip what
  // it says next as heard before.
  if (!id || !(await hold(id)) || !(await replicasHeld()).includes(id)) { do id = mintReplica(); while (!(await hold(id))); }
  sessionStorage.setItem("replica", id);
  tab = await Replica.open(id, viewArrived, liveness, rows);
  // Where builds before 22 Dec 2026 kept the rows, as one string at each
  // hide: the first PR after `home` ran this build deletes this line.
  indexedDB.deleteDatabase("harness-kept");
  restoreLocal();
  // Reading the kept rows was a long task: the map is drawn in the next,
  // while the link is on its way.
  if (tab.held && rows.ours) setTimeout(viewArrived);
  await wired;
  tab.connect();
  adoptOrphans();
}
// A phone that slept, or moved between networks, can come back with a link
// that looks open while nothing reaches it. Back after a while, the page
// links afresh rather than trust it.
let hiddenAt = 0;
addEventListener("visibilitychange", () => {
  if (document.hidden) {
    hiddenAt = now();
    if (tab?.ws) tab.apply(tab.ws); // the frame it waits for won't come
    reloadIfIdle();
  } else if (tab?.ws && now() - hiddenAt > 30_000) { count("reconnects: sleep"); tab.relink(); return; }
  tab?.state();
});
// A link can die with no close: once it is quiet past its deadline, a page
// in view states what it shows, and links afresh if no answer comes.
liveness.liveness.addEventListener("alive", () => { if (!liveness.alive && !document.hidden) tab?.state(); });
// What this tab shows changed: a card opened or closed.
export function focusMoved() { tab?.state(); }
// A closed tab's replica, whose lock is free: ship what it had not, then
// forget it, so nothing typed in a tab that was closed offline is lost.
async function adoptOrphans() {
  for (const id of await replicasHeld()) {
    if (id === tab.id || !(await hold(id))) continue;
    const orphan = await Replica.open(id, () => {
      if (!orphan.settled()) return;
      orphan.close();
      forget(id);
    });
    orphan.connect();
  }
}
// The brain holds more of this replica than this browser does: its storage
// was restored or lost. It goes on as a new replica.
async function restored(replica) {
  if (replica !== tab) { replica.close(); return forget(replica.id); }
  // The page may draw while the new one opens, so the old one is only unlinked until then.
  const { ws } = replica;
  replica.ws = null;
  ws?.close();
  let id; do id = mintReplica(); while (!(await hold(id)));
  sessionStorage.setItem("replica", id);
  tab = await Replica.open(id, viewArrived, liveness);
  replica.close();
  tab.connect();
  await forget(replica.id);
}

// Max's facts, in one record at this tab. `facts` may be a function of the
// record's time, `replica.n`, which names what the record creates
// (`${at}.0`). Values are the texts the facts name. Resolves with null once
// included, or the brain's reason for refusing it.
export async function act(facts, values = []) {
  if (!tab) return "this tab has not started";
  const at = tab.next();
  const made = typeof facts === "function" ? facts(at) : facts;
  return tab.say({ values, facts: Array.isArray(made) ? made : [made] });
}

