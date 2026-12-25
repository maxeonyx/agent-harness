import { $, ahead, clock, el, fail, fetched, getJson, gist, icon, ICONS, kTokens, leafEl, logEl, markdown, nextFrame, panel, parse, proseHtml, reduced, scrollEl, SLICE } from "./base.js";
import { act, can, tab } from "./tab.js";
import { byId, detailOf, isDone, look, mandateOf, order, shortName, startedBy, trailOf, unbegun } from "./map.js";
import { chipDot, dress, trouble } from "./draw.js";
import { flight, left } from "./camera.js";
import { go } from "./card.js";
import { dictate, editMessage, inform, micOn, modelName, notice, readOnly, say, sending, takeBack } from "./compose.js";
import { sameOn, saidOn, thumb } from "./looking.js";
import { layer, session } from "./blobs.js";
import { hoverable } from "./hover.js";
import { controlsOf, halt } from "./actions.js";
import { aim } from "./hints.js";
import { renderSheet, sheetSeen, sheetUnseen, toldEl, toSheet, toStart } from "./sheet.js";
import { streamed } from "./streamed.js";
import { staged } from "./health.js";
import { ranList, running, tell } from "./ran.js";

// ─── The log: the context, marked up, or exactly as sent ─────────────────
// The open card's log, or null: what it has drawn, and everything it holds
// while it is open, which closing it lets go (`closeLog`): its reads, the
// observers that read and draw what nears the view, and the live text of
// its streams. So a card opened and closed leaves nothing behind, and a
// chat opened again is read again, a screenful.
export let logState = null;
// A log for chat `id`, opened at entry `at` (or its end), marked up or
// exactly as sent (`exact`), in place of the open one. The same chat's log
// drawn again (as sent, or marked up again) keeps the live text it holds.
export function openLog(id, at, exact = false) {
  const same = logState?.id === id ? logState : null;
  closeLog(!same);
  const abort = new AbortController();
  const watching = (screens, f) => new IntersectionObserver((seen) => { for (const e of seen) f(e.target, e.isIntersecting); },
    { root: scrollEl, rootMargin: `${screens * 100}% 0px` });
  const inSight = watching(NEAR, (g, near) => { if (near) fill(g.gap.of); });
  const nearby = watching(FAR, (c, near) => { if (!near && c.page) drop(c.page); });
  const soon = new IntersectionObserver((seen) => {
    for (const { target, isIntersecting } of seen) if (isIntersecting) { soon.unobserve(target); target.near(); }
  }, { root: scrollEl, rootMargin: `${ahead * 100}% 0px` });
  // The log's live end: whether it is within a screen of the view (`near`:
  // the reply being written is drawn), and whether it is in it (`seeing`:
  // what lands is not counted as new).
  const tail = el("div", "tail");
  const nearEnd = watching(1, (_, near) => { if (logState?.tail !== tail) return; logState.near = near; if (near) logState.model?.redraw(); });
  const atTail = watching(0, (_, on) => { if (logState?.tail !== tail) return; logState.seeing = on; if (on) unseen(logState, 0); });
  // As he left it, over what the link names.
  back ??= left?.log ?? {};
  const was = back.id === id ? back : null;
  back = {};
  logState = {
    id, at: was ? was.at : at, off: was?.off, exact, head: undefined, live: null, rows: new Map(), group: null, follow: true,
    pieces: same?.pieces ?? new Map(), whole: same?.whole ?? new Map(), watchers: new Map(), following: Promise.resolve(true),
    model: null, tail, near: true, seeing: true, unseen: 0, abort, inSight, nearby, soon, nearEnd, atTail,
    // The pages a landing goes through, which stay though they are far.
    path: /** @type {Set<any>} */ (new Set()),
    // Settles once the card it is in is built (card.js), null from then on:
    // its log is read meanwhile, and drawn after.
    held: /** @type {Promise<void> | null} */ (same?.held ?? null),
    cuts: new ResizeObserver((seen) => {
      for (const { target } of seen) if (!target.classList.contains("full")) {
        target.tabIndex = target.classList.toggle("cut", target.cutShort()) ? 0 : -1;
      }
    }),
  };
  logEl.replaceChildren(tail);
  nearEnd.observe(tail);
  atTail.observe(tail);
  logEl.classList.toggle("exact", exact);
  return logState;
}
// Where he is in the open log: the entry at the top of the view, and how
// far from the top it starts, or neither at its end; null with none open, or
// on its page. The log opened first after a reload opens there (`left`).
export function logPlace() {
  const s = logState;
  if (!s) return null;
  if (s.off !== undefined && s.at) return { id: s.id, at: s.at, off: s.off };
  if (atEnd) return { id: s.id };
  const { at, top } = atTop(".chunk");
  return at && { id: s.id, at: at.dataset.entry, off: (at.getBoundingClientRect().top - top) / shrunk() };
}
// What `selector` matches of the log at the top of the view, the innermost, and
// where that top is.
function atTop(selector) {
  const top = scrollEl.getBoundingClientRect().top;
  let at = null;
  for (const c of logEl.querySelectorAll(selector)) {
    if (at && !at.contains(c)) break;
    if (c.getBoundingClientRect().bottom > top) at = c;
  }
  return { at, top };
}
let back;
// The open log, for what draws into it: everything drawn is drawn into the
// open log, while it is open (a read that comes after it closed checks it is
// still the one it was read for), so drawing with none open is a mistake.
function theLog() {
  if (!logState) throw new Error("something drew into the log with no card open");
  return logState;
}
// The open log closed: its reads are given up, its observers end, its
// streams stop, and unless it is drawn again at once (`openLog`), the live
// text it streamed goes.
export function closeLog(all = true) {
  const s = logState;
  if (!s) return;
  logState = gliding = kept.at = null;
  s.abort.abort();
  for (const o of [s.inSight, s.nearby, s.cuts, s.soon, s.nearEnd, s.atTail]) o.disconnect();
  clearTimeout(s.model?.timer);
  s.watchers.clear();
  if (all) s.pieces.clear();
  news.hidden = true;
  spoken.replaceChildren();
}

// ─── Pages: a context read and drawn a screenful at a time ───────────────
// A context of any length is read and drawn in pages, each a run of whole
// turns: it starts at one of the agent's requests, the root, or where the
// page before it ends, so a page draws the same on its own as after the
// rest (each request starts a new group of calls, and a result answers a
// call of the request just before it). The face answers each read with at
// most a page's bytes, each entry bounded (`range.rs`), so opening a chat of
// any length costs a screenful; what a read holds is drawn a few turns at
// a time, nearest the view first, so a tap between them is answered at once.
// A page's entries are chunks in the log
// itself, each a block of the window as before (card.css's veils,
// ground.js). Between the pages drawn lie gaps, each as tall as what it
// stands for (as drawn, once it was; guessed until then), so the scrollbar
// stays true. A gap within NEAR screens of the view reads the page beside
// it, nearest the view first; a page wholly FAR screens away goes back to a
// gap and lets go of its entries, unless it holds the focus or the
// selection, or is the live end. Whatever a page added or dropped moves,
// the text at the top of the view stays where it was (`keep`).
//
// A context drawn (`of`): `head`, its last entry; `parts`, its pages and
// gaps in order, covering its entries `lo` to `hi`; `end`, the entry after
// `hi` (none: the context's end); `d`, what its entries draw with (the log,
// or a context a compaction replaced); `only(i)`, the part of entry `i` it
// draws. A page is `{ of, from, to, before, entries, chunks, read }`, `read`
// the face's answer it is drawn from; a gap `{ of, from, to, px, el, read }`,
// `read` one that still has entries of it at one of its ends.
const NEAR = 2, FAR = 4, PAGE = 40, FIRST = 12, GUESS = 120;
const starts = (e, i) => i === 0 || e.role === "assistant";

// Entries of the context ending at `head` as the query `q` names them
// (`range.rs`), each with where it has versions as the chat's, and each
// Max asked to see all of whole (`showAll`), or null once the log closes.
async function readRange(s, head, q) {
  const got = await fetched(`/context/${head}?${q}&task=${s.id}`, `loading the context ending at ${head}`, s.abort.signal);
  if (got) got.entries = got.entries.map((e) => s.whole.has(e.id) ? whole(e, s.whole.get(e.id)) : e);
  return got;
}

// Entries `from` to `to` of context `of`, which `got` answered, as a page,
// with the entry `before` its first.
const pageOf = (of, got, from, to) => ({
  of, from, to, read: got, chunks: [], entries: got.entries.slice(from - got.at, to - got.at),
  before: got.entries[from - got.at - 1] ?? got.before,
});

// The chat's own context, opened at its tail: its last turn, or from the one
// he was at, which follows the chat, and a gap for what comes before. What
// the read holds of that is drawn once the view shows it needs it (`cover`),
// or after (`fill`), so his chat is there to read soonest. In place of the
// context the log drew before, if it did, it goes in at once as that comes
// out, and he stays where he was reading: at the end, on its page, or on the
// entry he was at, which may now lie in a context a compaction replaced
// (`land`). A chat that opens on its page shows that first, and its history
// comes in above it a frame later.
async function openLive(s, t, head) {
  const got = await readRange(s, head, `limit=${FIRST}`);
  if (s.held) await s.held;
  if (!got || logState !== s) return !!got;
  if (s.follow && !s.at && sheetUnseen(t)) {
    opened(s, t, () => {});
    await nextFrame();
    if (logState !== s) return true;
  }
  const of = { head, lo: 0, hi: got.length, end: null, d: s, only: () => undefined, parts: [] };
  const place = s.live && !s.follow && !s.at ? logPlace() : null;
  if (place?.at) { s.at = place.at; s.off = place.off; }
  const was = got.entries.findIndex((e) => e.id === s.at);
  const start = got.at + Math.max(0, got.entries.findLastIndex((e, i) => starts(e, got.at + i) && (was < 0 || i <= was)));
  const page = pageOf(of, got, start, got.length), into = new DocumentFragment();
  s.rows.clear(); s.group = null;
  if (start > 0) { const g = gap(of, 0, start, start * GUESS, got); of.parts.push(g); into.append(g.el); }
  of.parts.push(page);
  into.append(staged("drawing the log", () => drawPage(page, t)));
  const draw = () => {
    if (s.live) forget(s.live);
    s.live = of;
    s.tail.before(into);
    if (place && !place.at) scrollEl.scrollTop = scrollEl.scrollHeight;
  };
  if (s.follow) opened(s, t, draw); else if (place) stick(draw); else keep(draw);
  watchPage(page);
  nextFrame().then(() => { if (logState === s) return fill(of); }).catch((e) => fail("drawing the rest of the log", e));
  return true;
}
// The chat drawn as it opens, its history by `draw`, and the view taken to
// where its reading starts: laid out once, since nothing between reads it.
function opened(s, t, draw) {
  const from = dock.getBoundingClientRect().top;
  let glide = () => {};
  stick(() => {
    draw();
    drawTail(s, t);
    if (pane.classList.contains("loading")) glide = settle(t, from);
    if (!s.shown) renderSheet(t);
  });
  glide();
}
// The chat read on from the last entry its log holds, after its head moved:
// a new entry costs its own bytes. One that no longer descends from it (a
// compaction, a move to another version: the face's reset) draws afresh.
async function followLive(s, t, head) {
  const of = s.live;
  for (;;) {
    const page = of.parts[of.parts.length - 1], last = page.entries[page.entries.length - 1];
    const got = await readRange(s, head, `after=${last.id}&limit=${PAGE}`);
    if (!got || logState !== s || s.live !== of) return !!got;
    if (got.reset) return openLive(s, t, head);
    if (got.at !== page.to) {
      fail(`loading the context ending at ${head}`, new Error(`the face sent entries from ${got.at}, where the log wanted from ${page.to}`));
      return false;
    }
    of.head = head;
    of.hi = got.length;
    if (got.entries.length) stick(() => replaceStreamed(s, () => appendLive(s, of, got.entries, t)));
    if (got.at + got.entries.length >= got.length) return true;
  }
}
// New entries at the live end, into its last page, or a new page once that
// holds a page's worth and a turn starts.
function appendLive(s, of, entries, t) {
  let page = of.parts[of.parts.length - 1];
  s.nearby.unobserve(page.chunks[page.chunks.length - 1]);
  for (const e of entries) {
    const i = page.to;
    if (page.entries.length >= PAGE && starts(e, i)) {
      watchPage(page);
      page = { of, from: i, to: i, read: null, entries: [], chunks: [] };
      of.parts.push(page);
    }
    const before = page.chunks[page.chunks.length - 1] ?? of.parts[of.parts.length - 2].chunks.at(-1);
    page.entries.push(e);
    page.to++;
    const chunk = drawChunk(page, page.entries.length - 1, t);
    before.after(chunk);
    if (!s.seeing && e.role === "assistant") unseen(s, s.unseen + 1);
  }
  watchPage(page);
  drawCuts(s, t);
}
// A context's parts gone from the log, and whatever watched them.
function forget(of) {
  const s = theLog();
  for (const p of of.parts) {
    if (p.el) { s.inSight.unobserve(p.el); p.el.remove(); } else for (const c of p.chunks) { unwatch(s, c); c.remove(); }
  }
  of.parts = [];
}

