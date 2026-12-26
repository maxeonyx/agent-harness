import { marked } from "marked";
import DOMPurify from "dompurify";
import { flips, now } from "./clock.js";

// ─── Small things ──────────────────────────────────────────────────────────
export const $ = (s, root = document) => root.querySelector(s);
export const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
};
// Sets `o[k]` only when it differs: writing the same text, class or style
// still replaces the text node or styles the element again, and a page that
// writes only what changed costs what changed.
/** @template {object} T @template {keyof T} K @param {T} o @param {K} k @param {T[K]} v */
export const set = (o, k, v) => { if (o[k] !== v) o[k] = v; };
export const svgEl = (tag) => document.createElementNS("http://www.w3.org/2000/svg", tag);
// One formatter for every time shown: making one is most of formatting a time.
const hourMinute = new Intl.DateTimeFormat([], { hour: "2-digit", minute: "2-digit", hour12: false });
export const clock = (ms) => { const d = new Date(ms); return isNaN(d) ? String(d) : hourMinute.format(d); };
// A moment hours or days away, always with its day: "Mon 11:00".
const weekday = new Intl.DateTimeFormat([], { weekday: "short" });
export const when = (ms) => `${weekday.format(new Date(ms))} ${clock(ms)}`;
// A moment in the past, to tell it from others: "21:49" today, else "Thu 17 Dec".
const day = new Intl.DateTimeFormat([], { weekday: "short", day: "numeric", month: "short" });
export const dated = (ms) => day.format(new Date(ms)) === day.format(new Date(now())) ? clock(ms) : day.format(new Date(ms)).replace(",", "");
// How long ago `ms` was, noting when that text next changes (clock.js).
export const ago = (ms) => {
  const s = Math.max(0, Math.round((now() - ms) / 1000)), step = s < 60 ? 1 : s < 86400 ? 60 : 86400;
  flips(ms + ((Math.floor(s / step) + 1) * step - 0.5) * 1000);
  return s < 60 ? `${s}s` : s < 3600 ? `${Math.floor(s / 60)}m` : s < 86400 ? `${Math.floor(s / 3600)}h ${Math.floor(s / 60) % 60}m` : `${Math.floor(s / 86400)}d`;
};
// `text` as words are looked for in it: its letters without case, accents or
// macrons, as the brain's searches take them (`letters.rs`).
export const bare = (text) => /[^\0-\x7f]/.test(text)
  ? Array.from(text, (c) => c.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "")).join("") : text.toLowerCase();
// A role's or an effort's name, as it reads on the page.
export const capital = (s) => s.charAt(0).toUpperCase() + s.slice(1);
// The window's size, read once each time it changes: read after a write to
// the document, as every pass reads it, it forces a layout.
export const windowSize = { w: innerWidth, h: innerHeight };
addEventListener("resize", () => { windowSize.w = innerWidth; windowSize.h = innerHeight; });
export const kTokens = (n) => n == null ? "?" : n < 1000 ? `${n}` : n < 1e6 ? `${(n / 1000).toFixed(n < 10000 ? 1 : 0)}k` : `${+(n / 1e6).toFixed(1)}M`;
// A failure the page handles by showing something else, reported as well, to
// the brain's log (the first script in head.html): `doing` is what the page
// was trying to do.
export const fail = (doing, e) => reportError(Object.assign(new Error(e?.message ?? String(e), { cause: e }), { doing }));
// What went wrong that the page tells Max, to the brain's log as well: not an
// error of the page's, so not thrown.
export const report = (doing, error) => dispatchEvent(new CustomEvent("report", { detail: { doing, error } }));
// The JSON at `url`; `fallback` after reporting why not.
// A read its reader gave up on (`init.signal` aborted) answers `fallback`
// and is no failure.
export const getJson = (url, doing, fallback, init) => fetch(url, init)
  .then((r) => { if (!r.ok) throw new Error(`HTTP ${r.status}`); return r.json(); })
  .catch((e) => { if (!init?.signal?.aborted) fail(doing, e); return fallback; });
