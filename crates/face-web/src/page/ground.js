import { $, ahead, el, fail, logEl, panel, scrollEl } from "./base.js";
import { paint, paints } from "./painter.js";
import { measured } from "./health.js";
import { hash, load, paintedInks, veilStyle, wear } from "./theme.js";

// ─── The chat window's ground: its task's painting, behind whatever it shows ───
// A task with a look wears its theme over the whole card (theme.js `wear`, on
// the panel), and its ground is painted once per task and window size, off the
// page's thread (painter.js), and set as the background of the card's body, the
// window between its header and its reply box, which holds still while the
// chat, and any page in it, scroll over it. The window is as wide as the chat's
// pane and as tall as the body, however short the chat in it. Every block of
// text in the window stands on a veil (card.css) that keeps its ink at its bar
// over the painting. Nothing here knows what the window shows: plain messages,
// a page, or both. Until its painting lands, or when painting it fails, or in a
// browser that can't paint (painter.js `paints`), the window stands on its
// theme's plain paper, or the same task's painting for the size before: never
// a painting that failed to replace it.
//
// The last few paintings are kept here, so going back to a task shows its
// painting at once; each is a window-sized picture, a few MB. The painter keeps
// more, across reloads.
const grounds = new Map(), KEEP = 4;
// The task the window was last dressed for, the look it wears now, and the
// latest dress, which alone may set what it painted.
let worn = null, wornLook = "null", dressing = 0;
// The custom properties this module set on the panel for the look, cleared with it.
let set = [];
// Those it set for the painting, each with the value it covered, put back when the painting goes.
const drawn = new Map();
// The soft veils' strength down the window, as keyframes (theme.js `veilStyle`).
const frames = el("style");
document.head.append(frames);
// The window last painted for. The same width with less height is a phone's
// keyboard coming up (the window resizes its content): the painting keeps its
// height, its foot under the keyboard, rather than recompose.
let painted = { w: 0, h: 0 };
const winEl = panel.querySelector(":scope > .body");

// Dresses the window for `t`, the task the card shows: called on every render,
// it does something only when the task or its look changes.
export function dressWindow(t) {
  const at = JSON.stringify([t.id, t.look ?? null]);
  if (at === worn?.at) return;
  worn = { at, t };
  dress(t);
}