// A gap standing for entries `from` to `to`, `px` tall; it reads what it
// stands for once it nears the view.
function gap(of, from, to, px, read = null) {
  const g = { of, from, to, px, el: el("div", "gap"), read };
  g.el.gap = g;
  g.el.style.height = `${Math.round(px)}px`;
  theLog().inSight.observe(g.el);
  return g;
}
// The gap of context `of` nearest the view, within NEAR screens, and how
// `far` out of it that is; none if none is.
function nearestGap(of) {
  const v = scrollEl.getBoundingClientRect();
  let best = null, far = NEAR * v.height;
  for (const p of of.parts) {
    if (!p.el?.isConnected) continue; // nor one in a page since dropped
    const r = p.el.getBoundingClientRect(), off = Math.max(0, r.top - v.bottom, v.top - r.bottom);
    if (off <= far) { best = p; far = off; }
  }
  return best && { g: best, far };
}
// Context `of`'s gaps near the view read and drawn, nearest first, until
// none is near and all that was read is drawn. One he can't see waits for a
// card in flight to land: drawing it would only hold up what moves.
async function fill(of) {
  const s = theLog();
  if (of.busy) return;
  of.busy = true;
  try {
    while (logState === s) {
      const near = nearestGap(of), g = near?.g ?? of.parts.find((p) => p.el && p.read);
      if (!g) break;
      if (flight && near?.far !== 0) await flight.landed;
      else if (slice(g)) await nextFrame();
      else if (near && !await readInto(s, g)) break;
    }
  } finally { of.busy = false; }
}
// What the view shows of the open context drawn now, as far as it is read.
function cover(s) {
  for (let n; s.live && (n = nearestGap(s.live)) && n.far === 0 && slice(n.g); );
}
// Whether the gap's top, below a page drawn, is nearer the middle of the view
// than its bottom: it is read and drawn from there.
function fromTop(g) {
  const v = scrollEl.getBoundingClientRect(), r = g.el.getBoundingClientRect(), mid = (v.top + v.bottom) / 2;
  return g.of.parts[g.of.parts.indexOf(g) - 1] !== undefined && Math.abs(r.top - mid) < Math.abs(r.bottom - mid);
}
// The next entries of gap `g` read, `limit` at most, at its end nearest the
// view. False if what it answered can't be drawn there.
async function readInto(s, g) {
  const of = g.of, i = of.parts.indexOf(g), above = of.parts[i - 1], below = of.parts[i + 1];
  const limit = Math.min(PAGE, g.to - g.from);
  const next = below ? below.entries[0].id : of.end;
  const q = fromTop(g) ? `after=${above.entries[above.entries.length - 1].id}&limit=${limit}`
    : next === null ? `limit=${limit}` : `before=${next}&limit=${limit}`;
  const got = await readRange(s, of.head, q);
  if (!got || logState !== s) return false;
  // While it was read, the gap joined another (`drop`) or was drawn in
  // (`reach`): what is near now is read next.
  if (!of.parts.includes(g)) return true;
  g.read = got;
  if (slice(g)) return true;
  fail(`loading the context ending at ${of.head}`, new Error(`the face sent entries ${got.at} to ${got.at + got.entries.length}, none at either end of ${g.from} to ${g.to}`));
  return false;
}
// A `SLICE` of what is read of gap `g` drawn in it, whole turns, at its
// end nearest the view; false if none is read there. A turn cut short by the
// read is read again with the rest of it, or drawn so if it is all of the read.
// While he scrolls, all of it at once: each write of the scroll (`keep`) ends
// a glide the browser is making.
let scrolling = false;
scrollEl.addEventListener("scroll", () => { scrolling = true; atEnd = endShown(); }, { passive: true });
scrollEl.addEventListener("scrollend", () => { scrolling = false; });
function slice(g) {
  const got = g.read;
  if (!got) return false;
  const a = Math.max(got.at, g.from), end = got.at + got.entries.length, b = Math.min(end, g.to);
  const down = a === g.from && (b < g.to || fromTop(g)), at = (j) => got.entries[j - got.at];
  const turn = (j) => j === g.from || j === g.to || (j < b && starts(at(j), j));
  let cut = null;
  if (down || b === g.to) for (let k = 1, n = 0; k <= b - a; k++) {
    const j = down ? a + k : b - k;
    n += at(down ? j - 1 : j).content?.length ?? 0;
    if (turn(j)) cut = j;
    if (cut !== null && n > SLICE && !scrolling) break;
  }
  if (cut === null && got.at === a && end === b) cut = down ? b : a;
  if (cut === null) { g.read = null; return false; }
  place(g, down ? pageOf(g.of, got, a, cut) : pageOf(g.of, got, cut, b));
  return true;
}
// Page `page` drawn in gap `g`, which keeps what it doesn't cover, above it
// and below it, as tall as its share of the gap.
function place(g, page) {
  const of = g.of, per = g.px / (g.to - g.from), t = byId[theLog().id];
  const above = page.from > g.from ? gap(of, g.from, page.from, per * (page.from - g.from), g.read) : null;
  const below = page.to < g.to ? gap(of, page.to, g.to, per * (g.to - page.to), g.read) : null;
  const into = new DocumentFragment();
  if (above) into.append(above.el);
  into.append(staged("drawing the log", () => drawPage(page, t)));
  if (below) into.append(below.el);
  keep(() => {
    theLog().inSight.unobserve(g.el);
    g.el.replaceWith(into);
    of.parts.splice(of.parts.indexOf(g), 1, ...[above, page, below].filter(Boolean));
  });
  watchPage(merged(page));
  if (of.d === theLog()) { drawCuts(of.d, t); showCalls(of.d, t); }
}
// Page `page`, a slice of what was read, as part of the page beside it that
// is drawn from the same read, if there is one.
function merged(page) {
  const { parts } = page.of, i = parts.indexOf(page), { nearby } = theLog();
  const into = [parts[i + 1], parts[i - 1]].find((p) => p?.chunks && p.read === page.read);
  if (!into) return page;
  for (const c of page.chunks) c.page = into;
  nearby.unobserve(into.chunks[0]);
  nearby.unobserve(into.chunks[into.chunks.length - 1]);
  if (into === parts[i + 1]) {
    into.from = page.from; into.before = page.before;
    into.entries.unshift(...page.entries); into.chunks.unshift(...page.chunks);
  } else {
    into.to = page.to;
    into.entries.push(...page.entries); into.chunks.push(...page.chunks);
  }
  parts.splice(i, 1);
  return into;
}
// A page's edges watched, so it goes once it is far (`drop`).
function watchPage(page) {
  const { nearby } = theLog();
  nearby.observe(page.chunks[0]);
  nearby.observe(page.chunks[page.chunks.length - 1]);
}
// A page back to a gap as tall as it was, once it is wholly FAR screens
// from the view, joining the gaps beside it.
function drop(page) {
  const s = theLog(), of = page.of, i = of.parts.indexOf(page);
  if (s.path.has(page) || !page.chunks[0].isConnected) return;
  if (i < 0 || (of === s.live && i === of.parts.length - 1)) return;
  const first = page.chunks[0], last = page.chunks[page.chunks.length - 1];
  const v = scrollEl.getBoundingClientRect(), top = first.getBoundingClientRect().top, bottom = last.getBoundingClientRect().bottom;
  if (bottom > v.top - FAR * v.height && top < v.bottom + FAR * v.height) return;
  const sel = getSelection();
  if (page.chunks.some((c) => c.contains(document.activeElement) || (sel.rangeCount && sel.containsNode(c, true)))) return;
  // Its layout height: the camera's scale skews the rect while a card flies.
  const px = last.offsetTop + last.offsetHeight - first.offsetTop;
  const before = of.parts[i - 1]?.el ? of.parts[i - 1] : null, after = of.parts[i + 1]?.el ? of.parts[i + 1] : null;
  const g = gap(of, before?.from ?? page.from, after?.to ?? page.to, px + (before?.px ?? 0) + (after?.px ?? 0));
  keep(() => {
    first.before(g.el);
    for (const c of page.chunks) { unwatch(s, c); c.remove(); }
    for (const x of [before, after]) if (x) { s.inSight.unobserve(x.el); x.el.remove(); }
    of.parts.splice(before ? i - 1 : i, 1 + (before ? 1 : 0) + (after ? 1 : 0), g);
  });
  for (const [use, r] of of.d.rows) if (!r.row.isConnected) of.d.rows.delete(use);
}
// What watched anything in chunk `c` stops.
function unwatch(s, c) {
  s.nearby.unobserve(c);
  for (const n of [c, ...c.querySelectorAll("*")]) {
    if (n.page) s.nearby.unobserve(n);
    if (n.gap) s.inSight.unobserve(n);
    if (n.cutShort) s.cuts.unobserve(n);
    if (n.near) s.soon.unobserve(n);
  }
}
// The chunks of `page`'s entries, drawn as a page on its own: the calls it
// makes group among themselves, not with those of the page drawn before.
function drawPage(page, t) {
  const d = page.of.d, group = d.group, into = new DocumentFragment();
  d.group = null;
  for (let k = 0; k < page.entries.length; k++) into.append(drawChunk(page, k, t));
  d.group = group;
  return into;
}
// Entry `k` of `page`, as its chunk.
function drawChunk(page, k, t) {
  const e = page.entries[k], chunk = el("div", "chunk");
  chunk.dataset.entry = e.id;
  chunk.dataset.role = e.role;
  chunk.page = page;
  const before = page.entries[k - 1] ?? page.before;
  drawEntry(page.of.d, chunk, page.entries, k, t, page.of.only(page.from + k), before);
  page.chunks[k] = chunk;
  if (page.of.d === theLog() && e.versions) chunk.prepend(versionArrows(e.versions, e.role));
  return chunk;
}

// The context ending at `head` read on from entry `after` (from its start
// if none, or once `head` turns out not to follow on from it), a page at a
// time, until its end: each page goes to `each(entries, fresh)`, `fresh`
// when the read starts again from the context's start. What weighs the
// whole context (its mix) reads it so, only what a head move added. False
// once `signal` is aborted.
export async function readOn(head, after, signal, each) {
  for (let fresh = !after; ;) {
    const got = await fetched(`/context/${head}?after=${after ?? ""}`, `loading the context ending at ${head}`, signal);
    if (!got) return false;
    if (got.reset) { after = null; fresh = true; continue; }
    each(got.entries, fresh);
    fresh = false;
    after = got.entries.at(-1)?.id ?? after;
    if (got.at + got.entries.length >= got.length) return true;
  }
}
// The root entry of the context ending at `head`.
export const rootOf = (head) => getJson(`/context/${head}?after=&limit=1`, `loading the root of the context ending at ${head}`, null, { cache: "no-store" })
  .then((got) => got?.entries[0]);

