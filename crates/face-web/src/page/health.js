// ─── The tab's health ───────────────────────────────────────────────────────
// What this tab holds and what it cost, sampled as the page hides, as it is
// shown, and every 10 minutes while it is seen, and sent to the brain (POST
// /report?health=…), which keeps each in its log stamped with its clock:
// a tab that grew or slowed on Max's own machine can be looked up by when.
// Counts and the worst hitches are since the sample before.
//
// A hitch is what the browser calls a long animation frame: over 50 ms from
// the start of the work that led to a frame, or of work that led to none, to
// its end, while the tab is seen. `longFrames` counts them, and `worst` holds
// the five longest, each with where its `ms` went, a part left out when there
// was none of it:
//
//   ago       how many seconds before the sample it ended
//   scripts   the longest three of 5 ms or more: `at`, the file and function
//             the browser called, or how the function starts if it has no
//             name; `by`, what called it; `ms`; and `forced`,
//             the ms of it spent on style and layout the script made the
//             browser do there and then
//   stages    what ran inside them: code that can run long runs as a stage
//             (`staged`), listed when it took 5 ms
//   draw      the browser's own work on the frame once the scripts are done:
//             `style`, `layout`, and `paint` with the rest of it
//   rest      ms of neither: shorter scripts, the browser's own tasks
//             (collecting garbage, reading a message), or a wait for a frame
//   blocked   how long an input could have waited, past the first 50 ms:
//             none with a long `rest` is a wait, for the GPU or the screen
//   screen    ms more, from its end until the screen showed it: raster, GPU
//   input     the input that waited longest behind it: `on`, the event;
//             `waited`, ms until its handler ran; `ms`, until a frame
//             answered it
//
// Nothing here holds what the page shows: files, code and names of events
// alone. A browser without these measures (not Chromium) reports none.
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

let counts = {}, longFrames = 0, worst = [], inputs = [], lags = [], since = now();
export function count(what, n = 1) { counts[what] = (counts[what] ?? 0) + n; }
export function drawnAfter(arrived) { if (lags.length < 1024) lags.push(performance.now() - arrived); }

// The `n` with the most of `by`, most first.
const most = (list, n, by) => list.sort((a, b) => b[by] - a[by]).slice(0, n);
// `parts` in whole ms, without those that round to none.
/** @param {Record<string, number>} parts */
const whole = (parts) => {
  /** @type {Record<string, number>} */
  const out = {};
  for (const [k, v] of Object.entries(parts)) if (Math.round(v) > 0) out[k] = Math.round(v);
  return out;
};
const some = (name, parts) => (Object.keys(parts).length ? { [name]: parts } : {});

// How each function with no name that hitched starts, read once from its file
// (the browser has it cached): "tab.js 11623" → "() => this.apply(ws))".
const starts = new Map();
// Where a script is, as a sample says it: a file of the page's by name,
// anything else (an extension's) by the kind of address alone.
function place({ sourceURL, sourceFunctionName: name, sourceCharPosition: at }) {
  if (!sourceURL) return () => "unknown";
  const url = new URL(sourceURL, location.href);
  if (url.origin !== location.origin) return () => url.protocol;
  const file = url.pathname.split("/").pop() || "the document", key = `${file} ${at}`;
  if (name || !(at > 0)) return () => `${file} ${name}`.trim();
  if (!starts.has(key)) {
    starts.set(key, at);
    // Its place in the file still says where, if the file can't be read.
    fetch(url, { cache: "force-cache" }).then((r) => r.text()).then((code) => starts.set(key, code.slice(at, at + 60).replace(/\s+/g, " "))).catch(() => {});
  }
  return () => `${file} ${starts.get(key)}`;
}
// What called it: an event's target is its kind alone, since the browser
// adds its id or its address.
const caller = ({ invoker, invokerType }) => (invokerType.endsWith("-script") ? invokerType : (/^\w+/.exec(invoker)?.[0] ?? invokerType) + (/[.:]\w+$/.exec(invoker)?.[0] ?? ""));

