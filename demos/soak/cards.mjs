// The soak's cards stage (docs/fast-page.md, T7): cards opened and closed
// as Max opens them, by a click on a node (or a link, for one off screen),
// and closed by Escape, and what they leave behind. Black-box: what
// DevTools reads of the tab.
//
//   cards-heap-left        the JS heap after GC once `n` cards were opened
//                          and closed, less the same before them (2 MB);
//                          two cards opened and closed first, so code the
//                          page loads once (a language's highlighting, the
//                          blob's layer) is in both
//   cards-nodes-left       the DOM nodes, counted the same way (reported:
//                          the same 0 the heap's 2 MB holds)
//   cards-painter-idle     painter's workers alive 5 s after the last
//                          card closed, with no painting asked for (0)
//   cards-words-landed     the cards whose first words were drawn only once
//                          the card had landed, of all opened (half: they
//                          are drawn as it flies, as soon as it is built and
//                          they are read, and a busy box is slower at both)
//   cards-flight-moves     times the page itself moved a card in flight (0:
//                          its motion is the browser's own, so drawing the
//                          words doesn't hold it up)
//   cards-flight-lines     the most of the map's lines written in one frame
//                          of a flight, as path text, of all the map's (20%:
//                          a flight writes the runs it cuts through once and
//                          the lines it bends each frame, 3% at the most and
//                          under 1% in most, never the whole map's. A frame's
//                          share, so the screen's frame rate doesn't move it)
//   cards-cut-broken       flights cut short 50 ms in by another click
//                          (`cutShort`) that left anything but what was
//                          asked for last: one whole card, or none (0)
//   cards-cut-jumps        the times such a cut moved the card (0)
//   cards-open-ms          from the click to the card's log drawn, p95
//                          (reported; the V3 input budget, 100 ms, is a
//                          time, so the long run's)
import { quantile, wait } from "../app-perf/chromium.mjs";

const MB = 2 ** 20;

