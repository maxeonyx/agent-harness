// The painter: themes' programs painted off the page's thread, in one module worker (paint-worker.js),
// so opening or resizing a chat never waits on a painting. paint(job) asks for one picture:
//   job = { theme, who, w, h, dpr, column, derive }
// theme a theme's name; who the identity it is painted for ({ slot, seed, root, line }, as `Identity`
// in crates/core/src/design.rs); w by h CSS px at dpr device px each; column the text's column
// ({ x, w }, CSS px) on a window, or null for a picture with no window; derive what to read from its
// pixels ("veil": theme.js veilFacts), or null. It resolves to { blob, derived, painted, script, ms }:
// the picture as a PNG, what was derived, whether it was painted now (false: kept from before), and
// for one painted now, its script's time and its time settled, in ms. It rejects when the painting
// fails, or the worker does, which takes every job still waiting with it; the next job starts a new
// worker. A worker holds its own heap and its canvases, so it ends once no job has waited for IDLE ms:
// long enough that a card opening, resizing or flying paints on one worker, short enough that the
// map, which paints nothing, runs none.
//
// A browser without module workers, or without an OffscreenCanvas that draws in 2D, paints nothing:
// `paints` is false, said once on the console, and its windows stand on their themes' plain paper.
export const paints = canPaint();

let worker = null, next = 0, idle = null;
const waiting = new Map(), IDLE = 2000;

export function paint(job) {
  if (!paints) return Promise.reject(new Error("this browser can't paint grounds: no module workers, or no OffscreenCanvas"));
  clearTimeout(idle);
  worker ??= start();
  const id = ++next, w = worker;
  return new Promise((ok, no) => {
    waiting.set(id, { ok, no, w });
    w.postMessage({ id, job });
  });
}

function start() {
  const w = new Worker(new URL("./paint-worker.js", import.meta.url), { type: "module" });
  w.addEventListener("message", ({ data: { id, error, ...done } }) => {
    const job = waiting.get(id);
    waiting.delete(id);
    if (error) job.no(new Error(error)); else job.ok(done);
    if (!waiting.size) idle = setTimeout(() => { if (!waiting.size && worker === w) { w.terminate(); worker = null; } }, IDLE);
  });
  const die = (why) => {
    for (const [id, job] of waiting) if (job.w === w) { waiting.delete(id); job.no(new Error(why)); }
    w.terminate();
    if (worker === w) worker = null;
  };
  w.addEventListener("error", (e) => die(e.message || "the painter's worker failed to load, or stopped"));
  w.addEventListener("messageerror", () => die("a painting came back from the painter's worker unreadable"));
  return w;
}

function canPaint() {
  // A browser that takes module workers reads `type` from the options; one that doesn't, never does.
  // The URL is no script, so no worker starts either way.
  let modules = false;
  try {
    new Worker("blob://", { get type() { modules = true; return "module"; } }).terminate();
  } catch {
    // Thrown for the URL, after the options were read.
  }
  const offscreen = typeof OffscreenCanvas === "function" && !!new OffscreenCanvas(1, 1).getContext("2d");
  if (modules && offscreen) return true;
  console.warn(`This browser has no ${modules ? "OffscreenCanvas that draws in 2D" : "module workers"}, which grounds are painted with: each chat window stands on its theme's plain paper.`);
  return false;
}
