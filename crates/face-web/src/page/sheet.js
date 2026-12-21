import { $, diagram, el, fail, leafEl, panel, scrollEl, unlinked } from "./base.js";
import DOMPurify from "dompurify";
import { detailOf } from "./map.js";

// ─── A chat's page: what its agent presented to Max, drawn by the theme ───
// The brain parses every body (harness-body) and the row carries what it
// parsed, so this draws exactly what the brain checked: the agent gives
// structure, and the look is the theme's alone, through the language's CSS
// tokens, which the chat window wears (ground.js; sheet.css has the plain
// default).
//
// A chat with a page shows it at the very bottom of its chat, below the
// history, which grows above it. The page scrolls on its own, in a leaf a
// view tall (card.css), and the chat's scroll is on the page exactly when
// it is at its bottom. So the browser's own scrolling keeps the edge: a
// gesture moves the one scroll it began on, so a fling up the page, by
// wheel, trackpad or finger, ends at the page's top, and only a new one,
// begun there, carries on into the history. The card opens at the page's
// top until this tab has landed on that version, then at the live end, the
// page's end. A change to the page leaves Max where he is on it, and tints
// for a moment what it changed (`flash`).
const sheetEl = $(".sheet", panel), endEl = $(".end", panel);
// The versions this tab has landed on, one key each (`shown`).
const landed = new Set();

// Draws `t`'s page, and says whether the card should open at its top
// (then `sheetSeen`): the first time this tab shows this version in full.
export function renderSheet(t) {
  const p = detailOf(t.id).page;
  leafEl.hidden = !p;
  // The scroll that ends the chat holds its end, where the blob docks.
  const last = p ? leafEl : scrollEl;
  if (endEl.parentNode !== last) last.append(endEl);
  if (!p) { sheetEl.drawn = null; sheetEl.task = null; return false; }
  const key = JSON.stringify([t.id, p, t.look]);
  if (sheetEl.drawn !== key) {
    sheetEl.drawn = key;
    const list = p.body?.blocks ?? [], was = sheetEl.task === t.id ? sheetEl.blocks : null;
    sheetEl.task = t.id;
    sheetEl.blocks = list.map((b) => JSON.stringify(b));
    // Where he is on the page is where its scroll is: it stays there,
    // whatever the browser anchors to.
    const top = leafEl.scrollTop;
    try { sheetEl.replaceChildren(...blocks(list)); }
    catch (e) {
      sheetEl.replaceChildren(el("p", "", "This page could not be drawn."));
      fail(`drawing ${t.name}'s page`, e);
    }
    if (leafEl.scrollTop !== top) leafEl.scrollTop = top;
    if (was) flash(was);
  }
  return !landed.has(shown(t));
}
// The page shown no more, once its card has closed.
export function clearSheet() {
  sheetEl.drawn = sheetEl.task = sheetEl.blocks = null;
  sheetEl.replaceChildren();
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
const shown = (t) => { const p = detailOf(t.id).page; return `${t.id} ${p.version} ${p.held}`; };
export const sheetSeen = (t) => { landed.add(shown(t)); };
export const sheetUnseen = (t) => !!t && detailOf(t.id).page !== null && !landed.has(shown(t));
// Takes the chat to its page, at its top or its end; false when it has none.
export function toSheet(end) {
  if (leafEl.hidden) return false;
  scrollEl.scrollTop = scrollEl.scrollHeight;
  leafEl.scrollTop = end ? leafEl.scrollHeight : 0;
  return true;
}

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