export async function renderLog(t) {
  const s = logState;
  if (!s || s.id !== t.id) return;
  // The version he chose while it worked, once his stop has landed.
  if (s.back && !working(t)) { const to = s.back; s.back = null; moveBack(to); }
  // A chat just opened: its own blob at once, not the last chat's while its log loads.
  if (blobTask !== t.id) showBlob(t);
  // Not read yet, it opens with its mandate, which is not on its row: the
  // log is drawn once that has come, so it never grows under Max.
  const mandate = unbegun(t) && mandateOf(t.id);
  if (mandate && mandate.text === undefined) return mandate.ready.then(() => mandate.text !== undefined && byId[t.id] && renderLog(byId[t.id]));
  const seen = t.head;
  if (s.seen !== seen) {
    s.seen = seen;
    const head = t.head;
    if (head && !s.live) load(t);
    // One read of the chat at a time, each from where the last left it.
    const next = () => (s.live ? followLive : openLive)(s, t, head);
    const ok = await (head ? (s.following = s.following.then(next, next)) : true);
    if (logState !== s || s.seen !== seen) return;
    if (!ok) { s.seen = undefined; return; }
    s.head = head;
  }
  // A row that changes while the chat is read is drawn after it: the log
  // opens at its end once, with the chat in it, and a reply that streamed
  // stays until its entry is there to take its place.
  await s.following;
  if (s.held) await s.held;
  if (logState !== s || s.seen !== seen) return;
  stick(() => drawTail(s, t));
  if (pane.classList.contains("loading") && (s.head || !t.head)) settle(t)();
  const end = atEnd, { fresh, first, next } = renderSheet(t), drawn = s.head || !t.head;
  if (end && toldEl.childElementCount > 0) unseen(s, 0);
  if (s.at && s.head) {
    s.shown = true;
    s.landing = land(s, s.at).finally(() => { s.landing = null; atEnd = endShown(); });
  } else if (drawn) {
    // Its page can come after its log, on a link still opening: it opens where
    // his reading starts then too, if he is still at the chat's end. The first
    // page the chat has does as well. A version that comes while the chat is
    // open leaves him where he is, and his next page is what its turns were for.
    if (next || fresh && first && end) { toSheet(); atEnd = endShown(); }
    else if (!s.shown && end) { toStart(t); atEnd = endShown(); }
    if (next || first && end) unseen(s, 0);
    if (fresh) sheetSeen();
    s.shown ||= tab.answered && tab.asked === null;
  }
  if (!s.at) cover(s);
}
// Opened at an entry of the log, or at background work of its (`#TASK@CALL`:
// the entry that started it): the log reads the page around it, scrolls to
// it and marks it. An entry drawn into the block of an earlier one (a tool
// call's result, a turn of only tools) is marked as that block. One of a
// version Max moved away from lands where the two versions part. The face
// says where it is drawn (`/place`).
// Where he left it (`off`, `logPlace`), it comes back as it was, unsaid.
async function land(s, at) {
  const { off } = s, tell = off === undefined ? inform : () => {};
  s.at = null; s.off = undefined;
  s.follow = false;
  let found = chunkOf(at);
  if (!found) {
    const place = await getJson(`/place/${s.id}/${at}?head=${s.live?.head ?? ""}`, `finding ${at} in the chat`, null, { cache: "no-store", signal: s.abort.signal });
    if (logState !== s) return;
    if (!place) return say("That place in the chat could not be looked up: open the link again to retry", true);
    if (!place.entry) return tell("The link names a place this chat does not have, so it opened at its end");
    if (!place.through) tell("The link names a place in another version of this chat: this is where that version parts from this one");
    const slow = setTimeout(() => notice("Going to that place in the chat…"), 500);
    found = await reach(s, place.through ?? [], place.entry);
    clearTimeout(slow);
    notice("");
    if (!found) return;
  }
  let shows = found;
  while (shows && !shows.offsetHeight) shows = shows.previousElementSibling;
  const node = shows?.classList.contains("chunk") ? shows : found;
  if (off !== undefined) {
    const v = scrollEl.getBoundingClientRect(), r = node.getBoundingClientRect(), scale = shrunk();
    return passing(() => { scrollEl.scrollTop += (r.top - v.top) / scale - Math.max(off, 40 - r.height / scale); });
  }
  centre(node);
  node.classList.remove("revealed"); void node.offsetWidth; node.classList.add("revealed");
  node.addEventListener("animationend", () => node.classList.remove("revealed"), { once: true });
}
// The view moved so `what` (an element or a range) is in its middle, or
// from its top if it is taller than the view.
export function centre(what) {
  const v = scrollEl.getBoundingClientRect(), r = what.getBoundingClientRect(), scale = shrunk();
  passing(() => { scrollEl.scrollTop += (r.top - v.top) / scale - Math.max(scrollEl.clientHeight / 8, (scrollEl.clientHeight - r.height / scale) / 2); });
}
// The page's own scroll from its page into the history, past the stop at the
// page's top (card.css), which is a finger's: the stop is off as the browser
// takes the scroll's end, and back on in the next frame.
function passing(scroll) {
  scrollEl.style.scrollSnapType = "none";
  scroll();
  atEnd = endShown();
  requestAnimationFrame(() => { scrollEl.style.scrollSnapType = ""; });
}
const chunkOf = (id) => $(`:scope > .chunk[data-entry="${id}"]`, logEl);
// Entry `id` of log `s`, drawn: its chunk. It is in the context reached
// through the compactions whose carries `through` names, outermost first
// (as `/place` and `/find` say), each read only as far as it takes. The last
// entries of a context its compaction shows apart, so the last chunk is the
// one with its words. Null if it can't be read, or he has gone elsewhere or
// the log has been drawn afresh since.
export async function reach(s, through, id) {
  const had = s.path, path = s.path = new Set(), live = s.live, current = () => logState === s && s.path === path && s.live === live;
  let of = live, inside = logEl;
  for (const carry of through) {
    await readAround(s, of, carry, STEP);
    if (!current()) return null;
    inside = $(`.compaction[data-carry="${carry}"]`, inside);
    if (!inside) { fail(`reaching entry ${id}`, new Error(`the compaction before ${carry} is not drawn`)); return null; }
    of = await inside.within;
    if (!current()) return null;
  }
  const land = of ? await readAround(s, of, id, PAGE) : id;
  if (!current() || !land) return null;
  for (const page of had) if (!path.has(page)) drop(page);
  return [...inside.querySelectorAll(`.chunk[data-entry="${land}"]`)].at(-1) ?? null;
}
// The entry of context `of` to land on for entry `id`, drawn: `id`, or for
// one the context doesn't hold, the first after where their contexts part
// (the face reads around that). The page around it, of about `limit`
// entries, is drawn in the gap that stands for it, from the turn holding it
// to the next turn's start. None if it can't be read.
const STEP = 6;
async function readAround(s, of, id, limit) {
  const drawn = of.parts.find((p) => p.entries?.some((e) => e.id === id));
  if (drawn) { s.path.add(drawn); return id; }
  const path = s.path, got = await readRange(s, of.head, `around=${id}&limit=${limit}`);
  if (!got || logState !== s || s.path !== path || (of.d === s && of !== s.live)) return null;
  // Another version's that shares nothing with the context.
  if (got.around === undefined) { inform("That place is in a version of this chat that nothing here follows from"); return null; }
  const at = (j) => got.entries[j - got.at], end = got.at + got.entries.length;
  const k = at(got.around).id === id ? got.around : Math.min(got.around + 1, end - 1);
  const g = of.parts.find((p) => p.el && p.from <= k && k < p.to);
  if (g) {
    const a = Math.max(got.at, g.from), b = Math.min(end, g.to);
    let from = a, to = b;
    for (let j = k; j > a; j--) if (starts(at(j), j)) { from = j; break; }
    if (b < g.to) for (let j = k + 1; j < b; j++) if (starts(at(j), j)) { to = j; break; }
    const page = pageOf(of, got, from, to);
    s.path.add(page);
    place(g, page);
  }
  return at(k).id;
}

// ─── Holes: what a read left out of a tool's result ────────────────────────
// The face cuts an entry's tool results to a few screens (its `bound.rs`):
// each cut string keeps its ends with a hole between, a line of its own,
// `MARK FROM TO OF MARK`, MARK a character the entry names (`cut`) that
// none of its text holds. The page draws each as its own element, saying
// how much was left out, with a button that reads the whole entry and draws
// it again in its place.
const holeIn = (mark) => new RegExp(`${mark}(\\d+) (\\d+) (\\d+)${mark}\\n?`, "g");
// The bytes the holes of entry `e` left out.
export const leftOut = (e) => e.cut ? [...e.content.matchAll(holeIn(e.cut))].reduce((n, [, from, to]) => n + (+to - +from), 0) : 0;
// Each hole of entry `e` in `node`, which draws some of it, as the page's
// own element; with Show all unless `plain`. Returns `node`.
function holes(node, e, plain) {
  if (!e?.cut) return node;
  const found = /** @type {Text[]} */ ([]), walk = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
  for (let n; (n = walk.nextNode());) if (n.nodeValue.includes(e.cut)) found.push(/** @type {Text} */ (n));
  for (const n of found) {
    const into = new DocumentFragment();
    let last = 0;
    for (const m of n.data.matchAll(holeIn(e.cut))) {
      into.append(n.data.slice(last, m.index), hole(e, +m[2] - +m[1], plain));
      last = m.index + m[0].length;
    }
    into.append(n.data.slice(last));
    n.replaceWith(into);
  }
  return node;
}
// Bracketed, so text copied across it says what it lacks; its button isn't
// copied (card.css).
function hole(e, bytes, plain) {
  const h = el("span", "hole", `[… ${size(bytes)} not shown …]`);
  h.title = "Left out of what the tool returned, so the chat opens fast";
  if (plain) return h;
  const b = el("button", "btn", "Show all");
  b.type = "button";
  b.title = "Load and show the whole of this result";
  b.onclick = (ev) => { ev.stopPropagation(); showAll(e.id, b); };
  h.append(b);
  return h;
}
const size = (bytes) => bytes < 1024 ? `${bytes} B` : bytes < 1024 ** 2 ? `${(bytes / 1024).toFixed(1)} KB` : `${(bytes / 1024 ** 2).toFixed(1)} MB`;
// Entry `e` with `content`, its whole, in place of its cut one.
const whole = ({ cut: _cut, ...e }, content) => ({ ...e, content });
// Entry `id` read whole (`/entry/ENTRY`) and drawn again in its place, and
// whole each time it is read again while the log is open.
export async function showAll(id, button = null) {
  const s = theLog(), chunk = $(`.chunk[data-entry="${id}"]`, logEl), page = chunk?.page;
  if (!page) { fail(`showing all of entry ${id}`, new Error("it is not on a page of the log")); return; }
  if (button) button.disabled = true;
  const content = await fetch(`/entry/${id}`, { cache: "no-store", signal: s.abort.signal })
    .then((r) => { if (!r.ok) throw new Error(`HTTP ${r.status}`); return r.text(); })
    .catch((err) => { if (!s.abort.signal.aborted) fail(`loading all of entry ${id}`, err); return null; });
  if (content === null || logState !== s || !chunk.isConnected) { if (button) button.disabled = false; return; }
  const k = page.chunks.indexOf(chunk), d = page.of.d, group = d.group;
  s.whole.set(id, content);
  page.entries[k] = whole(page.entries[k], content);
  keep(() => {
    unwatch(s, chunk);
    d.group = null;
    const fresh = drawChunk(page, k, byId[s.id]);
    d.group = group;
    chunk.replaceWith(fresh);
    if (k === 0 || k === page.chunks.length - 1) s.nearby.observe(fresh);
  });
}

// Entry `i` of `chain` into `into`, after the compaction it carries. Each
// is contained: one that throws while drawing costs only what it drew.
function drawEntry(s, into, chain, i, t, part, before = chain[i - 1]) {
  const e = chain[i];
  contain(s, into, `the compaction before entry ${e.id} of task ${t.id}`, () => {
    const carry = !s.exact && carryBefore(chain, i, before);
    if (carry) into.append(compaction(carry, t));
  });
  contain(s, into, `entry ${e.id} of task ${t.id}`, () => {
    if (s.exact) exactEntry(into, e);
    else entry(s, into, e, t, before, part);
  });
}
// `draw` into `into`; if it throws, what it drew is taken back and a line
// says so in its place.
function contain(s, into, what, draw) {
  const had = into.childNodes.length;
  try { draw(); } catch (err) {
    closeGroup(s);
    while (into.childNodes.length > had) into.lastChild.remove();
    into.append(broken(what, err));
  }
}
// What shows in place of something in the log that threw while drawing, so
// it costs only itself: the error goes to the brain's log as a page error.
function broken(what, err) {
  fail(`drawing ${what}`, err);
  return el("div", "entry card ended", `This could not be drawn (${err}); the page reported it to the brain's log.`);
}

function exactEntry(into, e) {
  const div = el("div", `exact-entry ${e.role}`);
  const who = e.role[0].toUpperCase() + e.role.slice(1);
  div.append(el("div", "who", e.role === "root" ? `${who}: ${e.model}` : who));
  if (e.role === "root") {
    const system = el("div", "io"), tools = el("div", "io");
    div.append(system, tools);
    rootValues(e).then(([s, t]) => { system.textContent = s; tools.textContent = t; },
      (err) => div.append(broken(`the system prompt and tools of entry ${e.id}`, err)));
  } else { const c = parse(e.content); div.append(el("div", "io", c === undefined ? e.content : JSON.stringify(c, null, 2))); }
  into.append(holes(div, e));
}
// The root's system prompt and tools, which come by reference: fetched when
// shown, and kept only as what draws them.
const rootValues = (e) => Promise.all([e.system, e.tools].map((v) =>
  fetch(`/value/${v.value}`, { cache: "no-store" }).then((r) => { if (!r.ok) throw new Error(`HTTP ${r.status} for value ${v.value}`); return r.text(); })));

export function blocksOf(e) {
  let c = parse(e.content);
  if (c === undefined) c = e.content;
  if (typeof c === "string") c = [{ type: "text", text: c }];
  return Array.isArray(c) ? c : [];
}

