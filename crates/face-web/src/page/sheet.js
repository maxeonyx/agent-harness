import { $, diagram, el, fail, leafEl, nextFrame, panel, scrollEl, SLICE, unlinked } from "./base.js";
import { flight } from "./camera.js";
import DOMPurify from "dompurify";
import { passage, reconcile, shrunk } from "./log.js";
import { detailOf } from "./map.js";
import { closeup, reopen } from "./closeup.js";

// ─── A chat's page: what its agent presented to Max, drawn by the theme ───
// The brain parses every body (harness-body) and the row carries what it
// parsed, so this draws exactly what the brain checked: the agent gives
// structure, and the look is the theme's alone, through the language's CSS
// tokens, which the chat window wears (ground.js; sheet.css has the plain
// default).
//
// A chat with a page shows it at the very bottom of its chat, below the
// history, which grows above it. The history and the page are one scroll,
// with a stop at the page's top that holds only going up: a fling up the
// page ends there, the next carries on into the history, and nothing holds
// a scroll down. On a touch screen the browser makes the stop for a
// finger, the keyboard and a script (card.css), and this file makes it for
// a wheel, below.
// The card opens at the page's top until this tab has landed on that
// version, then at the live end, the page's end, as it does once its agent has
// told him anything since. Opened at its top, it draws
// what fills the view, then the rest a few blocks at a time. A change to the page
// draws only the blocks it changed, so what Max reads stays under his eyes,
// with his selection, the folds he opened and the picture he is pressing; and
// it tints for a moment what it drew. His next page, most of it new, is shown
// from its top once nothing he was reading is left, or he had read to the end.
const sheetEl = $(".sheet", panel);
// What its agent has told Max since he was shown the page, below it: his
// next page takes its place, and the history above has it where it was said.
export const toldEl = $(".told", panel);
const told = (t) => detailOf(t.id).told ?? [];
// A press on a picture fills the window with it; one that asks the browser for
// a tab still gets one. The reply box keeps the focus, if it has it.
const pictureAt = (e) => e.target.closest(".picture > a, .pictures > a");
sheetEl.addEventListener("mousedown", (e) => { if (pictureAt(e) && e.button === 0) e.preventDefault(); });
sheetEl.addEventListener("click", (e) => {
  const a = pictureAt(e);
  if (a) rest();
  if (!a || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
  e.preventDefault();
  closeup(sheetEl, a);
});
// The versions this tab has landed on, one key each (`shown`).
const landed = new Set();

// Draws `t`'s page, and says whether the card should open at its top
// (`sheetUnseen`): `fresh`, the first time this tab shows this version in
// full; `first`, when no page was shown before it; `next`, when it took the
// place of a page he was on (`change`).
export function renderSheet(t) {
  const p = detailOf(t.id).page;
  leafEl.hidden = !p;
  if (!p) { clearSheet(); reopen(sheetEl, t.id); return { fresh: false, first: false, next: false }; }
  // A row is replaced only when its value is, so the same page is the same object.
  const { task, page } = sheetEl;
  let first = false, next = false;
  if (task !== t.id || page !== p) {
    if (task !== t.id) clearSheet();
    sheetEl.task = t.id; sheetEl.page = p;
    const list = p.body?.blocks ?? [];
    // Still being drawn, it goes on from as far as it had come.
    if (growing) growing.all = keyed(list);
    try {
      if (sheetEl.childElementCount > 0 || landed.has(shown(t.id, p)) || history.state?.look) next = change(list.slice(0, growing?.n));
      else { first = true; begin(list); }
    }
    catch (e) {
      growing = null;
      sheetEl.replaceChildren(el("p", "", "This page could not be drawn."));
      fail(`drawing ${t.name}'s page`, e);
    }
  }
  reconcile(toldEl, told(t).map((m) => [m.call, () => passage(m.words)]));
  reopen(sheetEl, t.id);
  return { fresh: sheetUnseen(t), first, next };
}
// The page shown no more, once its card has closed.
export function clearSheet() {
  sheetEl.task = sheetEl.page = growing = null;
  sheetEl.replaceChildren();
  toldEl.replaceChildren();
}
// Each block of a page by what it says, and what draws it (`reconcile`).
const keyed = (list) => list.map((b) => [JSON.stringify(b), () => block(b)]);
// A page being drawn from its top: all its blocks, and how many are drawn.
let growing = /** @type {{ all: any[], n: number } | null} */ (null);
function begin(list) {
  const page = growing = { all: keyed(list), n: 0 };
  do more(); while (growing && sheetEl.offsetHeight <= scrollEl.clientHeight);
  (async () => {
    while (growing === page) {
      await nextFrame();
      if (flight) await flight.landed;
      if (growing === page) more();
    }
  })().catch((e) => fail("drawing the rest of a page", e));
}
function more() {
  for (let letters = 0; growing.n < growing.all.length && letters <= SLICE; growing.n++) letters += growing.all[growing.n][0].length;
  reconcile(sheetEl, growing.all.slice(0, growing.n));
  if (growing.n >= growing.all.length) growing = null;
}
// All of it now, for what needs its end or its pictures.
function rest() { while (growing) more(); }
// The page's blocks made those of `list`, one that says the same kept as it
// is. The scroll stays, whatever the browser anchors to, on the first kept
// block in view, or with none, where it was. A fold he opened that changed is
// open again. What is new tints, or the page, if it only lost or moved blocks.
// True if it is his next page rather than this one changed: more than half of
// it is new, and nothing in his view was kept or he was at the end.
function change(list) {
  const make = () => reconcile(sheetEl, keyed(list));
  if (sheetEl.childElementCount === 0) { make(); return false; }
  const was = [...sheetEl.children], top = scrollEl.scrollTop, end = scrollEl.scrollHeight - scrollEl.clientHeight - top < 1, view = scrollEl.getBoundingClientRect();
  const folds = () => [...sheetEl.querySelectorAll("details")], named = (d) => d.firstElementChild.textContent;
  const opened = new Set(folds().filter((d) => d.open).map(named));
  const tops = was.map((c) => c.getBoundingClientRect()).map((r) => r.bottom > view.top && r.top < view.bottom ? r.top : null);
  make();
  const now = [...sheetEl.children], fresh = now.filter((c) => !was.includes(c));
  for (const d of folds()) if (opened.has(named(d)) && fresh.some((c) => c.contains(d))) d.open = true;
  const at = was.findIndex((c, i) => tops[i] !== null && c.isConnected);
  if (fresh.length * 2 > now.length && (end || at < 0) && tops.some((t) => t !== null)) return true;
  const to = at < 0 ? top : scrollEl.scrollTop + (was[at].getBoundingClientRect().top - tops[at]) / shrunk();
  if (scrollEl.scrollTop !== to) scrollEl.scrollTop = to;
  const same = now.length === was.length && now.every((c, i) => c === was[i]);
  for (const c of fresh.length ? fresh : same ? [] : [sheetEl]) {
    c.classList.remove("flash"); void c.offsetWidth; c.classList.add("flash");
    c.addEventListener("animationend", () => c.classList.remove("flash"), { once: true });
  }
  return false;
}
// Each present is landed on once: a new version, or one presented again. He
// has landed on the one drawn once he can see the tab, and the view is at the
// page's top or past it, as it is drawn or as a scroll ends: one that came
// while he was in the history, or in another tab, is still to be shown him.
const shown = (id, p) => `${id} ${p.version} ${p.held}`;
export function sheetSeen() {
  const { task, page } = sheetEl;
  if (page && !document.hidden && !landed.has(shown(task, page)) && below() > -scrollEl.clientHeight) landed.add(shown(task, page));
}
scrollEl.addEventListener("scrollend", sheetSeen);
export function sheetUnseen(t) {
  const p = t && detailOf(t.id).page;
  return !!p && !landed.has(shown(t.id, p)) && told(t).length === 0;
}
// Takes the chat to its page, at its top or its end; false when it has none.
export function toSheet(end) {
  if (leafEl.hidden) return false;
  if (end) rest();
  scrollEl.scrollTop = end ? scrollEl.scrollHeight : scrollEl.scrollTop - below();
  return true;
}
// How far the view's top is below the page's: negative in the history.
const below = () => (scrollEl.getBoundingClientRect().top - sheetEl.getBoundingClientRect().top) / shrunk();

// The page's top holding a wheel going up. The browser's snap cannot
// (card.css): it snaps a wheel only once its run of ticks ends, long after
// a spinning wheel has carried the view past the stop. A run is the
// browser's scroll sequence, ended by half a second without a tick; a
// script may cancel only its first tick, and the rest only if it cancelled
// that one (Chromium 153, by real wheel clicks: demos/one-scroll). So the
// first tick of a run up
// begun on the page is cancelled and scrolled here instead, at once, which
// keeps the run cancellable. The tick that would pass the stop is
// cancelled, and every tick up after it, and the view goes the rest of the
// way, less than a tick (`land`). A flick while it holds, its ticks coming
// twice as fast as the slowest since it held (over 250 ms, so an uneven
// wheel is not one), lets the run go on into the history, as a new run does
// from the stop. It writes nothing in the document: it reads where the page
// is as a run up the page begins, once it holds and as the run's scrolls
// end, and scrolls.
const RUN = 500, OVER = 250, GOES = { goes: true };
let run = null, lastTick = -Infinity;
scrollEl.addEventListener("wheel", (e) => {
  if (e.timeStamp - lastTick > RUN) run = null;
  lastTick = e.timeStamp;
  if (run === GOES || !e.cancelable || e.ctrlKey || e.deltaMode !== WheelEvent.DOM_DELTA_PIXEL || !e.deltaY || panel.classList.contains("asleep")) return;
  let first = false;
  if (!run) {
    // How far the run may go up before the stop.
    const left = e.deltaY < 0 && !leafEl.hidden ? below() : 0;
    if (left < 1) { run = GOES; return; }
    run = { left, held: false, ticks: [], top: 0, low: Infinity };
    first = true;
    e.preventDefault();
  }
  // Its speed: how far its ticks went since the last one at least OVER ms
  // ago (or its first), over the time since that one, so a run the browser
  // held back and handed over as one tick goes no faster for it. Its first
  // tick has none.
  run.ticks.push([e.timeStamp, Math.abs(e.deltaY)]);
  while (run.ticks.length > 2 && run.ticks[1][0] <= e.timeStamp - OVER) run.ticks.shift();
  const span = e.timeStamp - run.ticks[0][0];
  const speed = span > 0 ? run.ticks.slice(1).reduce((sum, [, d]) => sum + d, 0) / span : null;
  if (e.deltaY > 0) { run.left += e.deltaY; run.held = false; return; }
  if (run.held) {
    if (speed === null) { e.preventDefault(); return; }
    if (speed > 2 * run.low) { run = GOES; return; }
    if (speed >= run.top) run.top = run.low = speed;
    else run.low = Math.min(run.low, speed);
    e.preventDefault();
    return;
  }
  if (run.left + e.deltaY > -1) {
    run.left += e.deltaY;
    if (first) scrollEl.scrollBy({ top: e.deltaY, behavior: "instant" });
    return;
  }
  e.preventDefault();
  run.held = true;
  if (speed !== null) run.top = run.low = speed;
  land(first ? "instant" : "smooth");
}, { passive: false });
// The rest of the way onto the stop, to where the page's top is in the
// scroll, so a view the browser has moved since it last drew lands there
// too. The browser undoes it during its own glide to the last tick it took,
// so it goes again once a scroll of the run's has ended; a scroll ending
// later is another's.
const land = (behavior) => {
  const by = below();
  if (Math.abs(by) >= 1) scrollEl.scrollTo({ top: scrollEl.scrollTop - by, behavior });
};
scrollEl.addEventListener("scrollend", (e) => { if (run?.held && e.timeStamp - lastTick < RUN) land("smooth"); });

// ─── The body language, as harness-body parses it ──────────────────────────
function blocks(list) { return list.map(block); }
function block(b) {
  if (b.Heading) return inlines(b.Heading, "h2");
  if (b.Para) return inlines(b.Para, "p");
  if (b.List) {
    const l = el(b.List.ordered ? "ol" : "ul");
    for (const it of b.List.items) {
      const li = el("li", it.holds == null ? null : it.holds ? "holds" : "fails");
      li.append(...blocks(it.blocks));
      l.append(li);
    }
    return l;
  }
  if (b.Quote) { const q = el("blockquote"); q.append(...blocks(b.Quote)); return q; }
  if (b.Code) return code(b.Code.lang, b.Code.text);
  if (b.Said) return el("blockquote", "said", b.Said.words);
  if (b.Table) return table(b.Table);
  if (b.Fold) {
    const d = el("details");
    d.append(el("summary", null, b.Fold.summary), ...blocks(b.Fold.body));
    return d;
  }
  if (b.Figure) return figure(b.Figure);
  return el("p", null, JSON.stringify(b));
}
function code(lang, text) {
  const pre = el("pre");
  pre.append(el("code", lang ? `language-${lang}` : null, text));
  return pre;
}
// An agent's SVG keeps its shapes, ids and the theme's classes, and reaches
// nothing past its figure: its `<style>`, whose CSS would style the whole
// page, goes, its links lose their targets, and sheet.css keeps what it
// draws inside the figure, whatever its `style`, `overflow` or classes say.
const SVG_FIGURE = { USE_PROFILES: { svg: true, svgFilters: true }, FORBID_TAGS: ["style"] };
function figure(f) {
  const fig = el("figure", f.Svg ? "svg" : null);
  if (f.Mermaid) { const pre = code("mermaid", f.Mermaid.source); fig.append(pre); diagram(pre, f.Mermaid.source); }
  else if (f.Svg) { fig.innerHTML = DOMPurify.sanitize(f.Svg.source, SVG_FIGURE); unlinked(fig); }
  else if (f.Images) fig.append(pictures(f.Images));
  return fig;
}
// Pictures (body.rs `Image`), each filling the window when tapped
// (closeup.js). One
// spans the column. Two or more share rows at one height, each with its alt
// under it, since there the alt tells them apart: each takes the row's width
// in proportion to its shape, so a phone beside a desktop, or a set of
// thumbnails, fills each row evenly at any width. The row says each one's
// size (sheet.rs), so its room is there before it is, and the words below it
// never move as it comes. It comes as he nears it, a few screens ahead: a page
// can hold megabytes of pictures, which on a phone hold up all that he sends.
function pictures(list) {
  const one = list.length === 1;
  const box = el("div", one ? "picture" : "pictures");
  for (const i of list) {
    const a = el("a");
    a.href = `/picture/${i.value}`;
    a.target = "_blank";
    const img = el("img");
    img.onerror = () => fail("loading a picture the brain holds", `${a.pathname} did not load`);
    img.loading = "lazy";
    img.src = a.href;
    img.alt = i.alt;
    a.append(img);
    if (i.size != null) {
      [img.width, img.height] = i.size;
      a.style.setProperty("--shape", i.size[0] / i.size[1]);
    }
    if (!one) a.append(el("span", "alt", i.alt));
    box.append(a);
  }
  return box;
}
function table(t) {
  const tb = el("table");
  const row = (cells, tag) => {
    const tr = el("tr");
    cells.forEach((c, i) => { const td = inlines(c, tag); if (t.numeric[i]) td.className = "numeric"; tr.append(td); });
    return tr;
  };
  const head = el("thead"), body = el("tbody");
  head.append(row(t.head, "th"));
  body.append(...t.rows.map((r) => row(r, "td")));
  tb.append(head, body);
  return tb;
}
function inlines(list, tag, cls) {
  const e = el(tag, cls);
  for (const i of list) {
    if (i === "Break") e.append(el("br"));
    else if (i.Text != null) e.append(i.Text);
    else if (i.Code != null) e.append(el("code", null, i.Code));
    else if (i.Strong) e.append(inlines(i.Strong, "strong"));
    else if (i.Link) { const a = el("a", null, i.Link.words); a.href = i.Link.url; a.target = "_blank"; a.rel = "noopener"; e.append(a); }
    else if (i.Live) e.append(el("span", "live", i.Live.words || JSON.stringify(i.Live.of)));
  }
  return e;
}
