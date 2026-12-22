// The painter: themes' programs painted off the page's thread, in one module worker (paint-worker.js),
// so opening or resizing a chat never waits on a painting. paint(job) asks for one picture:
//   job = { theme, who, w, h, dpr, column, derive }
// theme a theme's name; who the identity it is painted for ({ slot, seed, root, line }, as `Identity`
// in crates/core/src/design.rs); w by h CSS px at dpr device px each; column the text's column
// ({ x, w }, CSS px) on a window, or null for a picture with no window; derive what to read from its
// pixels ("veil": theme.js veilFacts), or null. It resolves to { blob, derived, painted, script, ms }:
// the picture as a PNG, what was derived, whether it was painted now (false: kept from before), and
// for one painted now, its script's time and its time settled, in ms. It rejects when the painting
// fails, the worker does, or it isn't done in DEADLINE ms, which ends the worker, and the next job
// starts a new one. The worker has one job at a time. A picture is wanted for the window Max is on, so
// one job waits behind it, the latest: a job it takes the place of resolves to null, never painted.
// DEADLINE only frees a worker that will never answer, so it is far past any painting on a busy
// machine. A worker holds its own heap and its canvases, so it ends once no job has waited for IDLE ms:
// long enough that a card opening, resizing or flying paints on one worker, short enough that the
// map, which paints nothing, runs none.
//
// A browser without module workers, or without an OffscreenCanvas that draws in 2D, paints nothing:
// `paints` is false, said once on the console, and its windows stand on their themes' plain paper.
export const paints = canPaint();

let worker = null, idle = null, inHand = null, waiting = null;
const IDLE = 2000, DEADLINE = 30000;

export function paint(job) {
  if (!paints) return Promise.reject(new Error("this browser can't paint grounds: no module workers, or no OffscreenCanvas"));
  return new Promise((ok, no) => {
    waiting?.ok(null);
    waiting = { job, ok, no };
    if (!inHand) next();
  });
}
// The worker on to the job that waits, or, with none for IDLE ms, ended.
function next() {
  clearTimeout(idle);
  inHand = waiting;
  waiting = null;
  if (!inHand) { if (worker) idle = setTimeout(end, IDLE); return; }
  worker ??= start();
  inHand.late = setTimeout(() => die(`the painting wasn't done in ${DEADLINE / 1000} s`), DEADLINE);
  worker.postMessage(inHand.job);
}
function end() { worker.terminate(); worker = null; }
// The job in hand done with, as `answer` tells it, and the next begun.
function done(answer) {
  const was = inHand;
  clearTimeout(was?.late);
  if (was) answer(was);
  next();
}
function die(why) {
  end();
  done((job) => job.no(new Error(why)));
}

function start() {
  const w = new Worker(new URL("./paint-worker.js", import.meta.url), { type: "module" });
  // One already ended has nothing more to say.
  const on = (type, f) => w.addEventListener(type, (e) => { if (w === worker) f(e); });
  on("message", ({ data: { error, ...picture } }) => done((job) => error ? job.no(new Error(error)) : job.ok(picture)));
  on("error", (e) => die(e.message || "the painter's worker failed to load, or stopped"));
  on("messageerror", () => die("a painting came back from the painter's worker unreadable"));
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