// `only` draws part of a message: its tool results ("results"), or all
// but them ("words").
function entry(s, into, e, t, before, only) {
  if (e.role === "root") { into.append(rootEntry(e)); return; }
  const blocks = blocksOf(e);
  // What the harness sent: each block as whoever wrote it, by the face's
  // account of the request that sent it. Max's words are his bubbles; the
  // harness's labels for them are not shown.
  if (e.role === "user") {
    const by = e.by || [];
    let run = null; // Max's bubble or the mandate's card a block continues
    // A compaction's carry keeps his words from what it replaced: the
    // harness handing them back, so a note of his words, not a new turn.
    const carry = by.some((w) => w?.by === "compacted");
    blocks.forEach((b, k) => {
      const who = by[k] || { by: "harness" };
      // One message of his may have the harness's labels between its parts.
      if (run && who.by !== "label" && (run.by !== who.by || (run.by === "max" && run.at !== who.at))) run = null;
      if (b.type === "tool_result") {
        if (only === "words") return;
        result(s, b, who, e);
        const r = who.run && s.rows.get(b.tool_use_id);
        if (r) tell(theLog(), r, who.run);
        return;
      }
      if (only === "results") return;
      closeGroup(s);
      const his = who.by === "max" && !carry;
      if (b.type === "image" && !his) { into.append(image(b.source)); return; }
      if ((b.type !== "text" && !his) || who.by === "label") return;
      const text = b.text || "";
      if (who.by === "max" && carry) {
        if (run) { run.text += `\n${text}`; run.el.lastChild.replaceWith(quiet(run.text, true)); return; }
        run = { by: "max", at: who.at, text, el: el("div", "note kept") };
        const w = el("span", "who", "Max wrote");
        w.title = `Carried from the work it replaced; he wrote it at ${clock(who.at)}`;
        run.el.append(w, quiet(text, true));
        into.append(run.el);
      } else if (his) {
        if (!run) {
          const mine = run = { by: "max", at: who.at, el: el("div", "entry said"), bubble: null, on: null, said: [] };
          // His message: edit it where the brain can go back to before it,
          // unless the agent finished and is read-only.
          if (e.edit && !s.past && !readOnly(t) && !$(".moves", into)) {
            mine.el.append(moves([
              ["edit", "Edit", "Edit this message: it stops if it is working, the box holds it, and sending replaces it and what followed", () => editMessage(t.id, before?.id, mine.said)],
            ]));
          }
          into.append(mine.el);
        }
        const add = (node) => { const m = $(".moves", run.el); m ? m.before(node) : run.el.append(node); return node; };
        if (b.type === "text") {
          run.said.push(saidOn(text, who.on));
          if (run.bubble && sameOn(run.on, who.on)) run.bubble.lastChild.appendData(`\n${text}`);
          else { run.bubble = add(bubble(text, run.on = who.on)); run.bubble.title = clock(who.at); }
        } else {
          run.said.push(b);
          add(b.type === "image" ? image(b.source) : el("div", "bubble", named(b)));
        }
      } else if (who.by === "prompt") {
        into.append(prompted(who.prompt, text));
      } else if (who.by === "compacted") {
        // The harness's framing is its note; the summary is the agent's
        // own, one row like a tool call's, opened to all of it.
        const carried = text.match(/^What you carried:\n\n([\s\S]*)$/);
        if (!carried) { into.append(note(text)); return; }
        const card = el("div", "fold one");
        card.append(foldRow("Carried", firstLine(carried[1]), "", () => [markdown(carried[1])]));
        into.append(card);
      } else if (who.by === "brief" || who.by === "mandate") {
        if (!run) {
          run = { by: who.by, el: mandateCard(who.by === "brief" ? "Given with its mandate" : `From ${byId[t.owner]?.name || "its owner"}`) };
          into.append(run.el);
        }
        $(".body", run.el).append(markdown(text));
      } else {
        const n = note(text);
        // The end of background work, told once: no line of its own to open.
        if (who.whole && by[k + 1]?.whole !== who.whole) n.append(openWhole(who.whole));
        into.append(n);
      }
    });
    return;
  }
  // The assistant's turn: its words read as prose; its tool uses as steps.
  closeGroup(s);
  for (const b of joined(blocks.map(toHim))) {
    if (b.type === "thinking") {
      if (!b.thinking) continue;
      const d = el("details", "thought"); d.dataset.of = e.id; d.append(el("summary", null, b.thinking.trim()));
      d.title = "Its thinking";
      (s.group ? s.group.el : into).append(d);
    } else if (b.type === "text") {
      closeGroup(s);
      into.append(passage(b.text || ""));
    } else if (b.type === "tool_use" || b.type === "server_tool_use") {
      step(s, into, b, t);
    } else if (b.type === "web_search_tool_result" || b.type === "web_fetch_tool_result") {
      served(s, b);
    }
  }
  const r = e.response;
  if (r && r.ended) {
    const meta = el("div", "meta");
    for (const [text, title] of [
      [clock(r.ended), "When it ended"], [`${((r.ended - r.sent) / 1000).toFixed(1)}s`, "How long it took"],
      [`${modelName(r.model)}${r.effort ? ` ${r.effort}` : ""}`, "The model, and its effort"],
      [`${kTokens(r.context)} context`, "The context it was sent"], [`${kTokens(r.output)} out`, "What it wrote"],
    ]) { const s = el("span", null, text); s.title = title; meta.append(s); }
    // A turn of only tools keeps its timing on its last step, so a folded group shows one.
    (s.group ? s.group.rows[s.group.rows.length - 1] : into).append(meta);
  }
}

// What an agent tells Max with `message` is its words, like any it writes
// him; `find.rs` (`said`) searches it as that.
const toHim = (b) => b.type === "tool_use" && b.name === "message" && b.input?.to === "max" && typeof b.input.words === "string" ? { type: "text", text: `\n\n${b.input.words}\n\n` } : b;
// An agent's words to Max.
export function passage(text) {
  const p = cited(markdown(text));
  p.classList.add("entry");
  const copy = icon("copy", "copy", "Copy");
  copy.onclick = () => copied(copy, text.trim(), richly(text));
  p.append(copy);
  return p;
}

// The root, marked up, as one folded block like a round of tool calls: the
// system prompt as it reads, a section to each of its blocks, then each tool
// by its name and the first line of what it says it does, opened to the rest
// and its parameters.
function rootEntry(e) {
  const d = fold(el("span", "what", `System prompt and ${e.tools?.count ?? "its"} tools`), el("span", "n", modelName(e.model)));
  // Folded it shows only its head, so the rest is fetched and drawn the first time it opens.
  let drawn = false;
  $(".head", d).addEventListener("click", () => {
    if (drawn) return;
    drawn = true;
    rootValues(e).then(([system, tools]) => rootBody(d, system, parse(tools) || []))
      .catch((err) => d.append(broken(`the system prompt and tools of entry ${e.id}`, err)));
  });
  return d;
}
function rootBody(d, text, tools) {
  const system = parse(text);
  for (const b of Array.isArray(system) ? system : [{ text }]) {
    const section = markdown(b.text || "");
    section.classList.add("section");
    d.append(section);
  }
  for (const { name, description = "", input_schema, ...rest } of tools) {
    const [first, ...more] = description.split("\n");
    d.append(foldRow(name, first, "", () => [...(more.join("").trim() ? [markdown(more.join("\n"))] : []), params(input_schema || rest)]));
  }
}
// A tool's parameters, each by its name and what it is for, a list of
// records by the fields of each.
function params(schema) {
  const d = el("div", "args");
  for (const [k, p] of Object.entries(schema?.properties || {})) {
    const v = el("div", "v");
    const inner = p.items?.properties ? p.items : p.properties ? p : null;
    if (p.description || !inner) v.append(markdown(p.description || p.type || ""));
    if (inner) v.append(params(inner));
    const f = el("div", "arg");
    f.append(el("span", "k", schema.required?.includes(k) ? k : `${k}?`), v);
    d.append(f);
  }
  return d;
}

// A line that `act`s at a tap, and at Enter or Space from the keyboard, as a
// button does; it holds links and buttons of its own, so it can't be one.
function onPress(line, act) {
  line.role = "button";
  line.tabIndex = 0;
  // The line stays under the pointer, so pressing it again undoes it: at the
  // log's end the browser would keep the end in view instead.
  const press = () => {
    scrollEl.style.overflowAnchor = "none";
    act();
    nextFrame().then(() => { scrollEl.style.overflowAnchor = ""; });
  };
  line.onclick = (e) => { if (!e.target.closest("a, button")) press(); };
  line.onkeydown = (e) => { if (e.target === line && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); press(); } };
}

// A block that folds to one line, its head, opened to rows that each open
// in turn: a round of tool calls, or the root.
function fold(...head) {
  const d = el("div", "fold folded");
  const h = el("div", "line head");
  h.append(...head);
  onPress(h, () => d.classList.toggle("folded"));
  d.append(h);
  return d;
}
// A row of such a block: its name and summary, opened (`row.open(true)`)
// to what `build` makes, which is made as it opens and let go as it closes,
// so a chat costs what it shows; opened again while open, it is made anew.
function foldRow(name, summary, glimpse, build) {
  const row = el("div", "row"), line = el("div", "line"), detail = el("div", "detail");
  line.append(el("span", "tool", name));
  // The summary says what the call is for; its arguments are one click further.
  line.append(summary ? el("span", "sum", summary) : el("span", "gist", glimpse));
  row.open = (on) => {
    row.classList.toggle("expanded", on);
    row.whole = null;
    if (logState) unwatch(logState, detail);
    detail.replaceChildren(...(on ? build() : []));
  };
  onPress(line, () => row.open(!row.classList.contains("expanded")));
  row.append(line, detail);
  return row;
}

// A compaction, as it happened, where its new context starts: what it
// replaced, drawn once Max scrolls up to it; the harness's words the agent
// compacted on, and its compaction call; then a line across. The new
// context follows: a fresh one's root, then the carry.
const isCarry = (e) => e?.by?.some((w) => w?.by === "compacted");
// The carry whose compaction is drawn before entry `i`, and the checkpoint
// it went back to (none for a fresh context): a fresh context's before its
// root, or before itself on a page its root isn't on; one onto a checkpoint
// before itself.
function carryBefore(chain, i, before) {
  if (chain[i].role === "root") return isCarry(chain[i + 1]) ? { carry: chain[i + 1] } : null;
  if (!before || chain[i - 1]?.role === "root" || !isCarry(chain[i])) return null;
  return { carry: chain[i], onto: before.role === "root" ? undefined : before.id };
}
function compaction({ carry, onto }, t) {
  const from = carry.by.find((w) => w?.by === "compacted").from;
  const box = el("div", "compaction");
  const earlier = el("div", "earlier", "Earlier context"), last = el("div"), line = el("div", "divider");
  line.append(el("span", null, onto ? "Compacted back to a checkpoint" : "Compacted into a new context"));
  box.append(earlier, last, line);
  box.dataset.carry = carry.id;
  const s = theLog();
  // Its last two entries (the compaction call, and the message it answered)
  // and where the checkpoint it went back to lies in it. `within`, the
  // context it replaced, once what it draws of it is known: null if that is
  // only its last two.
  box.within = Promise.all([readRange(s, from, "limit=2"), onto ? readRange(s, from, `around=${onto}&limit=1`) : null]).then(([tail, back]) => {
    if (!tail || logState !== s || (onto && !back)) return null;
    const end = tail.length - 1, at = (i) => tail.entries[i - tail.at];
    // A checkpoint the context it replaced doesn't hold (the face's reset)
    // leaves all of that context to draw.
    const start = onto && !back.reset ? back.at + 1 : 0;
    const call = at(end).role === "assistant" && blocksOf(at(end)).some((b) => b.type === "tool_use" && b.name.startsWith("compact"));
    // The message the call answered: its words show with the call, its
    // results with the calls above that they answer.
    const said = call && end - 1 >= start && at(end - 1)?.role === "user" ? end - 1 : -1;
    if (call) {
      line.lastChild.textContent += ` at ${clock(at(end).response?.ended)}`;
      keep(() => {
        const d = { rows: new Map(), group: null, past: true };
        if (said >= 0) drawPast(d, last, tail.entries, said - tail.at, t, "words");
        drawPast(d, last, tail.entries, end - tail.at, t);
      });
    } else line.lastChild.textContent = "Full: the harness started the context again";
    const to = call ? end : end + 1;
    if (start >= to) { earlier.remove(); return null; }
    // What it replaced, read as pages as he nears it: a gap for all of it.
    const of = { head: from, lo: start, hi: to, end: call ? at(end).id : null, d: { rows: new Map(), group: null, past: true },
      only: (i) => i === said ? "results" : undefined, parts: [] };
    const body = el("div", "replaced"), g = gap(of, start, to, (to - start) * GUESS);
    of.parts.push(g);
    body.append(g.el);
    keep(() => earlier.after(body));
    return of;
  });
  return box;
}
// Entry `i` of `entries`, a context that is no longer the task's, into
// `into`, or the part of it `only` names.
function drawPast(d, into, entries, i, t, only) {
  const chunk = el("div", "chunk");
  chunk.dataset.entry = entries[i].id;
  drawEntry(d, chunk, entries, i, t, only);
  into.append(chunk);
}
// A change that leaves what Max sees where it was. At the log's end that is
// the end, unless he is on his way to an entry (`land`); above it, the block at
// the top of the view (the innermost, where a context a compaction replaced is
// drawn inside one; and never all of such a context, which can grow under its
// own top, above his words) is read before the change and put back in the same frame,
// so whatever the change adds or takes away above it, the text under his eyes
// does not move. Past them all it is the chat's page. The browser rounds a
// scroll to a whole pixel, so a block still within one of where the last change
// was to leave it (`kept`) is put back there: a read drawn in many slices
// would creep otherwise.
let kept = { at: null, y: 0 };
export function keep(change) {
  const at = atTop(".chunk, .chunk > *, .compaction > :not(.replaced)").at ?? leafEl;
  let y = at.getBoundingClientRect().top;
  if (kept.at === at && Math.abs(kept.y - y) < 1) y = kept.y;
  kept = { at, y };
  change();
  const s = logState;
  if (atEnd && !s?.at && !s?.landing) scrollEl.scrollTop = scrollEl.scrollHeight;
  else if (at.isConnected) scrollEl.scrollTop += (at.getBoundingClientRect().top - y) / shrunk();
  glideOn();
}
// How much smaller than its size the log shows, as a card flies: a distance
// on the screen over it is one in the log.
export const shrunk = () => scrollEl.getBoundingClientRect().height / scrollEl.offsetHeight || 1;

