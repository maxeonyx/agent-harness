import { $, ago, el, windowSize } from "./base.js";
import { byId, view } from "./map.js";
import { cam, cardShown } from "./camera.js";
import { go, openId } from "./card.js";
import { chromeChanged, nodeEls, placeMarks } from "./draw.js";

// ─── Gold: what needs Max, in order ────────────────────────────────────────
// His queue (the view's `queue`: the chats waiting on him, oldest first) as
// a numbered list over the map's top left. Each item is its number in gold,
// the chat's name and how long it has waited; number 1 is the
// largest, where to start. A click opens the chat as a click on its node
// does. The same numbers mark the chats' nodes (drawMap) and the marks at
// the screen's edge that point to them (placeMarks), so the list and the
// map say one thing. The first few items
// show, and the rest behind one button. It is built again only when the
// queue or a name in it changes. It keeps clear of the open card
// (`placeGold`), and of the find box.
const list = $("#gold"), FEW = 3, EDGE = 12;
let all = false, drawn = "", ages = [], size = null;
export function renderGold() {
  const q = (view?.queue || []).filter((x) => byId[x.task]);
  const key = JSON.stringify([all, q.map((x) => [x.task, byId[x.task].name])]);
  if (key !== drawn) { drawn = key; build(q); }
  for (const [s, since] of ages) s.textContent = ago(since);
  placeGold();
}
function build(q) {
  if (list.hidden !== !q.length) { list.hidden = !q.length; chromeChanged(); }
  size = null;
  ages = [];
  const few = !all && q.length > FEW + 1, items = few ? q.slice(0, FEW) : q;
  const out = [];
  items.forEach((x, i) => {
    const b = el("button", `item${i === 0 ? " first" : ""}`), age = el("span", "age");
    b.type = "button";
    b.append(el("span", "n", String(i + 1)), el("span", "name", byId[x.task].name), age);
    ages.push([age, x.since]);
    b.onclick = () => go(x.task);
    b.onpointerenter = () => nodeEls.get(x.task)?.classList.add("lit");
    b.onpointerleave = () => nodeEls.get(x.task)?.classList.remove("lit");
    out.push(b);
  });
  if (q.length > FEW + 1) {
    const more = el("button", "more", all ? "Fewer" : `${q.length - FEW} more`);
    more.type = "button";
    more.onclick = () => { all = !all; renderGold(); placeMarks(); };
    out.push(more);
  }
  list.replaceChildren(...out);
}
// Clear of the open card: at the top left, or the top right where the card
// covers the left, or out of the way where it covers both, as on a phone.
// Arithmetic on the card's place and the list's size, measured once per
// build, so it costs nothing on the frames the camera moves.
export function placeGold() {
  let side = "";
  if (!list.hidden && openId && cardShown) {
    size ??= { w: list.offsetWidth, top: list.offsetTop, h: list.offsetHeight };
    const l = cam.x + cardShown.x * cam.k, t = cam.y + cardShown.y * cam.k;
    const r = l + cardShown.w * cam.k, b = t + cardShown.h * cam.k;
    const clear = (x0) => l > x0 + size.w + 8 || r < x0 - 8 || t > size.top + size.h + 8 || b < size.top - 8;
    side = clear(EDGE) ? "" : clear(windowSize.w - EDGE - size.w) ? "right" : "aside";
  }
  if (list.dataset.side === side) return;
  list.dataset.side = side;
  chromeChanged();
  list.classList.toggle("right", side === "right");
  list.classList.toggle("aside", side === "aside");
}
addEventListener("resize", () => { size = null; });
// How long each has waited, as the minutes pass.
setInterval(() => { for (const [s, since] of ages) s.textContent = ago(since); }, 30_000);