// What `url` serves, its JSON or its `text`, asked for again until it
// comes, at most 5 s apart: what shows it would otherwise wait for good on
// a read made as the brain relaunched or the device was offline. A
// second failure in a row is reported if the brain answered: one alone is a
// blip nobody sees, and no answer, or one from the way to it (a proxy's 502
// and up), is the connection down, which `dev/uptime-probe` watches. Null
// once `signal` is aborted.
export async function fetched(url, doing, signal, as = "json") {
  for (let tries = 0; !signal.aborted; tries++) {
    let r;
    try {
      r = await fetch(url, { cache: "no-store", signal });
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      return await r[as]();
    } catch (e) { if (tries === 1 && r?.status < 502 && !signal.aborted) fail(doing, e); }
    await new Promise((next) => setTimeout(next, Math.min(5, 2 ** tries) * 1000));
  }
  return null;
}
export const parse = (s) => { try { return JSON.parse(s); } catch { return undefined; } };
export const phone = () => matchMedia("(max-width: 760px)").matches;
// The pointer is a finger: the keyboard is on the screen, and focus opens it.
export const touch = () => matchMedia("(pointer: coarse)").matches;
export const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
// The next task after a frame: what a flight's click leaves for later is
// done so, a piece in each frame. In a page the browser draws no frames of,
// it comes a little later all the same.
export const nextFrame = () => new Promise((done) => {
  const late = setTimeout(done, 100);
  requestAnimationFrame(() => { clearTimeout(late); setTimeout(done); });
});
// Exact at either end, so a glide lands on its goal.
export const lerp = (a, b, e) => (e >= 1 ? b : a + (b - a) * e);
// The open card's fixed parts in the document, which every area writes into.
// The chat scrolls in `scrollEl`, and its page, below its history, is `leafEl`.
export const panel = $("#panel"), logEl = $(".log", panel), scrollEl = $(".scroll", panel), leafEl = $(".leaf", panel);
// How many screens either side of the chat's view count as about to be seen:
// what lies there gets ready to be (log.js images).
export const ahead = 1;
// About how many letters of a chat are drawn at a time, so that a tap between
// two is answered at once: laying out words the first time is most of what a chat
// costs to open.
export const SLICE = 2000;
// Icons, drawn in the colour of the text around them.
export const ICONS = {
  mic: '<path d="M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3z"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/>',
  send: '<path d="M12 19V5M5.5 11.5 12 5l6.5 6.5"/>',
  stop: '<rect x="6" y="6" width="12" height="12" rx="1.5"/>',
  pause: '<path d="M9 5.5v13M15 5.5v13"/>',
  play: '<path d="M8 5.5v13l10-6.5z"/>',
  cancel: '<circle cx="12" cy="12" r="8"/><path d="M6.5 17.5l11-11"/>',
  tick: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
  attach: '<path d="M20 11.5l-7.8 7.8a5 5 0 0 1-7.1-7.1l8.5-8.5a3.3 3.3 0 0 1 4.7 4.7l-8.5 8.5a1.7 1.7 0 0 1-2.4-2.4l7.8-7.8"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  find: '<circle cx="11" cy="11" r="6"/><path d="M15.5 15.5 20 20"/>',
  fit: '<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/>',
  back: '<path d="M19 12H5M11.5 5.5 5 12l6.5 6.5"/>',
  next: '<path d="M5 12h14M12.5 5.5 19 12l-6.5 6.5"/>',
  down: '<path d="M12 5v14M5.5 12.5 12 19l6.5-6.5"/>',
  edit: '<path d="M4 20h4L19 9l-4-4L4 16z"/><path d="M13.5 6.5l4 4"/>',
  undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>',
  open: '<path d="M14 4h6v6M20 4l-9 9"/><path d="M19 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h4"/>',
  copy: '<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M15 9V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h3"/>',
};
export function icon(name, cls, title) {
  const b = el("button", `icon ${cls || ""}`);
  b.type = "button";
  b.innerHTML = `<svg viewBox="0 0 24 24">${ICONS[name]}</svg>`;
  if (title) { b.title = title; b.setAttribute("aria-label", title); }
  return b;
}

// What a call is for, from its input as JSON text: its summary, else its gist.
export function purpose(input) {
  const v = parse(input);
  return typeof v?.summary === "string" && v.summary !== "" ? v.summary : gist(v);
}
// The gist of a call's input: its command, or the path or pattern it names.
export function gist(v) {
  const s = v && (v.command ?? v.program ?? v.path ?? v.pattern ?? v.question ?? v.query ?? v.url ?? v.name ?? v.tool);
  if (typeof s !== "string") return "";
  const line = s.split("\n")[0];
  return line.length > 90 ? line.slice(0, 90) + "…" : line;
}

// Struck through only between `~~`: a single `~` is a home directory.
const STRUCK = /^~~(?=[^\s~])([\s\S]*?[^\s~])~~(?!~)/;
// `this` is marked's Tokenizer, which its types don't say of an override.
marked.use({ tokenizer: { del(src) {
  const m = STRUCK.exec(src);
  const { lexer } = /** @type {import("marked").Tokenizer} */ (/** @type {unknown} */ (this));
  return m ? { type: "del", raw: m[0], text: m[1], tokens: lexer.inlineTokens(m[1]) } : undefined;
} } });
// A path under the home directory, as Max writes it.
export const homePath = (p) => p.replace(/^\/(home|Users)\/[^/]+(?=\/|$)|^\/root(?=\/|$)/, "~");

