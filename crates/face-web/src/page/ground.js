import { el, fail, logEl, panel, scrollEl } from "./base.js";
import { hash, load, paintedInks, paintInto, quietOf, veilStyle, wear } from "./theme.js";

// ─── The chat window's ground: its task's painting, behind whatever it shows ───
// A task with a look wears its theme over the whole card (theme.js `wear`, on
// the panel), and its ground is painted once per task and window size and set
// as the background of the card's body, the window between its header and its
// reply box, which holds still while the chat, and any page in it, scroll over
// it. The window is as wide as the chat's pane and as tall as the body, however
// short the chat in it. Every block of text in the window stands on a veil
// (card.css) that keeps its ink at its bar over the painting. Nothing here
// knows what the window shows: plain messages, a page, or both.
//
// The last few paintings are kept, so going back to a task shows its painting
// at once; each is a window-sized picture, a few MB.
const grounds = new Map(), KEEP = 4;
// The task the window was last dressed for, the look it wears now, and the
// latest dress, which alone may set what it painted.
let worn = null, wornLook = "null", dressing = 0;
// The custom properties this module set on the panel, cleared with the look.
let set = [];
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
    const before = new Set(panel.style), wearing = wear(panel, theme);
    for (const k of panel.style) if (k.startsWith("--") && !before.has(k)) set.push(k);
    for (const [k, v] of Object.entries(paintedInks(theme.palette))) setVar(k, v);
    panel.classList.add("worn");
    // Its display face, before a ground that letters with it paints.
    await wearing;
    if (mine !== dressing) return;
  } else if (!theme) return;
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
      // After the window has drawn: its paper, or the painting for the size
      // before, shows until this one lands.
      await new Promise((ok) => requestAnimationFrame(() => setTimeout(ok)));
      // The text column: the log's, whatever is in it.
      const s = getComputedStyle(logEl), pl = parseFloat(s.paddingLeft), pr = parseFloat(s.paddingRight);
      const column = { x: logEl.getBoundingClientRect().left - winEl.getBoundingClientRect().left + pl, w: logEl.clientWidth - pl - pr };
      const canvas = el("canvas"), t0 = performance.now();
      paintInto(canvas, theme, t.look, quietOf({ w: W, h: V }, column), { w: W, h: V, dpr }, column);
      const yours = getComputedStyle(document.documentElement).getPropertyValue("--yours").trim();
      g.style = veilStyle({ palette: p, canvas, dpr, column, yours, name: `soft-${hash(key)}` });
      const blob = await new Promise((ok, no) => canvas.toBlob((b) => (b ? ok(b) : no(new Error("the canvas gave no picture")))));
      g.url = URL.createObjectURL(blob);
      performance.measure(`ground ${theme.name} ${W}x${V}@${dpr}`, { start: t0 });
    })().catch((e) => { grounds.delete(key); fail(`painting ${t.name}'s ground`, e); });
  }
  grounds.set(key, g);
  for (const [k, old] of grounds) {
    if (grounds.size <= KEEP) break;
    grounds.delete(k);
    old.ready.then(() => old.url && URL.revokeObjectURL(old.url));
  }
  await g.ready;
  // A painting that failed leaves the window on its paper.
  if (mine !== dressing || !g.url) return;
  setVar("--win-w", `${W}px`);
  for (const [k, v] of Object.entries(g.style.vars)) setVar(k, v);
  frames.textContent = g.style.frames;
  winEl.style.backgroundImage = `url(${g.url})`;
  winEl.style.backgroundSize = `${W}px ${V}px`;
  panel.classList.add("painted");
}
function setVar(k, v) {
  panel.style.setProperty(k, v);
  if (!set.includes(k)) set.push(k);
}
function undress() {
  for (const k of set) panel.style.removeProperty(k);
  set = [];
  panel.classList.remove("worn", "painted");
  winEl.style.removeProperty("background-image");
  winEl.style.removeProperty("background-size");
  frames.textContent = "";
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
