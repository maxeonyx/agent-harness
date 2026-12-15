// ─── A worker that lays out projects off the page's thread ────────────────
// Each message is a project's layout input as JSON (map.js's `sig`), and
// each answer, in the order they came, is its layout (layout.js), with how
// far it reaches: across from `x0` to `x1`, and down to `y1`.
import { layOut } from "./layout.js";

onmessage = (e) => {
  const ns = JSON.parse(e.data), l = layOut(ns);
  l.x0 = Infinity; l.x1 = -Infinity; l.y1 = 0;
  for (const n of ns) { const q = l.at.get(n.id); l.x0 = Math.min(l.x0, q.x - n.lo); l.x1 = Math.max(l.x1, q.x + n.hi); l.y1 = Math.max(l.y1, q.y + n.along / 2); }
  postMessage(l);
};
