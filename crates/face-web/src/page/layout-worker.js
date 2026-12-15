// ─── A worker that lays out projects off the page's thread ────────────────
// Each message is a project's layout input as JSON (map.js's `sig`), and
// each answer, in the order they came, is that project laid out and its
// lines drawn (layout.js's `project`).
import { project } from "./layout.js";

onmessage = (e) => postMessage(project(JSON.parse(e.data)));
