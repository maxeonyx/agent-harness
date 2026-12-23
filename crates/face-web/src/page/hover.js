import { $, ago, capital, el, gist, homePath, kTokens, windowSize } from "./base.js";
import { byId, cardStatus, graph, inputOf, isDone, look, mandateOf, parentOf, trailOf } from "./map.js";
import { drag } from "./camera.js";
import { trouble } from "./draw.js";
import { actionButton, actionsKey, actionsOf, callActionsOf } from "./actions.js";
import { go } from "./card.js";
import { drawing, waker } from "./clock.js";

// ─── The preview: the words the map does not show, and what Max can do ────
// A short hover on a node opens it beside the node: its words, which he can
// select, the task it belongs to, and its actions. It stays open while the
// pointer is on the node, on it, or in the triangle between where the
// pointer left the node and its two nearest corners, so he can travel to
// it; a moment after the pointer is in none of them, it closes. A right
// click (a long press, on touch) opens it pinned at the pointer, its
// actions as rows, until Escape or a click elsewhere.
const tip = $("#tip");
export let tipFor = null;
// Where the pointer last was on the node, once it has moved there.
let tipTimer = 0, tipClosing = 0, leftAt = null;
export function hoverable(target, id) {
  target.style.webkitTouchCallout = "none";
  target.addEventListener("pointerenter", (e) => {
    if (e.pointerType !== "mouse" || drag?.moved || tipFor?.pinned) return;
    clearTimeout(tipTimer);
    const travelling = tipFor && tipFor.target !== target && inTriangle(e.clientX, e.clientY);
    tipTimer = setTimeout(() => openTip({ id, target }), tip.hidden || travelling ? 300 : 0);
  });
  target.addEventListener("pointerleave", () => clearTimeout(tipTimer));
  target.addEventListener("contextmenu", (e) => { e.preventDefault(); openTip({ id, target, pinned: { x: e.clientX, y: e.clientY } }); });
  // A long press on touch, where the browser sends no contextmenu of its own.
  let press = null;
  target.addEventListener("pointerdown", (e) => {
    if (e.pointerType !== "touch") return;
    const at = { x: e.clientX, y: e.clientY };
    press = { at, timer: setTimeout(() => { press.fired = true; openTip({ id, target, pinned: at }); }, 550) };
  });
  target.addEventListener("pointermove", (e) => { if (press && Math.hypot(e.clientX - press.at.x, e.clientY - press.at.y) > 8) { clearTimeout(press.timer); press = null; } });
  const lift = () => { if (press) clearTimeout(press.timer); };
  target.addEventListener("pointerup", lift);
  target.addEventListener("pointercancel", lift);
  // The click that ends a long press is not a click.
  target.addEventListener("click", (e) => { if (press?.fired) { e.preventDefault(); e.stopImmediatePropagation(); } press = null; }, true);
}
function openTip(f) {
  tipFor = f; leftAt = null;
  clearTimeout(tipClosing); tipClosing = 0;
  tip.replaceChildren();
  tip.classList.toggle("pinned", !!f.pinned);
  fillTip();
  if (tipFor === f) placeTip();
}
export function hideTip() { clearTimeout(tipTimer); clearTimeout(tipClosing); tipClosing = 0; tipFor = null; leftAt = null; tip.hidden = true; tipAgain.set(Infinity); }