async function dress(t) {
  const mine = ++dressing, look = JSON.stringify(t.look ?? null);
  const theme = t.look && await load(t.look.theme).catch((e) => fail(`loading ${t.name}'s theme`, e));
  if (mine !== dressing) return;
  if (look !== wornLook) {
    undress();
    wornLook = look;
    if (!theme) return;
    // Its display face loads behind: the text sets in it once it is here, and the painter loads its own.
    const before = new Set(panel.style);
    wear(panel, theme).catch((e) => fail(`wearing ${t.name}'s theme`, e));
    for (const k of panel.style) if (k.startsWith("--") && !before.has(k)) set.push(k);
    for (const [k, v] of Object.entries(paintedInks(theme.palette))) setVar(k, v);
    panel.classList.add("worn");
  } else if (!theme) return;
  if (!paints) return;
  const W = scrollEl.clientWidth, V = W === painted.w ? Math.max(painted.h, winEl.clientHeight) : winEl.clientHeight;
  // A card not laid out yet is painted once it has a size (the observer below).
  if (!W || !V) return;
  painted = { w: W, h: V };
  const dpr = Math.min(2, devicePixelRatio || 1), p = theme.palette;
  const key = JSON.stringify([t.id, t.look, W, V, dpr]);
  let g = grounds.get(key);
  grounds.delete(key);
  if (!g) {
    g = { key };
    g.ready = (async () => {
      // Once the window has been laid out, so its column reads without forcing a layout mid-render.
      await new Promise((ok) => requestAnimationFrame(() => setTimeout(ok)));
      // A card closed meanwhile has no window to measure: painted when it opens again.
      if (!winEl.offsetWidth) { grounds.delete(key); return; }
      // The text column: the log's, whatever is in it.
      const s = getComputedStyle(logEl), pl = parseFloat(s.paddingLeft), pr = parseFloat(s.paddingRight);
      const column = { x: leftIn(logEl, winEl) + pl, w: logEl.clientWidth - pl - pr };
      const t0 = performance.now(), { theme: name, ...who } = t.look;
      const r = await paint({ theme: name, who, w: W, h: V, dpr, column, derive: "veil" });
      const yours = getComputedStyle(document.documentElement).getPropertyValue("--yours").trim();
      g.style = veilStyle({ palette: p, ...r.derived, column, yours, name: `soft-${hash(key)}` });
      g.url = URL.createObjectURL(r.blob);
      measured(`ground ${name} ${W}x${V}@${dpr} ${r.painted ? `painted, ${Math.round(r.ms)} ms in the worker` : "kept"}`, t0);
    })().catch((e) => { grounds.delete(key); fail(`painting ${t.name}'s ground (${t.look.theme}, ${W}x${V} at ${dpr}x), so its window stands on plain paper`, e); });
  }
  grounds.set(key, g);
  for (const [k, old] of grounds) {
    if (grounds.size <= KEEP) break;
    grounds.delete(k);
    old.ready.then(() => old.url && URL.revokeObjectURL(old.url));
  }
  await g.ready;
  if (mine !== dressing) return;
  if (!g.url) return bare();
  drawVar("--win-w", `${W}px`);
  for (const [k, v] of Object.entries(g.style.vars)) drawVar(k, v);
  frames.textContent = g.style.frames;
  winEl.style.backgroundImage = `url(${g.url})`;
  winEl.style.backgroundSize = `${W}px ${V}px`;
  panel.classList.add("painted");
}
// How far right of `outer` its descendant `inner` lies, as laid out: a card
// in flight is scaled, and what a box measures with it.
function leftIn(inner, outer) {
  const wide = outer.getBoundingClientRect().width / outer.offsetWidth;
  return (inner.getBoundingClientRect().left - outer.getBoundingClientRect().left) / wide;
}
function setVar(k, v) {
  panel.style.setProperty(k, v);
  if (!set.includes(k)) set.push(k);
}
function drawVar(k, v) {
  if (!drawn.has(k)) drawn.set(k, panel.style.getPropertyValue(k));
  panel.style.setProperty(k, v);
}
// The window on its theme's plain paper: the painting, and what was set for it, gone.
function bare() {
  for (const [k, was] of drawn) if (was) panel.style.setProperty(k, was); else panel.style.removeProperty(k);
  drawn.clear();
  panel.classList.remove("painted");
  winEl.style.removeProperty("background-image");
  winEl.style.removeProperty("background-size");
  frames.textContent = "";
}
function undress() {
  bare();
  for (const k of set) panel.style.removeProperty(k);
  set = [];
  panel.classList.remove("worn");
}
// The window settling at another size (a desktop window dragged, a phone
// turned) paints it again, once the size has held a moment; a keyboard coming
// up keeps the painting (`painted`).
let settling;
const settles = new ResizeObserver(() => {
  clearTimeout(settling);
  settling = setTimeout(() => { if (worn && !panel.hidden) dress(worn.t); }, 250);
});
settles.observe(scrollEl);
settles.observe(winEl);
// Only the blocks of the window within `ahead` screens of the view run their
// soft veil's view timeline; the rest are `far` (card.css), so what moving
// the log costs stays that of a few screens, however long the log grows. The
// browser says which are near, out to `ahead` screens either side of the
// view, for the log's blocks and the page's. A block is born near, and is
// marked once the browser has first seen it.
const near = new IntersectionObserver((seen) => { for (const e of seen) e.target.classList.toggle("far", !e.isIntersecting); },
  { root: scrollEl, rootMargin: `${ahead * 100}% 0px` });
for (const holder of [logEl, $(".sheet", panel)]) {
  for (const b of holder.children) near.observe(b);
  new MutationObserver((changes) => {
    for (const c of changes) {
      for (const b of c.addedNodes) if (b.nodeType === Node.ELEMENT_NODE) near.observe(b);
      for (const b of c.removedNodes) if (b.nodeType === Node.ELEMENT_NODE) near.unobserve(b);
    }
  }).observe(holder, { childList: true });
}
