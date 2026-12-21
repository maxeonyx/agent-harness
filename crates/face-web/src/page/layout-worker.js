// ─── A worker that lays out projects off the page's thread ────────────────
// Each message is a project's root (`id`) and its nodes as told since the
// last (layout.js's `toldInput`; `whole` when the page holds nothing of it
// here), and each answer, in the order they came, is that project laid out
// and its lines drawn (layout.js's `project`), as sent since the last
// (`sentLayout`), or `{quiet: true}` when asked `quiet` (the page holds the
// layout already). Each project's Composer is kept between its layouts, so a
// change recomposes only what it touches, until a message `{keep: ids}`
// names the projects the map still shows, unanswered. Its layout is kept on
// the device (kept.js) for the next open, at most once every KEEP_EVERY ms
// while it changes; the first store failure is said as `{unkept: why}`, and
// dots the layout had to misplace as `{toldMisplaced: why}`, each out of
// that order.
import { Composer, heardInput, project, sentLayout } from "./layout.js";
import { keepLayout } from "./kept.js";

const KEEP_EVERY = 5000;
const held = new Map();   // id -> {composer, told: its nodes heard, sent: its layout sent}
const unkept = new Set();
let keeping = null, told = false;
onmessage = (e) => {
  if (e.data.keep) {
    const keep = new Set(e.data.keep);
    for (const id of held.keys()) if (!keep.has(id)) held.delete(id);
    return;
  }
  const { id, whole } = e.data;
  if (!held.has(id)) held.set(id, { composer: new Composer(), told: [], sent: null });
  const h = held.get(id);
  if (whole) Object.assign(h, { told: [], sent: null });
  h.told = heardInput(h.told, e.data);
  const laid = project(h.told, h.composer);
  if (laid.misplaced.length) postMessage({ toldMisplaced: `${laid.misplaced.length} dots, the first ${laid.misplaced[0]}` });
  postMessage(e.data.quiet ? { quiet: true } : sentLayout(h.sent, laid));
  h.sent = laid;
  if (e.data.quiet) return;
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