// Words in a bubble on the right: Max's, or what his user is to an agent.
// When and how they were sent is on hover. A picture shows where it is served,
// and before that as its name.
export function said(text, when, cls = "") {
  const d = el("div", `entry said ${cls}`);
  const words = parse(text);
  const parts = Array.isArray(words) ? words.map((w) => w.source?.url ? w : saidOn(w.text ?? named(w), w.on)) : [saidOn(text)];
  for (const [i, p] of parts.entries()) {
    if (p.source) { d.append(image(p.source)); continue; }
    if (i > 0 && !parts[i - 1].source && sameOn(p.on, parts[i - 1].on)) { d.lastChild.lastChild.appendData(`\n${p.text}`); continue; }
    const b = bubble(p.text, p.on);
    if (when) b.title = when;
    d.append(b);
  }
  openable(d, () => [...d.children].some((b) => b.matches(".bubble") && b.scrollHeight > b.clientHeight + 1));
  return d;
}
// Beside words he said on something, what it was.
function bubble(text, on) {
  const b = el("div", "bubble");
  if (on) b.append(thumb(on));
  b.append(text);
  return b;
}
// A picture or file he sent, where only its name is shown.
const named = (b) => `[${b.title || b.type}]`;
// A standard prompt, as the act it is: an abandon, his or the agent's
// owner's; in records from before, his Done, and his Stop, which parked
// it. The harness's instruction is a line under it, in full
// when clicked. Other standard prompts are the harness's notes.
const PROMPTS = { Done: "Done", Tidy: "Abandon", Park: "Stop" };
function prompted(prompt, text) {
  if (!PROMPTS[prompt]) return note(text);
  const d = said(PROMPTS[prompt], null, "prompt");
  d.append(quiet(text));
  return d;
}
function note(text) {
  const n = el("div", "note");
  n.append(quiet(text));
  return n;
}
// What its CSS cuts short (`cutShort` says when) opens to all of it at a
// tap on itself or Enter, and closes again at another; what fits has no
// affordance, and Tab passes it.
// The open log's `cuts` watches each one's size.
function openable(node, cutShort) {
  node.cutShort = cutShort;
  node.addEventListener("click", (e) => {
    if (node.classList.contains("cut") && !e.target.closest("a, button") && !getSelection().toString()) node.classList.toggle("full");
  });
  node.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && e.target === node && node.classList.contains("cut")) node.classList.toggle("full");
  });
  theLog().cuts.observe(node);
}
// The harness's words, one quiet line of Markdown. Max's words it hands
// back are plain, as his bubbles are.
function quiet(text, plain) {
  const q = plain ? el("div", "prose") : markdown(text.replace(/^\[harness\] /, ""));
  if (plain) q.append(el("div", "plain", text));
  q.classList.add("quiet");
  openable(q, () => {
    const parts = [...q.children].filter((c) => !c.matches(".raw-toggle"));
    return parts.length > 1 || parts.some((c) => c.scrollWidth > c.clientWidth || c.scrollHeight > c.clientHeight + 1 || (c.matches(".plain") && c.textContent.includes("\n")));
  });
  return q;
}
// A passage's citations as the links they are.
function cited(root) {
  for (const a of root.querySelectorAll('a[title^="cite: "]')) { a.className = "cite"; a.title = a.title.slice(6); }
  return root;
}
// What Max copies: plain text, and `html` where he pastes it somewhere that
// takes rich text.
async function copied(button, text, html) {
  const item = window.ClipboardItem && new ClipboardItem({
    "text/plain": new Blob([text], { type: "text/plain" }), "text/html": new Blob([html], { type: "text/html" }),
  });
  await (item ? navigator.clipboard.write([item]) : navigator.clipboard.writeText(text));
  $("svg", button).innerHTML = ICONS.tick;
  setTimeout(() => { $("svg", button).innerHTML = ICONS.copy; }, 1200);
}
// A passage's HTML, made from its Markdown.
function richly(text) {
  const passage = document.createElement("template");
  passage.innerHTML = proseHtml(text);
  cited(passage.content);
  return passage.innerHTML;
}

// Copy, on one quote or block of code: a draft he is to send, or a command,
// without the words around it. One button for them all, over the block his
// mouse is on or he last tapped, where the block's top is or, above the
// view, where the view's is.
const partCopy = icon("copy", "copy-part", "Copy this part"), laneEl = $(".lane", scrollEl);
let part = null;
partCopy.hidden = true;
laneEl.append(partCopy);
function aimCopy(at) {
  if (at === partCopy || partCopy.contains(at)) return;
  part = at?.closest?.(".prose:not(.quiet, .raw) :is(pre, blockquote), .sheet :is(pre, blockquote)") ?? null;
  partCopy.hidden = !part;
  if (!part) return;
  const block = part.getBoundingClientRect(), lane = laneEl.getBoundingClientRect(), view = scrollEl.getBoundingClientRect();
  partCopy.style.top = `${Math.max(block.top, view.top) - lane.top}px`;
  partCopy.style.right = `${lane.right - block.right}px`;
}
scrollEl.addEventListener("pointerover", (e) => { if (e.pointerType === "mouse") aimCopy(e.target); });
scrollEl.addEventListener("pointerleave", (e) => { if (e.pointerType === "mouse") aimCopy(null); });
scrollEl.addEventListener("click", (e) => { if (e.pointerType !== "mouse") aimCopy(e.target); });
addEventListener("pointerdown", (e) => { if (e.pointerType !== "mouse") aimCopy(e.target.closest?.(".copy-part")); }, { capture: true });
partCopy.onclick = () => copied(partCopy, part.innerText.trim(), part.matches("pre") ? part.outerHTML : part.innerHTML);

// One response's tool calls, with no words between them, are one block, folded
// to what they did: each call's summary in turn, or the tools' names when
// the calls have none. A block of one call is just its row.
function step(s, into, b, t) {
  if (!s.group) {
    const g = fold();
    s.group = { el: g, head: $(".head", g), rows: [] };
    into.append(g);
  }
  const { row } = toolRow(s, b, t);
  s.group.el.append(row);
  s.group.rows.push(row);
  groupHead(s.group);
}
function groupHead(g) {
  const n = g.rows.length;
  g.el.classList.toggle("one", n === 1);
  if (n === 1) return;
  const what = el("span", "what");
  what.append(...g.rows.flatMap((r, i) => [...(i ? [" → "] : []), el("span", "tool", $(".tool", r).textContent)]));
  g.head.replaceChildren(what, el("span", "n", `${n} calls`));
}
function closeGroup(s) { s.group = null; }

