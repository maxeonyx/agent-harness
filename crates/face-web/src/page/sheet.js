import { $, diagram, el, fail, logEl, panel, scrollEl, unlinked } from "./base.js";
import DOMPurify from "./purify.js";

// ─── A chat's page: what its agent presented to Max, drawn by the theme ───
// The brain parses every body (harness-body) and the row carries what it
// parsed, so this draws exactly what the brain checked: the agent gives
// structure, and the look is the theme's alone, through the language's CSS
// tokens, which the chat window wears (ground.js; sheet.css has the plain
// default).
//
// A chat with a page shows it whole, the agent working or not, in the log
// where it was presented (`placeSheet`): what came after it, down to what
// streams now, follows it. The card opens at its top until this tab has
// landed on that version, then at the live end.
const sheetEl = $(".sheet", panel);
// The versions this tab has landed on, one key each (`shown`).
const landed = new Set();

// Draws `t`'s page, and says whether the card should open at its top
// (then `sheetSeen`): the first time this tab shows this version in full.
export function renderSheet(t) {
  const p = t.page;
  sheetEl.hidden = !p;
  if (!p) { sheetEl.drawn = null; return false; }
  const key = JSON.stringify([t.id, p, t.look]);
  if (sheetEl.drawn !== key) {
    sheetEl.drawn = key;
    try { sheetEl.replaceChildren(...blocks(p.body?.blocks ?? [])); }
    catch (e) {
      sheetEl.replaceChildren(el("p", "", "This page could not be drawn."));
      fail(`drawing ${t.name}'s page`, e);
    }
  }
  return !landed.has(shown(t));
}
// Each present is landed on once: a new version, or one presented again.
const shown = (t) => `${t.id} ${t.page.version} ${t.page.held}`;
export const sheetSeen = (t) => { landed.add(shown(t)); };
export const sheetUnseen = (t) => !!t?.page && !landed.has(shown(t));
// Puts the page in the log just after `after`, the chunk of the response
// that presented it; at the log's start for one the log does not draw (a
// context compacted away), or with `after` null, at its end (a page stored
// before pages said where they were presented, or a log still loading).
export function placeSheet(after) {
  const tail = $(".tail", logEl);
  if (after === "start") { if (logEl.firstElementChild !== sheetEl) logEl.prepend(sheetEl); }
  else if (after) { if (after.nextElementSibling !== sheetEl) after.after(sheetEl); }
  else if (!tail) { if (logEl.lastElementChild !== sheetEl) logEl.append(sheetEl); }
  else if (tail.previousElementSibling !== sheetEl) tail.before(sheetEl);
}
// Where the card lands on the page while it shows: its top.
export function sheetTop() {
  if (sheetEl.hidden) return null;
  return scrollEl.scrollTop + sheetEl.getBoundingClientRect().top - scrollEl.getBoundingClientRect().top;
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
