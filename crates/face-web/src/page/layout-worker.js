// ─── A worker that lays out projects off the page's thread ────────────────
// Each message is a project's root and its layout input as JSON (map.js's
// `id` and `sig`), and
// each answer, in the order they came, is that project laid out and its
// lines drawn (layout.js's `project`). Each layout is kept on the device
// (kept.js) for the next open; the first store failure is said as
// `{unkept: why}`, and dots the layout had to misplace as `{misplaced}`,
// each out of that order.
import { project } from "./layout.js";
import { keepLayout } from "./kept.js";

let told = false;
onmessage = (e) => {
  const { id, sig } = e.data, laid = project(JSON.parse(sig));
  if (laid.misplaced.length) postMessage({ misplaced: `${laid.misplaced.length} dots, the first ${laid.misplaced[0]}` });
  postMessage(laid);
  keepLayout(id, sig, laid).catch((why) => { if (!told) postMessage({ unkept: String(why) }); told = true; });
};