// An agent's Markdown as HTML that stays inside its message: nothing in it
// can style, cover, submit, navigate or rename the page around it. DOMPurify
// is that boundary: the elements Markdown makes and the HTML a README may
// use (GitHub's list, the habit agents bring: `<details>`, `<img width>`,
// `<br>`, `<sub>`, `<kbd>`…), with only the attributes they need. No `style`,
// `id` or `name`, no `class` but a code block's language, no `align` that
// floats a picture or a table over the messages below it, and every link
// opens in a new tab.
const KEPT = new Set(("h1 h2 h3 h4 h5 h6 br b i strong em a pre code img tt div ins del sup sub p ol ul table thead " +
  "tbody tfoot blockquote dl dt dd kbd q samp var hr ruby rt rp li tr td th s strike summary details caption figure " +
  "figcaption abbr bdo cite dfn mark small span time wbr").split(" "));
const purify = DOMPurify(window);
purify.addHook("uponSanitizeAttribute", (node, a) => {
  if (a.attrName === "class") a.keepAttr = node.nodeName === "CODE" && /^language-\S+$/.test(a.attrValue);
  if (a.attrName === "align") a.keepAttr = !["IMG", "TABLE", "INPUT"].includes(node.nodeName);
});
purify.addHook("afterSanitizeAttributes", (node) => {
  if (node.nodeName === "A") { node.setAttribute("target", "_blank"); node.setAttribute("rel", "noopener"); }
  // A task list's box, the only input Markdown makes: ticked or not says the rest.
  if (node.nodeName === "INPUT") node.setAttribute("aria-label", "Done");
});
// Before that, what the agent meant as text shows as text: any other tag,
// like the `<name>` in `pages/<name>/` or a `<style>`, keeps its `<`. Only
// the tag's name is read, as a browser reads it (`<x<style>` is one tag,
// named `x<style`), never where the tag ends.
marked.use({ renderer: { html: (html) => html.replace(/<\/?([a-zA-Z][^\t\n\f\r />]*)/g, (tag, name) =>
  KEPT.has(name.toLowerCase()) ? tag : tag.replaceAll("<", "&lt;")) } });
const CONTAINED = {
  ALLOWED_TAGS: [...KEPT, "input"],
  ALLOWED_ATTR: ["href", "src", "alt", "title", "width", "height", "align", "open", "start", "colspan", "rowspan",
    "type", "checked", "disabled", "class"],
  ALLOW_DATA_ATTR: false,
  ALLOW_ARIA_ATTR: false,
};
// Parsed as it is given (`async: false`), so a string.
export const proseHtml = (text) => purify.sanitize(/** @type {string} */ (marked.parse(text, { gfm: true, breaks: false, async: false })), CONTAINED);

// highlight.js, loaded when the first block of code names a language; a
// load that fails leaves that code plain and is tried again for the next.
let hljs = null, loadingHljs = null;
function highlight(code, lang) {
  const paint = (h) => { if (h.getLanguage(lang)) h.highlightElement(code); };
  if (hljs) return paint(hljs);
  loadingHljs ??= import("@highlightjs/cdn-assets/es/highlight.min.js").then((m) => (hljs = m.default), (e) => {
    loadingHljs = null;
    throw e;
  });
  loadingHljs.then(paint, (e) => console.warn("code stays plain:", e));
}

