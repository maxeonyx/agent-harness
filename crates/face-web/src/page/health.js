// ─── The tab's health ───────────────────────────────────────────────────────
// What this tab holds and what it cost, sampled as the page hides, as it is
// shown, and every 10 minutes while it is seen, and sent to the brain (POST
// /report?health=…), which keeps each in its log stamped with its clock:
// a tab that grew or slowed on Max's own machine can be looked up by when.
// Counts and the worst tasks are since the sample before.
//
// Each task over 50 ms is reported with the stages it ran: code that can
// run long runs as a stage (`staged`), and a long task is put down to the
// stages that ran in it ("unstaged" when none did).
//
//   staged("laying out", () => …);     its value, timed as that stage
//   count("resyncs");                  one more of something the link did
//   drawnAfter(arrived);               a Step that arrived at `arrived`
//                                      (performance.now) is drawn
import { now, waker } from "./clock.js";
import { build } from "./kept.js";

const SAMPLE_MS = 10 * 60 * 1000;
// The stages that took 5 ms or more, the last few: [stage, start, end].
const spans = [];
export function staged(stage, run) {
  const t0 = performance.now();
  try {
    return run();
  } finally {
    const t1 = performance.now();
    if (t1 - t0 >= 5) { spans.push([stage, t0, t1]); if (spans.length > 32) spans.shift(); }
  }
}

// The stretch since `t0`, named, for a trace or a PerformanceObserver to see
// as it ends. The page keeps none: its timeline would hold every one.
export function measured(name, t0) {
  performance.measure(name, { start: t0 });
  performance.clearMeasures(name);
}

let counts = {}, worst = [], longTasks = 0, lags = [], since = now();
export function count(what, n = 1) { counts[what] = (counts[what] ?? 0) + n; }
export function drawnAfter(arrived) { if (lags.length < 1024) lags.push(performance.now() - arrived); }

try {
  new PerformanceObserver((list) => {
    for (const e of list.getEntries()) {
      const end = e.startTime + e.duration;
      const ran = spans.filter(([, a, b]) => b > e.startTime && a < end).sort((x, y) => (y[2] - y[1]) - (x[2] - x[1]));
      longTasks++;
      worst.push({ ms: Math.round(e.duration), stages: ran.length ? [...new Set(ran.map(([s]) => s))].join(", ") : "unstaged" });
      worst.sort((a, b) => b.ms - a.ms);
      worst.length = Math.min(worst.length, 5);
    }
  }).observe({ type: "longtask", buffered: true });
} catch {
  // A browser without long tasks (not Chromium) reports none.
}

// The wasm tab's memory, which tab.js says once it has one.
let wasmBytes = () => null;
export function measuresWasm(bytes) { wasmBytes = bytes; }

function sample(why) {
  const ms = lags.sort((a, b) => a - b), at = (p) => (ms.length ? Math.round(ms[Math.min(ms.length - 1, Math.floor(p * ms.length))]) : null);
  const s = {
    why, build, secs: Math.round((now() - since) / 1000),
    // The heap is Chromium's alone.
    heap: /** @type {any} */ (performance).memory?.usedJSHeapSize ?? null, wasm: wasmBytes(), dom: document.getElementsByTagName("*").length,
    longTasks, worst, drawn: { steps: ms.length, p50: at(0.5), p95: at(0.95), max: at(1) }, ...counts,
  };
  counts = {}; worst = []; longTasks = 0; lags = []; since = now();
  let tab = "unknown";
  try { tab = sessionStorage.getItem("replica") ?? tab; } catch { /* no storage: the tab has no id to give */ }
  // A beacon outlives a page that closes as it hides. A sample lost is
  // only a gap in the log, so nothing tries again.
  navigator.sendBeacon(`/report?${new URLSearchParams({ tab, health: JSON.stringify(s) })}`);
  every.set(document.hidden ? Infinity : now() + SAMPLE_MS);
}
const every = waker(() => sample("every 10 minutes"));
document.addEventListener("visibilitychange", () => sample(document.hidden ? "hidden" : "shown"));
every.set(now() + SAMPLE_MS);