const FILES = /\.(md|markdown|svg|html?|txt|json|rs|py|js|ts|toml|ya?ml|sh|css)$/i;
// A call's row: its tool, the agent's summary of it (its input's last
// field, `summary`), and a glimpse of its real arguments; opened, its input
// and result. A compaction carries on with its `carry`; one recorded before
// `carry` existed has its text in `summary` instead. A program's own call
// names the `agents` it started, and until it is opened its input is `part`
// of itself. Returns the row's record.
export function toolRow(s, b, t) {
  let input = b.input || {};
  if (b.name.startsWith("compact") && input.carry === undefined) {
    const { summary: carry, ...rest } = input;
    input = { ...rest, carry };
  }
  const inner = b.name === "background" ? input.input || {} : input;
  const name = b.name === "background" ? `${input.tool} ↷` : input.background ? `${b.name} ↷` : b.name;
  const said = input.summary ?? inner.summary;
  const summary = typeof said === "string" ? said : "";
  // Opened: its input, then what came of it as far as it has come.
  const tool = b.name === "background" ? input.tool : b.name;
  const r = { b, tool, inner, agents: b.agents, results: new Map(), open: new Set(), found: null, live: null, res: null, whole: null, v: 0, ran: null, list: null, following: false };
  const row = r.row = foldRow(name, summary, gist(inner), () => [
    readable(unsummarised(input, b.name === "background")), ...(r.found ? [r.found()] : []), ...(r.ran ? [calls()] : []), ...(r.live ? [r.live] : []), ...(r.res?.() ?? []),
  ]);
  // A program's calls, between it and its result, let go as it closes.
  const calls = () => { if (!r.list) r.list = ranList(theLog(), r, t); r.list.read(); return r.list.el; };
  if (tool === "run") { const open = row.open; row.open = (on) => { open(on); if (!on) r.list = null; }; }
  const opened = row.open;
  row.open = (on) => { opened(on); if (on && r.whole) row.whole = drawWhole(theLog(), r); };
  row.dataset.use = b.id;
  const line = $(".line", row);
  // A compaction call has no result: the context it would go to is gone.
  const compact = b.name.startsWith("compact");
  line.append(el("span", compact ? "st" : "st run", compact ? "✓" : ""));
  const path = inner.path;
  if (path && FILES.test(path) && tool === "write" && !b.part) {
    const open = icon("open", "open-file", "Open"); open.onclick = (e) => { e.stopPropagation(); viewFile(path, inner.content); };
    line.insertBefore(open, line.lastChild);
  }
  // A present: the page it put in front of Max, as it stands now.
  if (b.name === "present" && detailOf(t.id).page !== null) {
    const open = icon("open", "open-file", "Go to the page");
    open.onclick = (e) => { e.stopPropagation(); s.follow = false; toSheet(); };
    line.insertBefore(open, line.lastChild);
  }
  // What a spawn, or a program, started, under its parameters.
  if (tool === "spawn" || tool === "run") {
    row.members = el("div", "members");
    row.append(row.members);
  }
  s.rows.set(b.id, r);
  fillMembers(s, b.id);
  return r;
}
function unsummarised(input, wrapped) {
  const { summary: _summary, ...rest } = input;
  if (wrapped && rest.input && typeof rest.input === "object") { const { summary: _summary, ...inner } = rest.input; rest.input = inner; }
  return rest;
}
// What the provider's web search or fetch found, in the row of its use.
function served(s, b) {
  const r = s.rows.get(b.tool_use_id);
  if (!r) return;
  const c = b.content, failed = c && !Array.isArray(c) && c.error_code;
  const st = $(".st", r.row);
  st.className = `st${failed ? " bad" : ""}`;
  st.textContent = failed ? "Failed" : "✓";
  const found = Array.isArray(c) ? c.filter((x) => x.url) : c?.url ? [{ url: c.url, title: c.content?.title }] : [];
  r.found = () => {
    const out = el("div", "io found");
    if (failed) out.textContent = c.error_code;
    for (const x of found) {
      const a = el("a", null, x.title || x.url);
      a.href = x.url; a.target = "_blank"; a.rel = "noopener";
      const li = el("div"); li.append(a, el("span", "host", ` ${new URL(x.url).host}${x.page_age ? `, ${x.page_age}` : ""}`)); out.append(li);
    }
    return out;
  };
  if (r.row.classList.contains("expanded")) r.row.open(true);
}
// Consecutive text blocks read as one passage: a cited answer comes as
// many small blocks, each cited one followed by links to its sources.
function joined(blocks) {
  const out = [];
  for (const b of blocks) {
    if (b.type !== "text") { out.push(b); continue; }
    const urls = [...new Set((b.citations || []).map((c) => c.url).filter(Boolean))];
    const text = (b.text || "") + urls.map((u) => {
      const title = (b.citations.find((c) => c.url === u)?.title || u).replace(/["\\]/g, "");
      return ` [${new URL(u).host.replace(/^www\./, "")}](${u} "cite: ${title}")`;
    }).join("");
    const prev = out[out.length - 1];
    if (prev?.type === "text") prev.text += text;
    else out.push({ type: "text", text });
  }
  return out;
}
// The agents a call started: a pill to each while it works, and once it
// is done a line, opened to its part of the call's result (a program's
// stay pills: what they said is in the calls it made). Each name goes
// to the agent. A part no agent here answers to (one the map has not
// shown yet) is a line by its name alone.
export function fillMembers(s, toolUse) {
  const r = s.rows.get(toolUse);
  if (!r?.row.members) return;
  const members = (r.agents ? r.agents.flatMap((id) => byId[id] ?? []) : startedBy(toolUse)).sort(order);
  const partOf = (m) => r.results.has(m.name) ? m.name : shortName(m);
  const drawn = (m) => [m.id, look(m).cls, shortName(m)];
  const working = members.filter((m) => r.tool === "run" || (!isDone(m) && !r.results.has(partOf(m))));
  const named = new Set(members.map(partOf));
  // Each line by what it shows, so only what changed is drawn again.
  const told = (name) => r.results.has(name) ? r.v : null;
  reconcile(r.row.members, [
    ...members.filter((m) => !working.includes(m)).map((m) => [JSON.stringify([drawn(m), partOf(m), told(partOf(m))]), () => memberLine(r, partOf(m), m)]),
    ...[...r.results.keys()].filter((n) => !named.has(n)).map((n) => [JSON.stringify([n, told(n)]), () => memberLine(r, n, null)]),
    ...(working.length > 0 ? [[JSON.stringify(working.map(drawn)), () => { const pills = el("div", "chips"); pills.append(...working.map(chip)); return pills; }]] : []),
  ]);
}
// `into`'s children made those `want` names, in order, each `[key, make]`:
// a child drawn under its key stays as it is, and in its place while only
// others come and go; `make` draws one only for a key not drawn, and a child
// whose key is gone goes.
export function reconcile(into, want) {
  const times = new Map(), wanted = new Map(want.map(([named, make]) => {
    // The same key twice (the same words sent twice) is two children.
    const n = times.get(named) ?? 0;
    times.set(named, n + 1);
    return [`${named}#${n}`, make];
  }));
  for (const c of [...into.children]) if (!wanted.has(c.key)) c.remove();
  const had = new Map([...into.children].map((c) => [c.key, c]));
  let at = into.firstElementChild;
  for (const [key, make] of wanted) {
    const c = had.get(key) ?? Object.assign(make(), { key });
    if (c === at) at = at.nextElementSibling;
    else into.insertBefore(c, at);
  }
}
function memberLine(r, name, m) {
  const said = r.results.get(name);
  const d = el("div", `member${r.open.has(name) ? " open" : ""}${said === undefined ? "" : " has"}`);
  const line = el("div", "line");
  line.append(m ? chip(m) : el("span", "tool", name), el("span", "gist", said === undefined ? "" : firstLine(said)));
  d.append(line);
  if (said === undefined) return d;
  // Its words are drawn as it opens, and let go as it closes.
  const open = (on) => {
    d.classList.toggle("open", on);
    if (on) d.append(holes(markdown(said), r.entry));
    else $(":scope > .prose", d)?.remove();
  };
  d.show = () => { if (!r.open.has(name)) { r.open.add(name); open(true); } };
  onPress(line, () => { if (r.open.delete(name)) open(false); else d.show(); });
  if (r.open.has(name)) open(true);
  return d;
}
const firstLine = (text) => text.split("\n").map((l) => l.replace(/^[#>*\-\s]+/, "").replace(/[*_`]/g, "")).find((l) => l.trim()) || "";
function chip(m) {
  const a = el("a", `chip${isDone(m) ? " done" : ""}`);
  a.href = `#${m.id}`;
  a.onclick = (e) => { if (e.button || e.ctrlKey || e.metaKey) return; e.preventDefault(); go(m.id); };
  a.append(chipDot(m), shortName(m));
  hoverable(a, m.id);
  return a;
}
// A spawn's result, by the name `input` gave each agent it started
// (harness-program's `meta::result`): all of it, for the one agent of a call
// that has `settled` and was not told only that its agent started; or, for a
// call that listed several, each one's part, after `## name` alone in a text
// block.
function parts(content, input, settled) {
  if (!Array.isArray(content)) return null;
  const names = new Set(memberNames(input)), out = new Map();
  if (one(input)) {
    if (!settled || input.background || input.for_max) return null;
    return out.set(input.name, content.map((x) => x.type === "text" ? x.text : `[${x.type}]`).join("\n\n"));
  }
  let name = null;
  for (const b of content.map((x) => x.type === "text" ? x.text : `[${x.type}]`)) {
    const head = /^## ([^\n]+)$/.exec(b);
    if (head && names.has(head[1])) { name = head[1]; out.set(name, ""); continue; }
    if (name === null) return null;
    out.set(name, [out.get(name), b].filter((x) => x).join("\n\n"));
  }
  return out;
}
// Moving the chat: a row of small buttons under an entry, refused with
// the reason while the task cannot move.
function moves(list) {
  const row = el("div", "moves");
  for (const [glyph, label, title, run] of list) {
    const b = el("button", "mv");
    b.innerHTML = `<svg viewBox="0 0 24 24">${ICONS[glyph]}</svg>`;
    b.append(label);
    b.type = "button"; b.title = title;
    b.onclick = (ev) => { ev.stopPropagation(); run(); };
    row.append(b);
  }
  return row;
}
// An entry's versions: the arrows between its siblings, and how many times
// the model gave it, when more than once.
function versionArrows(v, role) {
  const d = el("div", `versions ${role}`);
  const go = (to, word) => {
    const b = el("button", "mv", word);
    b.type = "button"; b.disabled = !to;
    b.title = word === "‹" ? "The version before" : "The version after";
    b.onclick = (ev) => { ev.stopPropagation(); moveBack(to); };
    return b;
  };
  if (v.of) d.append(go(v.prev, "‹"), el("span", "n", `${v.n}/${v.of}`), go(v.next, "›"));
  if (v.tries) {
    const n = el("span", "tries", `Said ${v.tries} times`);
    n.title = `Asked ${v.tries} times: the model gave these same words each time`;
    d.append(n);
  }
  return d;
}
// Why the task cannot be moved now, if it cannot. One that is working can
// be once it stops: an edit stops it first.
export function unmovable(t) {
  if (!t) return "no task";
  if (isDone(t)) return "it has finished";
  if (t.waiting?.kind === "starting") return "it is starting";
  return null;
}
export const working = (t) => ["model", "calls"].includes(t.waiting?.kind);
// Another version: one that is working stops first, and moves there once
// the stop has landed, since a task moves only while it waits.
async function moveBack(to) {
  const s = logState, t = byId[s?.id];
  const blocked = unmovable(t);
  if (blocked) return say(`Version: ${blocked}`, true);
  if (!to) return;
  if (working(t)) {
    s.back = to;
    const why = await act(halt(t));
    if (why) { s.back = null; say(`Version: ${why}`, true); }
    return;
  }
  const why = await act({ Task: [t.id, { Moved: { Back: { to } } }] });
  if (why) say(`Version: ${why}`, true);
}

// How a call ended, on its row: stopped on request is quiet, not a failure.
// Background work may be running still.
export function ended(row, how) {
  const st = $(".st", row);
  st.className = `st${how === "failed" ? " bad" : ""}`;
  st.textContent = { completed: "✓", stopped: "Stopped", running: "Running" }[how] ?? "Failed";
  // Its output stays open as far as it got, but no longer as live.
  row.classList.replace("live", "watched");
}
// A tool use's result, from entry `e`, shown in its row: again, if a move
// back drew it anew, or Max asked for all of it. Of `who` it is by, `stopped`
// says it was stopped on request, and `whole` is the value that holds all it
// returned, if this is a cut of it.
export function result(s, b, who, e) {
  const { stopped, whole } = who;
  const r = s.rows.get(b.tool_use_id);
  if (!r) return;
  // A result drawn again (a move back, Show all) replaces the one before.
  $(":scope > .line > .res", r.row)?.remove();
  // A call watched live folds when it settles, so its output does not stay in the chat.
  const watched = r.live !== null;
  r.row.classList.remove("live", "watched");
  r.live = null;
  r.whole = whole ?? null;
  const text = typeof b.content === "string" ? b.content : (b.content || []).map((x) => x.type === "text" ? x.text : `[${x.type}]`).join("\n");
  const failed = b.is_error && !stopped;
  ended(r.row, stopped ? "stopped" : failed ? "failed" : "completed");
  const path = r.inner.path;
  if (r.b.name === "read" && path && /\.(md|markdown|svg|html?)$/i.test(path) && !b.is_error) {
    const raw = text.split("\n").map((l) => l.replace(/^\s*\d+[\t│|:] ?/, "")).join("\n");
    const open = icon("open", "open-file res", "Open");
    open.onclick = (ev) => { ev.stopPropagation(); viewFile(path, raw, e); };
    $(".line", r.row).insertBefore(open, $(".st", r.row));
  }
  // A spawn's result is its agents' parts, each in its agent's line, drawn
  // again with what this result holds.
  const byAgent = r.b.name === "spawn" && !failed ? parts(b.content, r.inner, who.by === "call") : null;
  if (byAgent) { r.results = byAgent; r.entry = e; r.v++; r.res = null; fillMembers(s, b.tool_use_id); }
  else {
    r.res = () => {
      const fields = parse(text);
      const out = holes(fields && typeof fields === "object" ? readable(fields) : el("div", "io", text), e);
      out.classList.add("res");
      if (failed) out.classList.add("err");
      return [...(Array.isArray(b.content) ? b.content : []).filter((x) => x.type === "image").map((x) => image(x.source, "res")), out];
    };
  }
  r.row.open(!watched && r.row.classList.contains("expanded"));
}
// All that the call of `r` returned, in place of the cut of it its agent was
// shown, read as its line is opened and let go as it closes. More than
// DRAWN bytes would hold the page up: a link opens them on their own.
const DRAWN = 1 << 20;
async function drawWhole(s, r) {
  const url = `/value/${r.whole}`, stop = new AbortController();
  const shown = () => r.row.classList.contains("expanded") && $(":scope > .detail > div.res", r.row);
  const cut = shown();
  if (!cut) return;
  const got = await fetch(url, { cache: "no-store", signal: AbortSignal.any([s.abort.signal, stop.signal]) })
    .then(async (a) => {
      if (!a.ok) throw new Error(`HTTP ${a.status}`);
      // A proxy that compresses says no length.
      const bytes = +a.headers.get("content-length"), text = bytes > DRAWN ? null : await a.text();
      if (text !== null && text.length <= DRAWN) return el("div", "io res", text);
      stop.abort();
      return openWhole(r.whole, bytes || text.length);
    })
    .catch((err) => { if (!s.abort.signal.aborted) fail("loading all a call returned", err); return null; });
  if (!got || shown() !== cut) return;
  if (cut.classList.contains("err")) got.classList.add("err");
  keep(() => got.tagName === "A" ? cut.after(got) : cut.replaceWith(got));
}
function openWhole(value, bytes) {
  const open = el("a", "whole", `Open all it returned${bytes ? ` (${size(bytes)})` : ""}`);
  open.href = `/value/${value}`; open.target = "_blank"; open.rel = "noopener";
  return open;
}
// Whether a spawn's input starts one agent, rather than listing them.
const one = (input) => "as" in input || !["fork", "resume", "start", "chat", "tasks"].some((k) => k in input);
// The names of the agents a spawn's input starts: its one, or, in a call that
// listed them, its forks, resumes and fresh agents by role, or its one list of
// tasks.
function memberNames(input) {
  if (one(input)) return [input.name];
  const { brief: _brief, quotes: _quotes, ...roles } = input.start || {};
  return [...(input.tasks || []), ...(input.fork || []), ...(input.chat ? [input.chat] : []), ...Object.values(roles).flat()].map((x) => x.name)
    .concat((input.resume || []).map((x) => x.agent));
}
// An image of the log, from where the face serves it, sized before it
// comes so the log does not move when it does. It is fetched only once it
// is about to be seen, within `ahead` screens of the view (one in a tool's
// result is drawn only once its row is opened). One that fails keeps its
// room, and is fetched again once the device is back online.
// The open log's `soon` watches each, and calls its `near`.
function image(source, cls) {
  const img = el("img", cls);
  if (source?.width !== undefined) { img.width = source.width; img.height = source.height; img.style.aspectRatio = `${source.width} / ${source.height}`; }
  img.dataset.src = source?.url ?? "";
  img.onerror = () => {
    fail("loading a picture the brain holds", `${img.dataset.src} did not load`);
    addEventListener("online", () => { img.src = img.dataset.src; }, { once: true });
  };
  img.near = () => { img.src = img.dataset.src; };
  theLog().soon.observe(img);
  return img;
}
// A tool's input, or a result that is data, as it reads: each field by its
// name, an empty one left out; a string as text (an agent's own words as
// markdown), code as a block; a list or a record as fields of its own.
const CODE = new Set(["command", "program", "content", "code", "script", "patch", "old", "new", "old_string", "new_string"]);
const WORDS = new Set(["mandate", "brief", "note", "text", "message", "question", "prompt", "description"]);
function readable(value, key) {
  if (typeof value === "string") {
    if (CODE.has(key)) return el("div", "io", value);
    if (WORDS.has(key)) { const m = markdown(value); m.classList.add("v"); return m; }
    return el("div", value.includes("\n") ? "v long" : "v", value);
  }
  if (!value || typeof value !== "object") return el("div", "v code", JSON.stringify(value));
  const d = el("div", "args");
  for (const [k, v] of Object.entries(value)) {
    if (v === "" || v == null) continue;
    const f = el("div", "arg");
    f.append(el("span", "k", Array.isArray(value) ? `${+k + 1}` : k), readable(v, k));
    d.append(f);
  }
  return d;
}

// A file an agent wrote or read, shown as itself beside the log; one read
// with holes (`e`, its entry) shows them, as text where it is drawn as a
// picture or a page.
function viewFile(path, content, e) {
  const v = $(".viewer", panel);
  v.hidden = false;
  const head = el("header");
  const raw = el("button", "btn", "Raw"), close = el("button", "x"); close.title = "Close";
  // Markdown has its own Raw.
  raw.hidden = /\.(md|markdown)$/i.test(path);
  head.append(el("span", "path", path), raw, close);
  const body = el("div", "content");
  const show = (asRaw) => {
    body.className = "content";
    const flat = e?.cut ? content.replace(holeIn(e.cut), (_, from, to) => `[… ${size(to - from)} not shown …]\n`) : content;
    if (asRaw) body.replaceChildren(el("div", "io", content));
    else if (/\.svg$/i.test(path)) { const img = el("img"); img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(flat)}`; img.style.maxWidth = "100%"; body.replaceChildren(img); }
    else if (/\.html?$/i.test(path)) { const f = el("iframe"); f.sandbox = ""; f.srcdoc = flat; body.className = "content frame"; body.replaceChildren(f); }
    else if (/\.(md|markdown)$/i.test(path)) body.replaceChildren(markdown(content));
    else body.replaceChildren(el("div", "io", content));
    holes(body, e, true);
  };
  let asRaw = false;
  raw.onclick = () => { asRaw = !asRaw; raw.classList.toggle("armed", asRaw); show(asRaw); };
  close.onclick = () => { v.hidden = true; };
  show(false);
  v.replaceChildren(head, body);
}

// What is not in the context yet: what is streaming now, what Max sent that
// the agent has not read, how it went wrong. Each part is drawn once, by
// what it shows (`reconcile`), so a part already drawn stays as it is.
function renderTail(s, t) {
  for (const [id, r] of s.rows) { fillMembers(s, id); r.list?.refill(); }
  logEl.classList.toggle("unversionable", unmovable(t) !== null);
  showCalls(s, t);
  const { page, pending } = detailOf(t.id);
  replaceStreamed(s, () => drawCuts(s, t));
  const parts = [];
  if (t.waiting?.kind === "model") { const holder = followModel(s, t.waiting.call); parts.push([`model ${t.waiting.call}`, () => holder]); }
  else stopModel(s);
  showBlob(t);
  // With a page, his own words are below it (sheet.js).
  parts.push(...page ? pending.filter((p) => !p.id).map((p) => queued(t, p)) : [...pending.map((p) => queued(t, p)), ...going(t)]);
  if (unbegun(t)) parts.push([`unread ${!!t.owner}`, () => t.owner ? unread(t) : said(mandateOf(t.id).text, "Not read yet", "queued-words")]);
  const bad = trouble(t);
  if (bad) parts.push([`trouble ${bad}`, () => el("div", "entry card ended", bad)]);
  // The harness could not carry it on, and it waits for him.
  if (t.stuck) parts.push([`stuck ${t.stuck.text} ${t.stuck.said}`, () => {
    const card = el("div", "entry card ended", t.stuck.text);
    if (t.stuck.said) card.append(el("div", "why", `Details: ${t.stuck.said}`));
    return card;
  }]);
  const o = t.outcome;
  if (o?.kind === "failed") parts.push([`failed ${o.reason}`, () => el("div", "entry card ended", `Failed: ${o.reason}`)]);
  reconcile(s.tail, parts);
}
// Delivered and not read yet: dashed, until the request that reads it.
const queued = (t, p) => [JSON.stringify(["pending", p]), () => {
  const when = `${clock(p.at)}${p.from ? `, from ${p.from}` : ""}, not read yet`;
  const words = p.prompt ? said(PROMPTS[p.prompt] || p.prompt, when, "queued-words prompt") : said(p.content, when, "queued-words");
  if (p.id) words.append(moves([["undo", "Take back", "Take these words back before it reads them: they go back into your draft", () => takeBack(t.id, p.id, p.content)]]));
  return words;
}];
// Sent from this tab, and not yet taken by a brain.
const going = (t) => sending(t.id).map((p) => [JSON.stringify(["unsent", p]), () => said(p.content, `${clock(p.at)}, not sent yet: waiting for the brain`, "queued-words")]);
// His words its agent has not read, the oldest first.
export const unheard = (t) => [...detailOf(t.id).pending.filter((p) => p.id).map((p) => queued(t, p)), ...going(t)];
// The same, contained: if it throws, a line says so in its place.
function drawTail(s, t) {
  try { renderTail(s, t); } catch (err) { s.tail.replaceChildren(broken(`the end of task ${t.id}'s log`, err)); }
}
// Entries added (`append`), a reply that streamed or that a Stop cut among
// them in place of its live text, at once: the browser would keep his view
// on the live text as the entry came in above it, and at the log's end as
// that went. At the end, his view stays there; above it, on the words of it he
// was on; past it, on the chat's page, the browser keeps it. His selection stays on its words either way.
function replaceStreamed(s, append) {
  const live = s.model?.holder, last = [...logEl.querySelectorAll(".prose.entry")].at(-1);
  const r = live?.isConnected && live.getBoundingClientRect(), top = r && scrollEl.getBoundingClientRect().top;
  const reads = r && r.top < top && r.bottom > top && !atEnd;
  append();
  if (!r) return;
  const entry = [...logEl.querySelectorAll(".prose.entry")].findLast((p) => !live.contains(p));
  if (!entry || entry === last) return;
  reselect(live, entry);
  live.remove();
  if (reads) scrollEl.scrollTop += (entry.getBoundingClientRect().top - r.top) / shrunk();
}
// What he has selected in `from`, selected in `entry`, where that reads the same.
function reselect(from, entry) {
  const sel = getSelection();
  if (sel.isCollapsed || !from.contains(sel.anchorNode) || !from.contains(sel.focusNode)) return;
  const upTo = (node, offset) => { const r = new Range(); r.setStart(from, 0); r.setEnd(node, offset); return r.toString(); };
  const a = upTo(sel.anchorNode, sel.anchorOffset), b = upTo(sel.focusNode, sel.focusOffset), said = a.length > b.length ? a : b;
  if (!entry.textContent.startsWith(said)) return;
  const place = (n) => {
    const walk = document.createTreeWalker(entry, NodeFilter.SHOW_TEXT);
    let t = /** @type {Text} */ (walk.nextNode());
    while (t.length < n) { n -= t.length; t = /** @type {Text} */ (walk.nextNode()); }
    return /** @type {[Node, number]} */ ([t, n]);
  };
  sel.setBaseAndExtent(...place(a.length), ...place(b.length));
}

// The round's calls on their rows, a row drawn again included: one running
// shows it running, with what it prints; one settled that the agent has not
// read yet says how it ended.
function showCalls(s, t) {
  for (const c of t.waiting?.kind === "calls" ? t.waiting.calls : []) {
    if (c.children.length || c.use == null) continue;
    const r = s.rows.get(c.use);
    if (!r || c.status !== "running") continue;
    // A program's line says how far it has got, even in a folded block.
    if (c.tool === "run") { r.row.classList.add("live"); running(s, r, c.id); } else followCall(s, c, r);
  }
  for (const c of detailOf(t.id).settled) {
    const r = s.rows.get(c.use);
    if (r) ended(r.row, { completed: "completed", interrupted: "stopped" }[c.outcome] ?? "failed");
  }
  // Background work's row answers at once: it says how the work itself goes.
  for (const w of trailOf(t.id).work) {
    const r = w.use && s.rows.get(w.use);
    if (r) ended(r.row, w.running ? "running" : w.failed ? "failed" : w.stopped ? "stopped" : "completed");
  }
}

// A reply Max's Stop cut, as far as it streamed, after the entry it was
// sent from, marked quietly as stopped, where that entry is drawn.
function drawCuts(s, t) {
  for (const c of detailOf(t.id).cuts) {
    const at = chunkOf(c.after);
    if (!at || $(".cut > .stopped", at)) continue;
    const p = markdown(c.text);
    p.classList.add("entry", "cut");
    p.append(el("span", "stopped", "Stopped"));
    closeGroup(s);
    at.append(p);
  }
}

// The log ends in its blob (`blobs.js`): what it waits on, its compactions
// as on its map node, and a disk for each piece of data; still once the
// chat is idle. It sits big below the last entry; scrolled past, it docks small on the line above the entry box.
// Where it is and how big is the scroll's alone (`card.css`). Beside its
// microphone grow Max's controls (`controlsOf`): Stop while the loop runs,
// Interrupt while his words wait unread. A tap is on the blob or nothing,
// on either side of the line, and acts on the ball whose region it is in
// (`blobs.js`'s `at`): on the centre it goes to the bottom, on the
// microphone it starts or stops dictation, his view left where he reads,
// and on a control it writes it (`actionsOf`). A mouse over a ball swells it and
// names its action (`keys` makes each a button too).
const blobSession = session(), dock = $(".pane > .dock", panel), pane = dock.parentElement;
// The dock is 192 px square (`card.css`).
let blobs, blobBox = null, blobTask = null, actions = [];
function actionsOf(t) {
  const out = [{ ball: "centre", label: "Scroll to the bottom", run: toBottom }];
  if (readOnly(t)) return out;
  if (can.dictation) out.push({ ball: "max", get label() { return micOn ? "Stop dictating" : "Dictate"; }, run: () => dictate() });
  for (const c of controlsOf(t)) out.push({ ball: c.ball, label: c.label, run: async () => { const why = await act(c.facts); if (why) say(`${c.label}: ${why}`, true); } });
  return out;
}
// While a chat's log loads its blob waits, loading, in the middle of the
// empty log (`card.css`); once the log is drawn it glides from there to its
// place below the last entry (what `settle` returns), and shows the chat's
// state.
function load(t) { pane.classList.add("loading"); showBlob(t); }
function settle(t, from = dock.getBoundingClientRect().top) {
  pane.classList.remove("loading");
  showBlob(t);
  return () => { if (!reduced()) dock.animate([{ translate: `0 ${(from - dock.getBoundingClientRect().top) / shrunk()}px` }, { translate: "0 0" }], { duration: 700, easing: "cubic-bezier(.3, 0, .2, 1)" }); };
}
function showBlob(t) {
  if (blobs === undefined) blobs = layer(dock, 192);
  dock.hidden = !blobs;
  actions = actionsOf(t);
  showKeys();
  const other = blobTask !== t.id;
  blobTask = t.id;
  if (!blobs) return;
  if (!blobBox) dock.append(blobBox = blobs.add(128, blobSession));
  dress(blobSession, t, other, pane.classList.contains("loading") ? "loading" : undefined);
  blobSession.offer(actions.slice(1).map((a) => a.ball));
}
// Each action as a button too, for a keyboard and a screen reader, which
// see nothing of a ball (`card.css` shows one only while it has the
// keyboard's focus, or always with no blob to draw); focused, it swells
// its ball. Made again only when the balls change, so one with focus
// keeps it while the chat moves on; named again as the microphone turns
// on and off (`compose.js`).
const keys = pane.appendChild(el("div", "keys"));
export function showKeys() {
  if (actions.map((a) => a.ball).join() !== [...keys.children].map((b) => b.dataset.ball).join()) {
    keys.replaceChildren(...actions.map(({ ball }) => {
      const b = el("button");
      b.dataset.ball = ball;
      // Its action is gone if the chat moved on since the button was made.
      b.onclick = () => actions.find((a) => a.ball === ball)?.run();
      b.onfocus = () => blobBox && blobs.hover(blobBox, ball);
      b.onblur = () => blobBox && blobs.hover(blobBox, null);
      return b;
    }));
  }
  // Written only when it changes: a chat at work comes here at every word.
  actions.forEach((a, k) => { if (keys.children[k].textContent !== a.label) keys.children[k].textContent = a.label; });
}
// Its layer (a GL context) costs ~20 ms on a phone slowed 4x: made while the page idles
// (Safari has no requestIdleCallback: soon after it starts), not on the first tap.
(self.requestIdleCallback ?? setTimeout)(() => { if (blobs === undefined) blobs = layer(dock, 192); });
// The ball of the blob a pointer is on, or null.
const ballAt = (e) => (blobBox && !dock.hidden && !pane.classList.contains("loading") ? blobs.at(blobBox, e.clientX, e.clientY) : null);
// Before anything under it sees the tap: a press on a ball focuses nothing
// and selects nothing, and the click that ends it is the ball's alone. The
// ball is the one under the press: a touch's click can land a few px away,
// moved towards something the browser thinks clickable.
let pressed = null;
panel.addEventListener("pointerdown", (e) => { pressed = ballAt(e); if (pressed) e.preventDefault(); }, true);
panel.addEventListener("pointercancel", () => { pressed = null; }, true);
panel.addEventListener("click", (e) => {
  const ball = e.detail ? pressed : null; // a keyboard's click had no press
  pressed = null;
  if (!ball) return;
  e.preventDefault(); e.stopPropagation();
  // Its action is gone if the chat moved on between the press and the click.
  actions.find((a) => a.ball === ball)?.run();
}, true);
// The ball a mouse is over: swollen, its action named in a hint over the
// blob (`hints.js`), and the pointer shows it can be clicked (`card.css`).
function point(ball) {
  if (ball === (panel.dataset.ball ?? null)) return;
  if (ball) panel.dataset.ball = ball; else delete panel.dataset.ball;
  aim(blobBox, ball === null ? null : actions.find((a) => a.ball === ball)?.label ?? null);
  if (blobBox) blobs.hover(blobBox, ball);
}
// Where the mouse is over the card, or null: a scroll moves the blob under a
// mouse that is still, so what it is on is looked for again as one ends,
// in that frame's turn, once the blob is where the scroll left it.
let mouse = null;
panel.addEventListener("pointermove", (e) => { if (e.pointerType === "mouse") point(ballAt(mouse = e)); });
panel.addEventListener("pointerleave", (e) => { if (e.pointerType === "mouse") point(mouse = null); });
scrollEl.addEventListener("scrollend", () => requestAnimationFrame(() => { if (mouse) point(ballAt(mouse)); }));
// How small the scroll has docked the blob (`card.css`), so its controls
// stay big enough to read: the share of the scroll's last 72 px in view.
const docking = CSS.supports("animation-timeline: scroll()") && new IntersectionObserver(([e]) => blobSession.scaled(96 / 128 + e.intersectionRatio * (1 - 96 / 128)),
  { root: scrollEl, threshold: [...Array(13).keys()].map((k) => k / 12) });
if (docking) docking.observe($(".end", panel));
// How loud Max is while he dictates, 0 to 1; null when he is not.
export const hear = (level) => blobSession.hear(level);
const toBottom = () => glide(() => scrollEl.scrollTo({ top: scrollEl.scrollHeight, behavior: "smooth" }), endShown);
// A scroll to an end, the scroll's or the log's, which moves as the pages it
// passes are read and drawn, and which any other write of the scroll stops
// (`keep`): `gliding` sets it off again, until it is `there` or he scrolls
// himself.
let gliding = null;
function glide(scroll, there) {
  gliding = there() ? null : { scroll, there };
  gliding?.scroll();
}
const glideOn = () => { if (gliding) glide(gliding.scroll, gliding.there); };
scrollEl.addEventListener("scrollend", glideOn);
for (const type of ["wheel", "touchstart", "pointerdown", "keydown"]) panel.addEventListener(type, () => { gliding = null; }, { capture: true, passive: true });
function unread(t) {
  const c = mandateCard(`From ${byId[t.owner]?.name || "its owner"}`);
  $(".body", c).append(markdown(mandateOf(t.id).text));
  return c;
}
// A card of an agent's brief or mandate, cut short when long.
function mandateCard(title) {
  const c = el("div", "entry card mandate"), body = el("div", "body");
  c.title = title;
  c.append(body);
  openable(c, () => body.scrollHeight > body.clientHeight + 1);
  return c;
}

// The log keeps to its end while Max is there, so live text scrolls into
// view; once he scrolls up, by however little, it stays where he is, so a
// finger dragging the log up is never pulled back down, and reaching the
// end again keeps to it. The browser does it: it keeps his view on what he
// sees as the log changes (scroll anchoring), and at the end the first
// thing it sees is the anchor, the scroll's last pixel (`card.css`). The
// page, below the history, ends the chat, so reading it keeps the history's
// end, and he stays where he is on the page while the history grows above
// (sheet.js). The browser anchors nothing in a scroll at its top, so a log
// outgrowing the view is taken to its end here; nor does it keep the end
// when the view shrinks from below (a phone's keyboard opening, the entry
// box growing), so that is done here too, as the browser says it resized,
// before it says whether the end is still in view. That word comes after a
// frame's callbacks, and a slice drawn in one must not take him back to an end
// he has just left, so a scroll asks for itself, before them.
let atEnd = true, tall = 0;
// The same, asked of the layout: for a change the browser has yet to see.
const endShown = () => scrollEl.scrollHeight - scrollEl.clientHeight - scrollEl.scrollTop < 1;
new IntersectionObserver((seen) => {
  atEnd = seen.at(-1).isIntersecting;
  if (atEnd && logState && toldEl.childElementCount > 0) unseen(logState, 0);
}, { root: scrollEl }).observe($(".anchor", panel));
new ResizeObserver(([e]) => {
  if (atEnd && e.contentRect.height < tall) scrollEl.scrollTop = scrollEl.scrollHeight;
  tall = e.contentRect.height;
}).observe(scrollEl);
// A change within one is part of it.
let sticking = false;
function stick(change) {
  if (sticking) return change();
  staged("drawing the log", () => {
    const outgrows = !logState?.follow && atEnd && scrollEl.scrollTop === 0;
    sticking = true;
    try { change(); } finally { sticking = false; }
    if (outgrows || logState?.follow) scrollEl.scrollTop = scrollEl.scrollHeight;
    if (logState?.follow) { toStart(byId[logState.id]); logState.follow = false; atEnd = endShown(); }
  });
}

// A request streaming, or a command printing: neither is a fact. Each
// arrives on the link as pieces of the stream's text from a byte offset, for
// the streams of the open card alone; the tab says what it holds of each as
// it links, so a relink sends only the rest (`liveHeld`). A stream's text is
// kept while the card that shows it is open. A brain from before pieces
// sends every stream's chunks, all of them again after a relink: appended.
const utf8 = new TextEncoder(), text8 = new TextDecoder();
// Takes in a piece; false if it starts past what is held, so text is missing.
// With no card open, none is wanted, and none is held: the face sends
// pieces only for the open card (`Focus`), so those that come with none open
// were sent in the round trip after it closed, and are dropped.
export function liveArrived(l) {
  if (!logState) return true;
  const { pieces, watchers } = logState;
  if (!l.stream) {
    const [kind] = Object.keys(l), key = `${kind}:${l[kind].call}`;
    let p = pieces.get(key);
    if (!p) pieces.set(key, p = { text: "", earlier: 0 });
    p.text += l[kind].chunk;
    if (kind === "Call") screenful(p);
    watchers.get(key)?.(p.text, p);
    return true;
  }
  const { stream, at, chunk } = l, [kind] = Object.keys(stream.running), key = `${kind}:${stream.running[kind]}`;
  let p = pieces.get(key);
  if (p?.stream?.attempt !== stream.attempt) pieces.set(key, p = { stream, bytes: 0, text: "", earlier: 0 }); // a new run starts afresh
  if (at > p.bytes) return false;
  const bytes = utf8.encode(chunk);
  if (at + bytes.length <= p.bytes) return true;
  p.text += at === p.bytes ? chunk : text8.decode(bytes.subarray(p.bytes - at));
  p.bytes = at + bytes.length;
  if (kind === "Call") screenful(p);
  watchers.get(key)?.(p.text, p);
  return true;
}
// How much of each stream the tab holds: `[stream, bytes]`.
export const liveHeld = () => [...logState?.pieces.values() ?? []].filter((p) => p.stream).map((p) => [p.stream, p.bytes]);
// A whole view on a new link. A brain before pieces sends every chunk again,
// so all the text held goes (`all`, the text of pieces too, after a rollback
// mid-stream); one that sends pieces carries on from what the tab holds.
export function liveReset(all) {
  if (!logState) return;
  const { pieces, watchers } = logState;
  for (const [key, p] of pieces) if (all || !p.stream) { pieces.delete(key); watchers.get(key)?.("", undefined); }
}
// `f(text, piece)` as each piece of the stream `key` comes, and now.
function watch(s, key, f) { s.watchers.set(key, f); const p = s.pieces.get(key); f(p?.text || "", p); }
// The request streaming into log `s`'s live end, drawn at most every 80 ms,
// a block at a time (`streamed`): each finished block once, announced once
// to a screen reader, and the block being written again only while the
// live end is within a screen of the view.
function followModel(s, call) {
  if (s.model?.call === call) return s.model.holder;
  stopModel(s);
  const holder = el("div", "entry live-holder");
  const prose = el("div", "prose");
  holder.append(prose);
  const blocks = streamed(prose, announce);
  let text = "", piece;
  const m = s.model = { call, holder, timer: null, blocks, end: () => blocks.end(text), redraw: () => stick(() => blocks.draw(text, true)) };
  watch(s, `Model:${call}`, (t, p) => {
    // A new attempt, or the text let go on a relink, starts again.
    if (p !== piece) { piece = p; clearTimeout(m.timer); m.timer = null; blocks.reset(); }
    text = t;
    blobSession.packet();
    if (m.timer) return;
    m.timer = setTimeout(() => {
      m.timer = null;
      stick(() => blocks.draw(text, s.near));
    }, 80);
  });
  return holder;
}
// The request no longer streaming: its last block is announced too.
function stopModel(s) {
  if (!s.model) return;
  s.watchers.delete(`Model:${s.model.call}`);
  clearTimeout(s.model.timer);
  s.model.end();
  s.model = null;
}
// A finished block of the reply streaming, said to a screen reader: the
// last few kept in a live region, out of sight.
const spoken = pane.appendChild(el("div", "spoken"));
spoken.setAttribute("aria-live", "polite");
function announce(nodes) {
  const text = nodes.map((n) => n.textContent).join("").trim();
  if (!text) return;
  spoken.append(el("p", null, text));
  while (spoken.childElementCount > 3) spoken.firstElementChild.remove();
}
// How many turns came at the live end while Max was not at it, on a
// button that takes him there: to the end of the scroll, or with a page
// below the chat, to the end of the chat, and first to what the agent told
// him below the page, if he isn't there. What he was told in his view is
// not new.
const news = pane.appendChild(el("button", "news"));
news.type = "button";
news.hidden = true;
news.onclick = () => {
  if (leafEl.hidden || !endShown() && toldEl.childElementCount > 0) toBottom();
  else glide(() => passing(() => logState?.tail.scrollIntoView({ block: "end", behavior: "smooth" })), () => !logState || logState.seeing);
};
function unseen(s, n) {
  s.unseen = n;
  news.hidden = n === 0;
  news.textContent = `${n} new`;
  news.title = `${n} ${n === 1 ? "turn" : "turns"} of the chat came while you were away from its end: go there`;
}
// A command printing, in its row, opened while it runs.
function followCall(s, c, r) {
  if (r.live) return;
  // Shown while it runs, even in a folded block; its result replaces it.
  const out = r.live = el("div", "io res");
  r.row.classList.add("live");
  r.row.open(true);
  watch(s, `Call:${c.id}`, (raw, p) => { blobSession.packet(); stick(() => { out.textContent = screen(raw, p?.earlier ?? 0); }); });
}
// A command's output as a terminal would leave it: only the last
// screenful, so only that is kept (`screenful`), with how many lines came
// before it.
const SCREEN = 12, SCREEN_CHARS = 16384;
function screen(raw, earlier) {
  const lines = raw.replace(/\r\n/g, "\n").split("\n").map((l) => l.slice(l.lastIndexOf("\r") + 1));
  return (earlier ? [`[${earlier} earlier lines]`, ...lines] : lines).join("\n");
}
// Piece `p` of a command's output cut to its last SCREEN lines, those
// before counted in `earlier`; a line a carriage return wrote over
// (a progress bar) keeps what it shows, and a line that never ends its
// last SCREEN_CHARS.
function screenful(p) {
  let i = p.text.length, n = 0;
  while (n < SCREEN && i > 0 && (i = p.text.lastIndexOf("\n", i - 1)) >= 0) n++;
  if (n === SCREEN) {
    const gone = p.text.slice(0, i + 1);
    p.earlier += gone.length - gone.replaceAll("\n", "").length;
    p.text = p.text.slice(i + 1);
  }
  const line = p.text.lastIndexOf("\n") + 1, cr = p.text.lastIndexOf("\r", p.text.length - 2);
  if (cr >= line) p.text = p.text.slice(0, line) + p.text.slice(cr + 1);
  if (p.text.length > SCREEN_CHARS) p.text = p.text.slice(-SCREEN_CHARS);
}