export function markdown(text) {
  const div = el("div", "prose");
  div.innerHTML = proseHtml(text);
  // Code in the colours of its language, when it names one; a diagram drawn.
  for (const code of div.querySelectorAll("pre > code")) {
    const lang = [...code.classList].find((c) => c.startsWith("language-"))?.slice(9);
    if (lang === "mermaid") diagram(code.parentElement, code.textContent);
    else if (lang) highlight(code, lang);
  }
  // Every passage keeps its source: Raw shows the Markdown as written.
  const raw = el("button", "raw-toggle", "Raw");
  raw.type = "button"; raw.title = "The Markdown as written";
  raw.onclick = (e) => {
    e.stopPropagation();
    const on = div.classList.toggle("raw");
    raw.classList.toggle("armed", on);
    if (on && !$(":scope > .source", div)) raw.before(el("div", "io source", text));
  };
  div.append(raw);
  return div;
}
// A mermaid diagram where its source was. The library loads the first time
// one is shown. A load that fails is tried again for the next diagram, under
// a new URL, since the browser keeps a failed module for the life of the
// page; only the first failure is reported, since each try's error names its
// own URL. It is one file of the page's build (rollup.config.mjs), named for
// it rather than imported, so the page's other modules never load it.
let mermaidLib = null, mermaidTries = 0, diagrams = 0;
// The node classes the page guide names, on every flowchart: what doesn't
// exist yet dashed, what goes faint, and a heavier line for the states and
// kinds sheet.css colours in the theme's tones (mermaid takes no CSS
// variables).
const CLASSES = [
  "classDef planned stroke-dasharray:6 4",
  "classDef gone stroke-dasharray:2 3,opacity:0.45",
  ...["failed", "yours", "working", "f1", "f2", "f3", "f4"].map((c) => `classDef ${c} stroke-width:2px`),
].join("\n");
// An agent's figure keeps its shape and loses its own styling, since the
// theme owns the look (harness-body lists it as styling): the lines that
// start with `style`, `classDef` or `linkStyle`, in any case, and its
// frontmatter, found as mermaid finds it, with the title a figure doesn't
// have. Some grammars take a `classDef` mid-line too, which changes only
// the diagram's look, since `ownStyle` keeps its CSS inside it. The config
// a diagram may set is refused by mermaid itself (`secure` in `diagram`).
const unstyled = (source) => source
  .replace(/^\s*-{3}\s*[\n\r][\s\S]*?[\n\r]-{3}\s*[\n\r]+/, "")
  .replace(/^[^\S\n]*(?:style|classDef|linkStyle)\b.*$/gim, "");
const classed = (source) => {
  const s = unstyled(source);
  return /^(?:\s*%%.*\n)*\s*(flowchart|graph)\b/.test(s) ? `${s}\n${CLASSES}` : s;
};
// An SVG's links keep their places and lose their targets: mermaid puts a
// node's position on its `<a>`, and a link followed would take the page
// away.
export function unlinked(root) {
  for (const a of root.querySelectorAll("a")) {
    a.removeAttribute("href");
    a.removeAttributeNS("http://www.w3.org/1999/xlink", "href");
  }
  return root;
}
// Mermaid's CSS for a diagram is a `<style>` in its SVG, which styles the
// whole page: only the rules scoped to the diagram's own id stay (card.css
// contains what they draw), so a class an agent defines can't restyle the
// page, whichever of mermaid's grammars let it through. At-rules go too: an
// agent's `@keyframes` or `@font-face` would replace the page's.
function ownStyle(fig) {
  const own = new RegExp(`^#${fig.querySelector("svg")?.id}(?![\\w-])[^~+]*$`);
  for (const style of fig.querySelectorAll("style")) {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(style.textContent);
    style.textContent = [...sheet.cssRules]
      .filter((r) => r.selectorText && !r.cssRules?.length && r.selectorText.split(",").every((s) => own.test(s.trim())))
      .map((r) => r.cssText).join("\n");
  }
  return fig;
}
export async function diagram(pre, source) {
  // A diagram sets no config: `secure` names every key, so no `themeCSS` in
  // its frontmatter or `%%{init}%%` can style the page around it.
  const m = await (mermaidLib ||= import(`./mermaid.js${mermaidTries > 0 ? `?retry=${mermaidTries}` : ""}`)
    .then(({ default: m }) => {
      m.initialize({ startOnLoad: false, theme: "neutral", securityLevel: "strict", htmlLabels: false,
        flowchart: { htmlLabels: false }, suppressErrorRendering: true,
        secure: ["secure", ...Object.keys(m.mermaidAPI.getSiteConfig())] });
      return m;
    }, (e) => {
      mermaidLib = null;
      if (mermaidTries++ === 0) fail("loading mermaid, so diagrams stay as their source", e);
    }));
  if (!m) return;
  // A source mermaid cannot draw (its grammar, a picture in it that fails)
  // is the agent's content failing, not the page: it stays as written, where
  // Max sees it, and its error, which quotes it, stays out of the brain's
  // log. Mermaid takes away what it was drawing in `<body>`, whose CSS is not
  // yet filtered (`suppressErrorRendering`).
  const svg = await m.render(`mermaid-${++diagrams}`, classed(source))
    .then((r) => r.svg, (e) => console.warn("a diagram stays as its source:", e));
  if (svg === undefined) return;
  // Labels drawn as SVG text come escaped twice ("A &amp;amp; B"): undo the
  // second, so `&` draws as written.
  const once = svg.replace(/&amp;(amp|lt|gt|quot|#\d+);/g, "&$1;");
  const fig = el("div", "diagram");
  fig.innerHTML = DOMPurify.sanitize(once, { USE_PROFILES: { svg: true, svgFilters: true, html: true } });
  pre.replaceWith(unlinked(ownStyle(fig)));
}