async function evaluate(S, expression) {
  const r = await S("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}
async function until(S, expression, s) {
  for (const end = Date.now() + s * 1000; !(await evaluate(S, expression));) {
    if (Date.now() > end) throw new Error(`waited ${s} s for ${expression}`);
    await wait(50);
  }
}

// The workers the tab runs, by DevTools session: the browser says when each
// starts and ends.
export async function workers(browser, S, s) {
  const live = new Map();
  browser.listeners.add((m) => {
    if (m.sessionId !== s) return;
    if (m.method === "Target.attachedToTarget" && m.params.targetInfo.type === "worker") live.set(m.params.sessionId, m.params.targetInfo.url);
    if (m.method === "Target.detachedFromTarget") live.delete(m.params.sessionId);
  });
  await S("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: false, flatten: true });
  return live;
}

async function heap(S) {
  await S("HeapProfiler.collectGarbage");
  await S("HeapProfiler.collectGarbage");
  const m = Object.fromEntries((await S("Performance.getMetrics")).metrics.map((x) => [x.name, x.value]));
  return { heap: m.JSHeapUsedSize, nodes: m.Nodes };
}

const OPEN = "!document.querySelector('#panel').hidden && !!document.querySelector('#panel .log .chunk, #panel .log .tail > *')";
const CLOSED = "document.querySelector('#panel').hidden";

// Escape, and the wait until the card has closed; what the tab says of itself
// if it doesn't. A hover's tip, where the mouse rests on a node, takes an
// Escape for itself, and can show at any moment, so a card still open after 2 s
// gets a second one.
const escape = async (S) => {
  for (const type of ["keyDown", "keyUp"]) await S("Input.dispatchKeyEvent", { type, key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
};
export const close = async (S) => {
  await escape(S);
  await until(S, CLOSED, 2).catch(() => escape(S));
  await until(S, CLOSED, 30).catch(async (e) => {
    throw new Error(`${e.message}: ${await evaluate(S, "JSON.stringify({ hash: location.hash, state: history.state, visibility: document.visibilityState, focus: document.activeElement?.tagName + '.' + document.activeElement?.className, log: document.querySelector('#panel .log').childElementCount })")}`);
  });
};

// Counts, in the page, what is written while a card flies: from the frame
// the browser starts moving it to the one it stops.
const WATCH = `window.flights ??= (() => {
  const panel = document.querySelector("#panel"), log = panel.querySelector(".log"), sum = { flights: 0, inFlight: 0, landed: 0, moves: 0, frames: 0, lines: 0, most: 0 };
  const flying = () => panel.getAnimations().find((a) => a.playState === "running");
  let last = null, frame = null, lines = 0, chat = null;
  new MutationObserver((records) => {
    if (!records.some((m) => [...m.addedNodes].some((e) => e.classList?.contains("chunk"))) || chat === location.hash) return;
    chat = location.hash;
    if (flying()) sum.inFlight++; else sum.landed++;
  }).observe(log, { childList: true });
  new MutationObserver(() => { if (panel.hidden) chat = null; }).observe(panel, { attributes: true, attributeFilter: ["hidden"] });
  new MutationObserver((records) => {
    const now = flying();
    if (!now) return;
    if (now !== last) { last = now; frame = null; sum.flights++; }
    if (frame !== document.timeline.currentTime) { frame = document.timeline.currentTime; lines = 0; sum.frames++; }
    for (const m of records) {
      if (m.attributeName === "d") { const kB = m.target.getAttribute("d").length / 1000; lines += kB; sum.lines += kB; }
      else if (m.target === panel && m.oldValue !== null && /transform: ([^;]*)/.exec(m.oldValue)?.[1] !== panel.style.transform) sum.moves++;
    }
    sum.most = Math.max(sum.most, lines);
  }).observe(document.querySelector("#map"), { subtree: true, attributes: true, attributeFilter: ["d", "style"], attributeOldValue: true });
  return sum;
})()`;

// Flights cut short, as he goes on before a card has landed: each a run of
// clicks 50 ms apart, from no card open, and the chat whose card must be all
// that is left, whole, or none. `GONE` is a chat the brain doesn't have:
// asked for, it leaves the open card as it is.
const GONE = `${"f".repeat(16)}.1.1`, SHUT = null;
const CUTS = [
  [["X", "Y", "X"], "X"],
  [["X", "Y"], "Y"],
  [["X", SHUT], SHUT],
  [["X", SHUT, "X"], "X"],
  [["X", 1000, SHUT, "Y"], "Y"],
  [["X", 1000, "Y", "X"], "X"],
  [["X", GONE], "X"],
];
// In the page: the clicks made, and whether the card moved as one was: the
// flight it cuts leaves it where the browser had it, or a frame on.
const CLICKS = `window.clicks ??= async (steps) => {
  const panel = document.querySelector("#panel"), at = () => panel.getBoundingClientRect().width;
  let jumps = 0;
  for (const s of steps) {
    if (typeof s === "number") { await new Promise((r) => setTimeout(r, s)); continue; }
    const flying = panel.getAnimations().find((a) => a.playState === "running"), was = at();
    if (s === null) dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    else (document.querySelector('#nodes .node[href="#' + s + '"]') ?? { click: () => { location.hash = s; } }).click();
    const is = at(), cut = flying && flying.playState !== "running" && !panel.hidden;
    // It was growing, or shrinking, and is now no further back than it was.
    const [from, to] = cut ? flying.effect.getKeyframes().filter((k) => k.transform).map((k) => +/scale\\(([^)]*)/.exec(k.transform)[1]).filter((_, i, l) => i === 0 || i === l.length - 1) : [0, 0];
    if (cut && (to > from ? is < was - 1 : is > was + 1)) jumps++;
    await new Promise((r) => setTimeout(r, 50));
  }
  return jumps;
}`;
const SHOWN = `(() => {
  const panel = document.querySelector("#panel");
  if (panel.hidden) return { chat: null, whole: true };
  const box = panel.querySelector(".compose"), r = panel.getBoundingClientRect();
  const lacks = Object.entries({ still: !panel.getAnimations().some((a) => a.playState === "running"), size: Math.abs(r.width / panel.offsetWidth - 1) < .001 && r.top >= 0 && r.bottom <= innerHeight,
    head: !!panel.querySelector(":scope > .bar"), "reply box": getComputedStyle(box).visibility === "visible" && !!box.querySelector("textarea, .finished"), words: !!panel.querySelector(".log .chunk, .log .tail > *") }).filter(([, has]) => !has).map(([k]) => k);
  return { chat: box.dataset.key, whole: !lacks.length, lacks };
})()`;
async function cutShort(S, [X, Y], budget) {
  await evaluate(S, `${CLICKS}, 1`);
  let jumps = 0;
  const broken = [];
  for (let round = 0; round < 3; round++) for (const [steps, last] of CUTS) {
    const name = (s) => (s === "X" ? X : s === "Y" ? Y : s);
    jumps += await evaluate(S, `clicks(${JSON.stringify(steps.map(name))})`);
    let at;
    for (const end = Date.now() + 5000; ; await wait(100)) {
      at = await evaluate(S, SHOWN);
      if ((at.whole && at.chat === name(last)) || Date.now() > end) break;
    }
    if (!at.whole || at.chat !== name(last)) broken.push(`${steps.map((s) => s ?? "close").join(", ")}: ${JSON.stringify(at)}`);
    if (at.chat !== null) await close(S);
    await wait(400);
  }
  for (const b of broken) console.log(`  a cut flight left ${b}`);
  budget("cards-cut-broken", broken.length, "runs", 0);
  budget("cards-cut-jumps", jumps, "cuts", 0);
}

// Opens and closes `n` cards, the chats `ids` in turn, every fifth by way
// of another opened from it, and reports. A
// chat whose node is on screen opens by a click on it; one whose node is
// not (off screen, or too small to hit at the zoom the map is at) by its
// link, as the find and a notification open it.
export async function cards(S, live, ids, n, budget) {
  // From the map: a card left open (a reload on one) closes first.
  if (!(await evaluate(S, CLOSED))) await close(S);
  const click = async (id, next) => {
    const at = await evaluate(S, `(() => { const r = document.querySelector('#nodes .node[href="#${id}"]')?.getBoundingClientRect(); return r && r.width > 4 && r.height > 4 && r.left > 0 && r.top > 0 && r.right < innerWidth && r.bottom < innerHeight ? [r.left + r.width / 2, r.top + r.height / 2] : null; })()`);
    const mouse = (type) => S("Input.dispatchMouseEvent", { type, x: at[0], y: at[1], button: "left", buttons: type === "mousePressed" ? 1 : 0, clickCount: 1 });
    const t0 = performance.now();
    if (at) { await mouse("mousePressed"); await mouse("mouseReleased"); }
    else await evaluate(S, `location.hash = "#${id}"`);
    await until(S, OPEN, 30);
    const ms = performance.now() - t0;
    await wait(500);
    if (next) { await evaluate(S, `location.hash = "#${next}"`); await wait(1000); }
    await close(S);
    await wait(400);
    return ms;
  };
  for (let i = 0; i < 2; i++) await click(ids[i % ids.length]);
  await wait(2000);
  await evaluate(S, WATCH);
  const before = await heap(S);
  const times = [];
  for (let i = 0; i < n; i++) times.push(await click(ids[i % ids.length], i % 5 === 4 ? ids[(i + 1) % ids.length] : null));
  const flown = await evaluate(S, "flights");
  const whole = await evaluate(S, "[...document.querySelectorAll('#map path')].reduce((n, p) => n + (p.getAttribute('d')?.length ?? 0), 0) / 1000");
  console.log(`  ${flown.flights} flights of ${(flown.frames / flown.flights).toFixed(0)} frames that wrote, ${(flown.lines / flown.flights).toFixed(0)} kB of lines each, at most ${flown.most.toFixed(1)} kB in a frame; the whole map's lines are ${whole.toFixed(1)} kB`);
  await wait(5000);
  const after = await heap(S);
  const painters = [...live.values()].filter((u) => u.endsWith("/paint-worker.js")).length;
  console.log(`  ${n} cards: heap ${(before.heap / MB).toFixed(1)} → ${(after.heap / MB).toFixed(1)} MB, DOM nodes ${before.nodes} → ${after.nodes}, workers alive: ${[...live.values()].map((u) => u.split("/").pop()).join(", ") || "none"}`);
  budget("cards-heap-left", +((after.heap - before.heap) / MB).toFixed(2), "MB", 2);
  budget("cards-nodes-left", after.nodes - before.nodes, "nodes");
  budget("cards-painter-idle", painters, "workers", 0);
  if (flown.flights < n) throw new Error(`${n} cards opened and closed, and only ${flown.flights} flights seen: this no longer counts what a flight writes`);
  budget("cards-words-landed", flown.landed, "cards", Math.floor((flown.landed + flown.inFlight) / 2));
  budget("cards-flight-moves", flown.moves, "writes", 0);
  budget("cards-flight-lines", Math.round((100 * flown.most) / whole), "percent", 20);
  budget("cards-open-ms", Math.round(quantile(times, 0.95)), "ms");
  await cutShort(S, ids, budget);
}