// Is the point in the triangle from where the pointer left the node to the
// preview's two corners nearest it?
function inTriangle(x, y) {
  if (!leftAt || tip.hidden) return false;
  const r = tip.getBoundingClientRect(), p = leftAt;
  const [a, b] = p.y <= r.top ? [[r.left, r.top], [r.right, r.top]] : p.y >= r.bottom ? [[r.left, r.bottom], [r.right, r.bottom]]
    : p.x <= r.left ? [[r.left, r.top], [r.left, r.bottom]] : [[r.right, r.top], [r.right, r.bottom]];
  const side = (q1, q2) => (x - q2[0]) * (q1[1] - q2[1]) - (q1[0] - q2[0]) * (y - q2[1]);
  const o = [p.x, p.y], d1 = side(o, a), d2 = side(a, b), d3 = side(b, o);
  return !((d1 < 0 || d2 < 0 || d3 < 0) && (d1 > 0 || d2 > 0 || d3 > 0));
}
const within = (node, x, y) => { const r = node.getBoundingClientRect(); return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom; };
addEventListener("pointermove", (e) => {
  if (!tipFor || tipFor.pinned || tip.hidden || e.pointerType !== "mouse") return;
  const x = e.clientX, y = e.clientY, onTip = within(tip, x, y), on = tipFor.target.matches(":hover");
  if (onTip) leftAt = null; else if (on) leftAt = { x, y };
  if (onTip || on || inTriangle(x, y)) { clearTimeout(tipClosing); tipClosing = 0; } else away();
});
const away = () => { if (!tipClosing) tipClosing = setTimeout(hideTip, 200); };
// Out of the window, the pointer says no more of where it is.
document.documentElement.addEventListener("pointerleave", (e) => { if (e.pointerType === "mouse" && tipFor && !tipFor.pinned && !tip.hidden) away(); });
addEventListener("pointerdown", (e) => { if (tipFor?.pinned && !tip.contains(e.target)) hideTip(); }, true);
// One he opened takes the Escape; one that came up because the pointer lies on
// a node goes with it, and what he pressed it for closes too.
addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || !tipFor || tip.hidden) return;
  if (tipFor.pinned) e.stopPropagation();
  hideTip();
}, true);

