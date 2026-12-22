// ─── A worker that lays out projects off the page's thread ────────────────
// Each message is a project's root (`id`), its nodes as told since the
// version `on` of them (layout.js's `toldInput`; all of them when `on` is
// null), making them the version `v`, and the `mark` of the layout of it the
// page holds, or null. Each answer, in the order they came, is that project
// laid out and its lines drawn (layout.js's `project`), as sent after the
// layout of that mark (`sentLayout`), or whole when this worker has no such
// layout, so the page is never sent a change to one it doesn't hold. Each
// project's Composer is kept between its layouts, so a change recomposes
// only what it touches, until a message `{keep: ids}` names the projects the
// map still shows, unanswered. Its layout is kept on the device (kept.js)
// for the next open, at most once every KEEP_EVERY ms while it changes; the
// first store failure is said as `{unkept: why}`, and dots the layout had to
// misplace as `{toldMisplaced: why}`, each out of that order.
import { Composer, heardInput, project, sentLayout } from "./layout.js";
import { keepLayout } from "./kept.js";

const KEEP_EVERY = 5000;
const held = new Map();   // id -> {composer, told: its nodes heard, v: their version, sent: its layout sent}
const unkept = new Set();
let keeping = null, told = false;
onmessage = (e) => {
  if (e.data.keep) {
    const keep = new Set(e.data.keep);
    for (const id of held.keys()) if (!keep.has(id)) held.delete(id);
    return;
  }
  const { id, v, on, mark } = e.data;
  if (!held.has(id)) held.set(id, { composer: new Composer(), told: [], v: null, sent: null });
  const h = held.get(id);
  // The page starts another worker, told everything whole.
  if (on !== null && on !== h.v) throw new Error(`asked to lay out the project ${id} from a change to version ${on} of its nodes, holding version ${h.v}`);
  h.told = heardInput(on === null ? [] : h.told, e.data);
  h.v = v;
  const laid = project(h.told, h.composer);
  if (laid.misplaced.length) postMessage({ toldMisplaced: `${laid.misplaced.length} dots, the first ${laid.misplaced[0]}` });
  const from = [h.sent, laid].find((l) => l?.mark === mark) ?? null;
  postMessage(sentLayout(from, laid));
  h.sent = laid;
  // The page drew it from the layout kept, so it is kept.
  if (from === laid) return;
  unkept.add(id);
  keeping ??= setTimeout(keepAll, KEEP_EVERY);
};
// Each layout sent since the last kept, keyed by its input as JSON, which
// the page's next open looks it up by.
function keepAll() {
  keeping = null;
  for (const id of unkept) {
    const h = held.get(id);
    if (h) keepLayout(id, JSON.stringify(h.told), h.sent).catch((why) => { if (!told) postMessage({ unkept: String(why) }); told = true; });
  }
  unkept.clear();
}
