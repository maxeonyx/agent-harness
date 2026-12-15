import { $, diagram, el, fail, logEl, panel, scrollEl, unlinked } from "./base.js";
import DOMPurify from "./purify.js";

// ─── A chat's page: what its agent presented to Max, drawn by the theme ───
// The brain parses every body (harness-body) and the row carries what it
// parsed, so this draws exactly what the brain checked: the agent gives
// structure, and the look is the theme's alone, through the language's CSS
// tokens, which the chat window wears (ground.js; sheet.css has the plain
// default).
//
// A chat with a page shows it whole, the agent working or not, at the very
// bottom of its chat: the history, down to what streams now, grows above
// it. The card opens at its top until this tab has landed on that version,
// then at the live end, the page's end. A change to the page leaves Max
// where he is on it, and tints for a moment what it changed (`flash`).
const sheetEl = $(".sheet", panel);
// The versions this tab has landed on, one key each (`shown`).
const landed = new Set();

// Draws `t`'s page, and says whether the card should open at its top
// (then `sheetSeen`): the first time this tab shows this version in full.
export function renderSheet(t) {
  const p = t.page;
  sheetEl.hidden = !p;
  hold(!!p);
  if (!p) { sheetEl.drawn = null; sheetEl.task = null; return false; }
  const key = JSON.stringify([t.id, p, t.look]);
  if (sheetEl.drawn !== key) {
    sheetEl.drawn = key;
    const list = p.body?.blocks ?? [], was = sheetEl.task === t.id ? sheetEl.blocks : null;
    if (sheetEl.task !== t.id) { sheetEl.task = t.id; open = false; prev = null; }
    sheetEl.blocks = list.map((b) => JSON.stringify(b));
    // Nothing above the page changes, so where he is on it is where the
    // scroll is: it stays there, whatever the browser anchors to.
    const top = scrollEl.scrollTop;
    try { sheetEl.replaceChildren(...blocks(list)); }
    catch (e) {
      sheetEl.replaceChildren(el("p", "", "This page could not be drawn."));
      fail(`drawing ${t.name}'s page`, e);
    }
    scrollEl.scrollTop = top;
    prev = rel();
    if (was) flash(was);
  }
  return !landed.has(shown(t));
}
// Each block the page did not hold before (`was`, as JSON) tints for a
// moment; a change that only took blocks out or moved them tints the page.
function flash(was) {
  const old = new Set(was);
  const now = sheetEl.blocks.map((b, i) => !old.has(b) && sheetEl.children[i]).filter(Boolean);
  const changed = now.length ? now : JSON.stringify(was) !== JSON.stringify(sheetEl.blocks) ? [sheetEl] : [];
  for (const b of changed) {
    b.classList.remove("flash"); void b.offsetWidth; b.classList.add("flash");
    b.addEventListener("animationend", () => b.classList.remove("flash"), { once: true });
  }
}
// Each present is landed on once: a new version, or one presented again.
const shown = (t) => `${t.id} ${t.page.version} ${t.page.held}`;
export const sheetSeen = (t) => { landed.add(shown(t)); };
export const sheetUnseen = (t) => !!t?.page && !landed.has(shown(t));
// Where the card lands on the page while it shows: its top.
export function sheetTop() {
  if (sheetEl.hidden) return null;
  return scrollEl.scrollTop + sheetEl.getBoundingClientRect().top - scrollEl.getBoundingClientRect().top;
}