// Its words, drawn again as they change, and as the time they say moves on;
// a line that has not changed is left as it is, so what Max selected in it
// stays selected.
const tipAgain = waker(fillTip);
export function fillTip() { drawing(tipAgain, drawTip); }
function drawTip() {
  if (!tipFor || !tipFor.target.isConnected) return hideTip();
  const id = typeof tipFor.id === "function" ? tipFor.id() : tipFor.id;
  const lines = [];
  let t = null;
  let call = null;
  if (id?.startsWith("w:")) {
    const n = graph.nodes.get(id);
    if (!n) return hideTip();
    const c = call = callOf(n), w = n.work;
    lines.push(el("b", null, [c.name, c.tool].filter(Boolean).join(": ")), el("div", "now", c.made ? `Started ${ago(c.made)} ago` : !w.ended ? "Running" : `${w.failed ? "Failed" : w.stopped ? "Stopped" : "Finished"} ${ago(w.ended)} ago`));
    if (c.owner === "max" && c.passed) lines.push(el("div", null, `Passed to you by ${byId[c.passed.by]?.name || "an agent"}: ${c.passed.why}`));
    // Its input, read when it is first shown.
    const input = inputOf(c.id);
    if (input.text === undefined) input.ready.then(() => { if (input.text !== undefined && tipFor && !tip.hidden) fillTip(); });
    const said = input.text === undefined ? "" : gist(input.text);
    if (said) lines.push(el("div", "m", said));
  } else {
    t = byId[id];
    if (!t) return hideTip();
    const fc = t.fold;
    lines.push(el("b", null, t.name), el("div", "now", fc ? cardStatus(fc) : trouble(t) || look(t).text));
    // What it is, each fact a word or two of its own; where it works, as a path.
    const place = t.workdir;
    const mode = t.mode === "user-facing" ? "chat" : t.mode === "standing" ? "standing" : null;
    const what = [t.role, mode !== t.role && mode].filter(Boolean).join(" ");
    const { legs } = trailOf(t.id);
    const n = legs.filter((l) => l.began === "carry").length;
    const facts = [what && capital(what), t.origin === "fork" && "Forked", n && `Compacted ${n === 1 ? "once" : `${n} times`}`,
      fc && fc.tasks > 1 && `${fc.tasks} tasks`, t.tokens && !isDone(t) && `${kTokens(t.tokens.context)} of ${kTokens(t.window)} context`].filter(Boolean);
    if (facts.length) { const f = el("div", "facts"); f.append(...facts.map((x) => el("span", null, x))); lines.push(f); }
    if (place) { const d = el("div", "place"); d.append(el("code", null, homePath(place))); lines.push(d); }
    // Its mandate, read when it is first shown.
    const mandate = !fc && mandateOf(t.id);
    if (mandate && mandate.text === undefined) mandate.ready.then(() => { if (mandate.text !== undefined && tipFor && !tip.hidden) fillTip(); });
    if (mandate?.text) lines.push(el("div", "m", mandate.text.slice(0, 240)));
    // How its present context began, and when.
    const leg = legs.length > 1 && !fc && legs.at(-1);
    if (leg) lines.push(el("div", "leg", `${BEGAN[leg.began] || leg.began} ${ago(leg.at)} ago`));
  }
  const words = tip.querySelector(".words") || tip.appendChild(el("div", "words"));
  lines.forEach((line, i) => {
    const old = words.children[i];
    if (!old) words.append(line);
    else if (old.tagName !== line.tagName || old.className !== line.className || old.textContent !== line.textContent) old.replaceWith(line);
  });
  while (words.children.length > lines.length) words.lastChild.remove();
  if (t) fillTipActions(t);
  else fillCallActions(call);
  tip.hidden = false;
}
const BEGAN = { start: "Started", carry: "Compacted", join: "Took in results", version: "Went back" };
// A chip's call, as whoever holds it now has it: a task's background
// calls, or for Max, what some task handed him.
function callOf(n) {
  const w = n.work;
  const calls = w.holder === "max" ? Object.values(byId).flatMap((t) => t.handed || []) : byId[w.holder]?.background || [];
  return calls.find((c) => c.id === w.call)
    || { id: w.call, name: w.name ?? "Background work", tool: null, status: w.running ? "running" : "settled", owner: w.holder };
}
// The task it belongs to, its actions, and Open: drawn again only when
// they change, so an armed action stays armed.
function fillTipActions(t) {
  const parent = byId[parentOf(t)], list = actionsOf(t), pinned = !!tipFor.pinned;
  const key = `${t.id}:${parent?.id}:${parent?.name}:${pinned}:${actionsKey(list)}`;
  let foot = tip.querySelector(".foot");
  if (foot?.dataset.key === key) return;
  if (!foot) tip.append(foot = el("div", "foot"));
  foot.dataset.key = key;
  const why = el("div", "why");
  const report = (text) => { why.textContent = text; };
  const open = el("button", `open${pinned ? " row" : ""}`, "Open");
  open.type = "button";
  open.onclick = () => { hideTip(); go(t.id); };
  const acts = el("div", "acts");
  acts.append(...list.map((a) => actionButton(a, pinned, report)), open);
  const up = parent && el("button", "up", `↑ ${parent.name}`);
  if (up) { up.type = "button"; up.title = `Open ${parent.name}`; up.onclick = () => { hideTip(); go(parent.id); }; }
  foot.replaceChildren(...[up, acts, why].filter(Boolean));
}
// Background work's actions, drawn again only when they change.
function fillCallActions(call) {
  const list = callActionsOf(call), pinned = !!tipFor.pinned;
  const key = `${call.id}:${pinned}:${actionsKey(list)}`;
  let foot = tip.querySelector(".foot");
  if (foot?.dataset.key === key) return;
  if (!foot) tip.append(foot = el("div", "foot"));
  foot.dataset.key = key;
  const why = el("div", "why");
  const acts = el("div", "acts");
  acts.append(...list.map((a) => actionButton(a, pinned, (text) => { why.textContent = text; })));
  foot.replaceChildren(acts, why);
}
// Beside the node, below it if there is room; pinned, at the pointer.
function placeTip() {
  const w = tip.offsetWidth, h = tip.offsetHeight, f = tipFor;
  let x, y;
  if (f.pinned) {
    x = f.pinned.x; y = f.pinned.y;
    if (x + w > windowSize.w - 8) x -= w;
    if (y + h > windowSize.h - 8) y -= h;
  } else {
    const r = f.target.getBoundingClientRect();
    y = r.bottom + 8;
    if (y + h > windowSize.h - 8) y = r.top - h - 8;
    x = r.left + r.width / 2 - w / 2;
  }
  tip.style.left = `${Math.max(8, Math.min(windowSize.w - w - 8, x))}px`;
  tip.style.top = `${Math.max(8, Math.min(windowSize.h - h - 8, y))}px`;
}
