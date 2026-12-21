// ─── A worker that lays out projects off the page's thread ────────────────
// Each message is a project's root and its layout input as JSON (map.js's
// `id` and `sig`), and
// each answer, in the order they came, is that project laid out and its
// lines drawn (layout.js's `project`). Each layout is kept on the device
// (kept.js) for the next open; the first store failure is said as
// `{unkept: why}`, and dots the layout had to misplace as `{toldMisplaced: why}`,
// each out of that order. Each project's Composer is kept between its
// layouts, so a change recomposes only what it touches, until a message
// `{keep: ids}` names the projects the map still shows, unanswered.
import { Composer, project } from "./layout.js";
import { keepLayout } from "./kept.js";

const composers = new Map();
let told = false;
onmessage = (e) => {
  if (e.data.keep) {
    const keep = new Set(e.data.keep);
    for (const id of composers.keys()) if (!keep.has(id)) composers.delete(id);
    return;
  }
  const { id, sig } = e.data;
  if (!composers.has(id)) composers.set(id, new Composer());
  const laid = project(JSON.parse(sig), composers.get(id));
  if (laid.misplaced.length) postMessage({ toldMisplaced: `${laid.misplaced.length} dots, the first ${laid.misplaced[0]}` });
  postMessage(laid);
  keepLayout(id, sig, laid).catch((why) => { if (!told) postMessage({ unkept: String(why) }); told = true; });
};