// ─── The page's top edge: leaving the page for the history takes effort ───
// The page is no scroll of its own: the chat's one scroll stops at its top
// on the way up. A fling, by wheel, trackpad or finger, that reaches the
// top halts there; only a fresh gesture, begun with the page's top at the
// top of the view, that pushes up PUSH px more carries on into the history,
// which then scrolls as usual until he comes back down onto the page. A
// gesture is fresh with a new touch, or, for the wheel, after QUIET ms
// without wheel events, or once the wheel speeds up again: a wheel left to
// coast (a free-spinning wheel, a trackpad's momentum) only slows, so a
// flow of scroll, |deltaY| decaying over FLOW ms, that rises to RISE times
// its lowest since the gesture began is a new flick.
// The keys and the scrollbar pass, as do the page's own moves (`sheetMoved`),
// and a sideways swipe or a pinch. Only a chat with a page waits on the
// two listeners that can stop a scroll (`hold`).
const PUSH = 120, QUIET = 250, FLOW = 100, RISE = 2;
// open: the edge lets him up; prev: the view's top less the page's, at the
// last scroll; by: what moves the scroll ("wheel", "touch", or null for the
// keys and the scrollbar); push: how far this wheel gesture has pushed at
// the edge, null for one not begun there; flow, low: the wheel's flow and
// its lowest since the gesture began; touch: a touch begun at the edge.
let open = false, prev = null, by = null, push = null, lastWheel = -Infinity, flow = 0, low = Infinity, touch = null;
const rel = () => { const top = sheetTop(); return top == null ? null : scrollEl.scrollTop - top; };
// The page scrolled the log itself: no gesture of his to stop.
export const sheetMoved = () => { prev = rel(); };
scrollEl.addEventListener("scroll", () => {
  const now = rel();
  if (now != null && prev != null) {
    if (prev >= -1 && now < -1 && !open && by) { halt(); return; }
    if (prev < -1 && now >= -1) open = false;
  }
  prev = now;
}, { passive: true });
// Back to the page's top. A finger's fling goes on past a move of the
// scroll, so the scroll stops for a frame, which ends it.
function halt() {
  if (by === "touch") {
    scrollEl.style.overflowY = "hidden";
    requestAnimationFrame(() => { scrollEl.style.overflowY = ""; });
  }
  scrollEl.scrollTop = sheetTop();
  prev = 0;
}
function hold(on) {
  const how = on ? "addEventListener" : "removeEventListener";
  scrollEl[how]("wheel", wheel, { passive: false });
  scrollEl[how]("touchmove", touchmove, { passive: false });
}
function wheel(e) {
  by = "wheel";
  const gap = e.timeStamp - lastWheel, was = flow, r = rel();
  const dy = e.deltaY * [1, 16, scrollEl.clientHeight][e.deltaMode];
  flow = flow * Math.exp(-gap / FLOW) + Math.abs(dy);
  const fresh = gap > QUIET || flow > RISE * low;
  low = fresh ? Infinity : flow < was ? Math.min(low, flow) : low;
  lastWheel = e.timeStamp;
  if (r < -1 || open) return;
  if (fresh) push = r <= 1 ? 0 : null;
  if (dy >= 0 || r + dy >= 0) return;
  e.preventDefault();
  if (r > 1) { scrollEl.scrollTop = sheetTop(); prev = 0; }
  else if (push != null && (push -= dy) > PUSH) open = true;
}
scrollEl.addEventListener("touchstart", (e) => {
  by = "touch";
  const r = rel();
  const [f] = e.touches;
  touch = !open && r != null && Math.abs(r) <= 1 ? { x: f.clientX, y: f.clientY, top: scrollEl.scrollTop } : null;
}, { passive: true });
// Begun at the edge, a pull up holds against it, then, past PUSH, drags
// the history down for the rest of the touch.
function touchmove(e) {
  if (!touch) return;
  const [f] = e.touches, dx = f.clientX - touch.x, dy = f.clientY - touch.y;
  if (e.touches.length > 1 || (!open && (dy <= 0 || Math.abs(dx) > dy))) { touch = null; return; }
  e.preventDefault();
  open = dy > PUSH;
  scrollEl.scrollTop = touch.top - Math.max(0, dy - PUSH);
  prev = rel();
}
scrollEl.addEventListener("touchend", () => { touch = null; }, { passive: true });
addEventListener("keydown", (e) => { if (!e.target.closest?.("input, textarea, [contenteditable]")) by = null; });
scrollEl.addEventListener("mousedown", (e) => { if (e.target === scrollEl) by = null; });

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
// Pictures (body.rs `Image`), each opening at full size when tapped. One
// spans the column. Two or more share rows at one height, each with its alt
// under it, since there the alt tells them apart: once a picture's shape is
// known it takes the row's width in proportion to it, so a phone beside a
// desktop, or a set of thumbnails, fills each row evenly at any width.
function pictures(list) {
  const one = list.length === 1;
  const box = el("div", one ? "picture" : "pictures");
  for (const i of list) {
    const a = el("a");
    a.href = `/picture/${i.value}`;
    a.target = "_blank";
    const img = el("img");
    img.onerror = () => fail("loading a picture the brain holds", `${a.pathname} did not load`);
    img.src = a.href;
    img.alt = i.alt;
    a.append(img);
    if (!one) {
      a.append(el("span", "alt", i.alt));
      img.addEventListener("load", () => {
        const shape = img.naturalWidth / img.naturalHeight, row = Math.min(180, box.clientWidth / 3);
        a.style.flex = `${shape} 1 ${shape * row}px`;
        a.style.maxWidth = `${shape * row * 2}px`;
      }, { once: true });
    }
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
