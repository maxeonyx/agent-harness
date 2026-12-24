import { $, el, fail, icon, panel, touch } from "./base.js";
import { DOC, goBack, hashed, openId } from "./card.js";
import { focusBox, toBox } from "./compose.js";
import { lookAt } from "./cut.js";
import { sameOn } from "./looking.js";

// ─── A picture, or a page an agent built, filling the window, to talk about ─
// A press on a picture of a chat's page opens it over the chat, with the
// chat's own reply box and a microphone still under it, and the page's others
// either side: a swipe, an arrow key or an arrow at the side moves on. A
// press on a link to a page an agent built opens that, by itself. What he
// says there goes to the agent with the picture he was on, or what the page
// said it was showing (cut.js), so moving on is all he does to say which he
// means.
//
// The box is never moved in the document, so his words, his caret, a
// dictation and the phone's keyboard carry on through opening, moving and
// closing: the card's panel fills the window, and what else is in it is
// hidden at the size it was, so the chat is where he left it (closeup.css).
//
// It is an entry of the browser's history, so Back closes it, and a reload,
// his or a new build's, opens it again on the same picture.
const map = panel.parentElement;
let view = null;
// Whether the history's entry is one of the view's; and, once the page has
// loaded, what was open in it before.
let stepIn = !!history.state?.look, left = history.state?.look;

const pictures = (sheet) => [...sheet.querySelectorAll(".picture > a, .pictures > a")].map((a, i, all) =>
  ({ picture: a.pathname.split("/").pop(), alt: a.firstChild.alt, nth: i + 1, of: all.length }));

