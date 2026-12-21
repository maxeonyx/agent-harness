import { el, windowSize } from "./base.js";

// ─── Hints ─────────────────────────────────────────────────────────────────
// What a control does, shown when a mouse rests on it, in the page's own
// style rather than the browser's. An element's `title` is its hint: while
// the pointer is over it the title is set aside, so the browser shows none
// of its own (and again whenever the page changes it meanwhile), and it
// comes back when the pointer leaves. What has no element of its own, a
// ball of a blob, names its hint by `aim`.
const hint = el("div");
hint.id = "hint";
hint.hidden = true;
document.body.append(hint);
// `under` is the element the mouse is on, `over` what its hint is of.
let under = null, over = null, aimed = null, timer = 0;
const retitled = new MutationObserver(() => {
  if (!over?.hasAttribute("title")) return;
  over.dataset.hint = over.title;
  over.removeAttribute("title");
  if (!hint.hidden) show();
});

document.addEventListener("pointerover", (e) => {
  if (e.pointerType !== "mouse") return;
  under = e.target;
  if (!aimed) enter();
});
document.addEventListener("pointerout", (e) => {
  under = e.relatedTarget;
  if (over && over !== aimed && !over.contains(e.relatedTarget)) leave();
});
document.addEventListener("pointerdown", leave, true);
addEventListener("blur", leave);

function show() {
  if (!over?.isConnected || !over.dataset.hint) return;
  hint.textContent = over.dataset.hint;
  hint.hidden = false;
  const r = over.getBoundingClientRect(), h = hint.getBoundingClientRect();
  const x = Math.max(6, Math.min(windowSize.w - h.width - 6, r.left + r.width / 2 - h.width / 2));
  const y = r.top - h.height - 6 >= 6 ? r.top - h.height - 6 : r.bottom + 6;
  hint.style.left = `${x}px`;
  hint.style.top = `${y}px`;
}
// A mouse on what takes no pointer itself, a ball of a blob (`log.js`):
// its hint is `text`, shown over `box`, until it is aimed at null; an
// element's own title waits meanwhile.
export function aim(box, text) {
  if (text) { hold(box, text); aimed = box; return; }
  if (over === aimed) leave();
  aimed = null;
  enter();
}
// The hint of the titled element the mouse is on, if any.
function enter() {
  const target = under?.closest?.("[title]");
  if (!target || target === over) return;
  hold(target, target.title);
  target.removeAttribute("title");
  retitled.observe(target, { attributeFilter: ["title"] });
}
// The mouse on `target`, whose hint is `text`: shown once it rests there,
// or at once if a hint showed as it came.
function hold(target, text) {
  const showing = !hint.hidden;
  leave();
  over = target;
  target.dataset.hint = text;
  timer = setTimeout(show, showing ? 0 : 450);
}
// Gone, and the title back where it was.
function leave() {
  clearTimeout(timer);
  hint.hidden = true;
  if (!over) return;
  retitled.disconnect();
  if (over !== aimed && over.dataset.hint) over.title = over.dataset.hint;
  delete over.dataset.hint;
  over = null;
}
