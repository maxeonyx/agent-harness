import { fail, windowSize } from "./base.js";
import { byId, centre, graph, isDone, radius, shown, view } from "./map.js";
import { cam, cardShown } from "./camera.js";
import { openId } from "./card.js";
import { now, waker } from "./clock.js";
import { staged } from "./health.js";
import { act, can, tab } from "./tab.js";

// ─── What Max has seen ─────────────────────────────────────────────────────
// A finished task was on Max's screen once its own node (a dot, a fold, an
// archive card) sat in view, big enough to read and not under the open
// card, for DWELL ms on end, while the page showed and he had used it in
// the last IDLE ms; or once he opened its card. One of his own chats only
// by its card: its node says it finished, not what it last said. The tab
// then says `Shown` of it, once (core's `Fact::Shown`), and again over the
// next link if the brain refused that, and the brain folds it 30 min later (core's
// `attention::Folds`). Only a brain that folds takes it.
//
// It looks again as the map is drawn, as the camera moves, and as Max uses
// the page, and wakes only for a dwell that is under way: with nothing
// finished and unshown in view, it keeps no timer.
const DWELL = 2000, IDLE = 120_000, LEGIBLE = 6;
let usedAt = -Infinity;
const since = new Map();  // task id -> when its node came into view, this time
const said = new Set();   // said Shown, and not finished again since
let saidChanged = 0;      // bumped on each change to `said`
// Said, and refused on the link `refusedOn`: said again once the tab relinks,
// not at each frame or key while the same brain would refuse it again.
const refused = new Set();
let refusedOn = null;
const dwelt = waker(() => staged("watching what is on screen", watch));
for (const type of ["pointerdown", "keydown", "wheel", "touchstart"]) {
  addEventListener(type, () => { const idle = now() - usedAt >= IDLE; usedAt = now(); if (idle && pending.length) watch(); }, { capture: true, passive: true });
}
document.addEventListener("visibilitychange", () => watch());

// The tasks whose rows say they are finished and unshown, and not said:
// read again only when the graph or the rows changed.
let pending = [], of = null;
function candidates() {
  if (refused.size && tab?.ws !== refusedOn) {
    for (const id of refused) said.delete(id);
    refused.clear();
    saidChanged++;
  }
  if (of?.graph === graph && of.view === view && of.open === openId && of.said === saidChanged) return pending;
  for (const id of said) if (!byId[id]?.unshown && said.delete(id)) saidChanged++;
  pending = [];
  for (const [id, n] of graph.nodes) if (n.task === id && byId[id]?.unshown && isDone(byId[id]) && !said.has(id)) pending.push(id);
  if (openId && byId[openId]?.unshown && isDone(byId[openId]) && !said.has(openId) && !graph.nodes.has(openId)) pending.push(openId);
  of = { graph, view, open: openId, said: saidChanged };
  return pending;
}
// Whether node `id`, drawn as `s`, can be read on screen now.
function inView(id, s) {
  const c = s.card ? { x: s.x + s.w / 2, y: s.y + s.h / 2 } : centre(s);
  if (!s.card && 2 * radius(graph.nodes.get(id)) * cam.k < LEGIBLE) return false;
  if (cardShown && c.x >= cardShown.x && c.x <= cardShown.x + cardShown.w && c.y >= cardShown.y && c.y <= cardShown.y + cardShown.h) return false;
  const x = cam.x + c.x * cam.k, y = cam.y + c.y * cam.k;
  return x >= 0 && y >= 0 && x <= windowSize.w && y <= windowSize.h;
}
export function watch() {
  if (can.folds !== true) return;
  const t = now(), watching = !document.hidden && t - usedAt < IDLE, seen = [];
  let next = Infinity;
  for (const id of candidates()) {
    const s = shown.get(id);
    if (watching && id === openId) { seen.push(id); continue; }
    if (!watching || !s || !byId[id].owner || !inView(id, s)) { since.delete(id); continue; }
    const from = since.get(id) ?? since.set(id, t).get(id);
    if (t - from >= DWELL) seen.push(id);
    else next = Math.min(next, from + DWELL);
  }
  for (const id of since.keys()) if (!byId[id]?.unshown) since.delete(id);
  dwelt.set(next);
  if (!seen.length) return;
  for (const id of seen) { said.add(id); since.delete(id); }
  pending = pending.filter((id) => !said.has(id));
  of.said = ++saidChanged;
  const link = tab?.ws;
  act(seen.map((id) => ({ Shown: id }))).then((why) => {
    if (!why) return;
    for (const id of seen) refused.add(id);
    refusedOn = link;
    fail("saying which finished work Max saw", why);
  });
}