// Opens the page's picture whose link is `a`.
export function closeup(sheet, a) {
  const at = [...sheet.querySelectorAll(".picture > a, .pictures > a")].indexOf(a);
  if (view || at < 0) return;
  stepIn = true;
  history.pushState({ ...history.state, look: { task: sheet.task, doc: DOC } }, "");
  open(pictures(sheet), at);
}
// A press on a link, in the chat or its page, that asks for no tab of the
// browser's own.
panel.addEventListener("click", (e) => {
  const a = e.target.closest("a[href]");
  if (view || !a || !built(a) || e.defaultPrevented || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
  e.preventDefault();
  stepIn = true;
  history.pushState({ ...history.state, look: { task: openId, doc: DOC } }, "");
  open([{ page: a.href, title: a.textContent.trim() || a.href }], 0);
});
// Whether `url` is a page an agent built: they are served beside the harness,
// at `pages.` where it has its own name. No page of the harness's own origin
// opens here, since it could do whatever the harness can.
const built = (url) => url.protocol === "https:" && url.hostname === location.hostname.replace(/^[^.]+/, "pages") && url.origin !== location.origin;
// Once task `task` is shown, its page in `sheet`: opens what was, before a reload.
export function reopen(sheet, task) {
  if (!left || !history.state?.look || left.task !== task || !(left.on?.page || sheet.page)) return;
  const { on } = left, all = pictures(sheet);
  left = null;
  if (on?.page) return open([on], 0);
  // The page may have changed meanwhile.
  const at = all.findLastIndex((o) => sameOn(o, on)), alike = at < 0 ? all.findIndex((o) => o.picture === on?.picture) : at;
  if (alike >= 0) open(all, alike); else forget();
}
function open(items, at) {
  const root = el("section", "closeup"), strip = el("div", "strip"), head = el("header");
  const close = el("button", "x"), prev = icon("back", "step prev", "The one before"), next = icon("next", "step next", "The next one");
  root.setAttribute("aria-label", items[at].page ? "A page" : "Pictures");
  close.type = "button"; close.title = "Back to the chat"; close.setAttribute("aria-label", close.title);
  close.onclick = closeCloseup; prev.onclick = () => move(-1); next.onclick = () => move(1);
  head.append(...(items[at].page ? [linked(items[at]), el("span", "nth")] : [el("span", "nth"), el("span", "title")]), close);
  view = { root, strip, items, at: -1, aim: null, w: 0 };
  view.panes = items.map((o) => o.page ? frame(o) : pane(o));
  strip.append(...view.panes);
  root.append(head, strip, prev, next);
  strip.onscroll = scrolled;
  strip.onscrollend = () => { if (view && view.aim === nearest()) view.aim = null; };
  root.addEventListener("mousedown", pressed);
  root.addEventListener("touchstart", pinch, { passive: true });
  root.addEventListener("touchmove", pinch, { passive: false });
  for (const e of hidden()) { const { offsetWidth: w, offsetHeight: h } = e; e.style.width = `${w}px`; e.style.height = `${h}px`; }
  map.classList.add("looking");
  $(".compose", panel).before(root);
  // The keyboard, or the window turned: still on the one he is on.
  view.sized = new ResizeObserver(() => { if (view) { view.w = strip.clientWidth; view.panes.forEach(shape); strip.scrollTo({ left: view.at * view.w, behavior: "instant" }); } });
  show(at);
  view.sized.observe(strip);
}
const hidden = () => [...panel.children].filter((e) => !e.matches(".closeup, .compose, .wake"));
// The view gone, and nothing before him but the chat.
export function shutCloseup() {
  if (!view) return;
  view.sized.disconnect();
  view.root.remove();
  view = null;
  map.classList.remove("looking");
  for (const e of hidden()) e.style.width = e.style.height = "";
  lookAt(null);
}
// The same, and its entry of the history; false if it was not open.
export function closeCloseup() {
  if (!view) return false;
  const { doc } = history.state?.look ?? {};
  shutCloseup();
  if (!touch()) focusBox();
  if (doc === DOC) goBack(); else forget();
  return true;
}
function forget() {
  history.replaceState({ ...history.state, look: undefined }, "");
  stepIn = false;
}
// The browser went back or forward: whether only in or out of the view.
export function stepped() {
  const was = stepIn, look = history.state?.look;
  stepIn = !!look;
  if (!(was || look) || !openId || hashed().task !== openId) return false;
  if (!look) shutCloseup();
  else if (!view) { left = look; reopen($(".sheet", panel), openId); }
  return true;
}

// ─── One after the other ───────────────────────────────────────────────────
function show(at) {
  if (at === view.at) return;
  const { items, panes, root } = view, on = items[at], was = panes[view.at];
  view.at = at;
  if (was) fit(was);
  for (const p of panes.slice(Math.max(0, at - 1), at + 2)) p.load();
  $(".nth", root).textContent = on.of > 1 ? `${on.nth} of ${on.of}` : "";
  if (on.alt) $(".title", root).textContent = $(".title", root).title = on.alt;
  $(".prev", root).hidden = at === 0; $(".next", root).hidden = at === items.length - 1;
  history.replaceState({ ...history.state, look: { ...history.state.look, on } }, "");
  lookAt(on);
}
function move(by) {
  const at = view.at + by;
  if (!view.items[at]) return;
  // Until it is there, what it slides past is not what he is on.
  view.aim = at;
  show(at);
  view.strip.scrollTo({ left: at * view.w, behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "instant" : "smooth" });
}
const nearest = () => Math.round(view.strip.scrollLeft / view.strip.clientWidth);
function scrolled() {
  if (!view || view.aim !== null || view.strip.clientWidth !== view.w) return;
  show(Math.max(0, Math.min(view.items.length - 1, nearest())));
}
// The arrows are the view's, but where they move his caret among words; any
// other key pressed with the focus nowhere is for the box.
addEventListener("keydown", (e) => {
  if (!view || e.ctrlKey || e.metaKey || e.altKey) return;
  const box = e.target.closest?.("input, textarea, [contenteditable]"), by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
  if (by && !box?.value) { e.preventDefault(); move(by); }
  else if (!box && !e.target.closest?.("button") && (e.key.length === 1 || e.key === "Enter")) toBox(e);
});

// ─── A page an agent built ─────────────────────────────────────────────────
// Its name, which opens it in a tab of its own.
function linked(on) {
  const a = el("a", "title", on.title);
  a.href = on.page; a.target = "_blank"; a.rel = "noopener"; a.title = "Open it in a tab";
  return a;
}
// It runs as it would in a tab of its own, but can't take this one elsewhere,
// or open a dialog over it.
function frame(on) {
  const p = el("div", "shot page"), f = el("iframe");
  f.sandbox = "allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox allow-downloads";
  f.title = on.title;
  p.append(f);
  return Object.assign(p, { load() { f.src = on.page; } });
}
// All the harness takes from it: a few words for what it is showing now, which
// is what he then talks about.
addEventListener("message", ({ source, data }) => {
  const f = view?.panes[view.at].firstChild;
  if (!f?.contentWindow || source !== f.contentWindow || typeof data?.showing !== "string") return;
  const { page, title } = view.items[view.at], showing = data.showing.slice(0, 1000).replace(/\s+/g, " ").trim().slice(0, 200);
  $(".nth", view.root).textContent = showing;
  lookAt({ page, title, ...(showing ? { showing } : {}) });
});

// ─── A picture ─────────────────────────────────────────────────────────────
// Whole, unless that would make it much smaller than the window is wide: then
// as wide, to scroll down. Pressed, at its own size, the point he pressed
// staying under the pointer, and pressed again as it was. Two fingers or Ctrl and the
// wheel take it to any size, which here only the page can do: the browser's
// own pinch is off over the map.
function pane(on) {
  const p = el("div", "shot"), img = el("img");
  img.alt = on.alt; img.draggable = false; img.decoding = "async";
  img.onerror = () => fail("loading a picture the brain holds", `/picture/${on.picture} did not load`);
  img.onload = () => shape(p);
  p.append(img);
  return Object.assign(p, { shown: 1, top: 0, load() { if (!img.src) img.src = `/picture/${on.picture}`; } });
}
const scale = (p) => p.firstChild.getBoundingClientRect().width / p.firstChild.naturalWidth;
function shape(p) {
  const { naturalWidth: w, naturalHeight: h } = p.firstChild;
  if (w) p.classList.toggle("tall", Math.min(w, p.clientWidth) * h / w > 1.35 * p.clientHeight);
}
function fit(p) {
  if (!p.classList.contains("big")) return;
  p.classList.remove("big"); p.firstChild.style.width = "";
  p.scrollTop = p.top;
}
function zoom(p, to, x, y) {
  const img = p.firstChild, was = img.getBoundingClientRect();
  if (!img.naturalWidth) return;
  if (!p.classList.contains("big")) { p.shown = scale(p); p.top = p.scrollTop; }
  if (to <= p.shown * 1.01) return fit(p);
  p.classList.add("big");
  img.style.width = `${img.naturalWidth * Math.min(to, Math.max(2, p.shown * 6))}px`;
  const is = img.getBoundingClientRect();
  p.scrollLeft += is.left + (x - was.left) / was.width * is.width - x;
  p.scrollTop += is.top + (y - was.top) / was.height * is.height - y;
}
// On a computer a press in the view takes the keys to it, from the box; on a
// phone the box keeps the focus, and so the keyboard stays as it is.
function pressed(e) {
  e.preventDefault();
  view.aim = null;
  if (!touch()) document.activeElement?.blur();
  const p = view.panes[view.at], big = p.classList.contains("big"), from = { x: e.clientX, y: e.clientY };
  if (e.button !== 0 || e.target !== p.firstChild) return;
  let moved = false;
  const drag = (m) => {
    moved ||= Math.hypot(m.clientX - from.x, m.clientY - from.y) > 4;
    if (big && moved) p.scrollBy(-m.movementX, -m.movementY);
  };
  addEventListener("mousemove", drag);
  addEventListener("mouseup", (u) => {
    removeEventListener("mousemove", drag);
    if (moved || !view) return;
    if (big) fit(p); else zoom(p, Math.max(1, scale(p) * 1.6), u.clientX, u.clientY);
  }, { once: true });
}
let pinched = null;
function pinch(e) {
  view.aim = null;
  if (e.touches.length !== 2) { pinched = null; return; }
  const [a, b] = e.touches, p = view.panes[view.at], d = Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY);
  if (e.type === "touchstart") { pinched = { d, from: scale(p) }; return; }
  if (!pinched) return;
  if (e.cancelable) e.preventDefault();
  zoom(p, pinched.from * d / pinched.d, (a.clientX + b.clientX) / 2, (a.clientY + b.clientY) / 2);
}
// Over the view and its box, never the map's.
panel.addEventListener("wheel", (e) => {
  if (!view || !e.ctrlKey) return;
  e.preventDefault(); e.stopPropagation();
  const p = view.panes[view.at];
  zoom(p, scale(p) * Math.exp(-e.deltaY * (e.deltaMode ? .05 : .0015)), e.clientX, e.clientY);
}, { passive: false });