// When the page was last hidden and shown: a frame waits while it is hidden,
// and nobody sees it.
let hiddenAt = document.hidden ? 0 : Infinity, shownAt = 0;
function hitched(e) {
  const end = e.startTime + e.duration, from = e.startTime < shownAt ? shownAt : e.startTime;
  if (end > hiddenAt || end - from < 50) return;
  longFrames++;
  if (worst.length === 5 && end - from <= worst[4].ms) return;
  const within = (a, b) => Math.max(0, Math.min(b, end) - Math.max(a, from));
  const ran = e.scripts.map((s) => ({ s, ms: within(s.startTime, s.startTime + s.duration) })), sum = (list) => list.reduce((n, x) => n + x.ms, 0);
  // The scripts that run as the frame is drawn (observers of size) are not
  // the browser's own drawing.
  const drawFrom = e.styleAndLayoutStart || end, draw = within(drawFrom, end) - sum(ran.filter(({ s }) => s.startTime >= drawFrom));
  /** @type {Record<string, number>} */
  const stages = {};
  for (const [stage, a, b] of spans) stages[stage] = (stages[stage] ?? 0) + within(a, b);
  const style = e.styleDuration ?? 0, layout = e.layoutDuration ?? 0;
  worst = most([...worst, {
    from, end, ms: end - from,
    scripts: most(ran, 3, "ms").map(({ s, ms }) => ({ at: place(s), by: caller(s), ...whole({ ms, forced: s.forcedStyleAndLayoutDuration }) })),
    parts: {
      ...some("stages", whole(stages)),
      ...some("draw", whole({ style, layout, paint: draw - style - layout })),
      ...whole({ blocked: e.blockingDuration, rest: end - from - sum(ran) - draw, screen: (e.presentationTime || end) - end }),
    },
  }], 5, "ms");
}
function waited(e) {
  inputs = most([...inputs, { on: e.name, from: e.startTime, waited: e.processingStart - e.startTime, ms: e.duration }], 8, "waited");
}
// `take` gets each entry of `type`, if this browser has them; the call it
// returns takes those not yet delivered.
/** @param {string} type @param {(e: any) => void} take */
function watch(type, take, how = {}) {
  if (!globalThis.PerformanceObserver?.supportedEntryTypes?.includes(type)) return () => {};
  const seen = new PerformanceObserver((list) => list.getEntries().forEach(take));
  seen.observe({ type, buffered: true, ...how });
  return () => seen.takeRecords().forEach(take);
}
const pending = [watch("long-animation-frame", hitched), watch("event", waited, { durationThreshold: 50 })];

// The hitches as a sample says them, at `at` (performance.now): an input
// waited behind the one it came in.
function hitches(at) {
  for (const take of pending) take();
  return worst.map(({ from, end, ms, scripts, parts }) => {
    const input = inputs.find((i) => i.waited >= 5 && i.from < end && i.from + i.waited > from);
    return { ms: Math.round(ms), ago: Math.round((at - end) / 1000), ...some("scripts", scripts.map((s) => ({ ...s, at: s.at() }))), ...parts, ...(input && { input: { on: input.on, ...whole({ waited: input.waited, ms: input.ms }) } }) };
  });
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
    worst: hitches(performance.now()), longFrames, drawn: { steps: ms.length, p50: at(0.5), p95: at(0.95), max: at(1) }, ...counts,
  };
  counts = {}; worst = []; inputs = []; longFrames = 0; lags = []; since = now();
  let tab = "unknown";
  try { tab = sessionStorage.getItem("replica") ?? tab; } catch { /* no storage: the tab has no id to give */ }
  // A beacon outlives a page that closes as it hides. A sample lost is
  // only a gap in the log, so nothing tries again.
  navigator.sendBeacon(`/report?${new URLSearchParams({ tab, health: JSON.stringify(s) })}`);
  every.set(document.hidden ? Infinity : now() + SAMPLE_MS);
}
const every = waker(() => sample("every 10 minutes"));
document.addEventListener("visibilitychange", () => {
  if (document.hidden) hiddenAt = performance.now(); else { shownAt = performance.now(); hiddenAt = Infinity; }
  sample(document.hidden ? "hidden" : "shown");
});
every.set(now() + SAMPLE_MS);
