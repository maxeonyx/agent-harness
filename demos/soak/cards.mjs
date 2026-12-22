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
//   cards-flight-entries   the log's entries drawn while a card flew, its
//                          motion the browser's own (0: a chat is drawn
//                          once its card has landed)
//   cards-flight-moves     times the page itself moved a card in flight (0)
//   cards-flight-lines     the most of the map's lines written in one
//                          flight, as path text (100 kB: a flight writes
//                          the runs it cuts through once and the lines it
//                          bends each frame, 8 kB on a busy box and 36 at
//                          CI's frame rate; this map's whole lines, some
//                          15 kB, on each of its frames would be over 200)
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
// if it doesn't. A hover's tip, where the mouse rests on a node, takes the
// first Escape for itself, so with one shown it is pressed again.
const TIP = "!document.querySelector('#tip').hidden";
const close = async (S) => {
  const presses = (await evaluate(S, TIP)) ? 2 : 1;
  for (let i = 0; i < presses; i++) for (const type of ["keyDown", "keyUp"]) await S("Input.dispatchKeyEvent", { type, key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await until(S, CLOSED, 30).catch(async (e) => {
    throw new Error(`${e.message}: ${await evaluate(S, "JSON.stringify({ hash: location.hash, state: history.state, visibility: document.visibilityState, focus: document.activeElement?.tagName + '.' + document.activeElement?.className, log: document.querySelector('#panel .log').childElementCount })")}`);
  });
};

// Counts, in the page, what is written while a card flies: from the frame
// the browser starts moving it to the one it stops.
const WATCH = `window.flights ??= (() => {
  const panel = document.querySelector("#panel"), sum = { flights: 0, entries: 0, moves: 0, lines: 0 };
  const flying = () => panel.getAnimations().find((a) => a.playState === "running");
  let last = null, lines = 0;
  new MutationObserver((records) => {
    const now = flying();
    if (!now) return;
    if (now !== last) { last = now; lines = 0; sum.flights++; }
    for (const m of records) {
      if (m.type === "childList") sum.entries += [...m.addedNodes].filter((e) => e.classList?.contains("chunk")).length;
      else if (m.attributeName === "d") lines += m.target.getAttribute("d").length / 1000;
      else if (m.target === panel && m.oldValue !== null && /transform: ([^;]*)/.exec(m.oldValue)?.[1] !== panel.style.transform) sum.moves++;
    }
    sum.lines = Math.max(sum.lines, lines);
  }).observe(document.querySelector("#map"), { subtree: true, childList: true, attributes: true, attributeFilter: ["d", "style"], attributeOldValue: true });
  return sum;
})()`;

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
  await wait(5000);
  const after = await heap(S);
  const painters = [...live.values()].filter((u) => u.endsWith("/paint-worker.js")).length;
  console.log(`  ${n} cards: heap ${(before.heap / MB).toFixed(1)} → ${(after.heap / MB).toFixed(1)} MB, DOM nodes ${before.nodes} → ${after.nodes}, workers alive: ${[...live.values()].map((u) => u.split("/").pop()).join(", ") || "none"}`);
  budget("cards-heap-left", +((after.heap - before.heap) / MB).toFixed(2), "MB", 2);
  budget("cards-nodes-left", after.nodes - before.nodes, "nodes");
  budget("cards-painter-idle", painters, "workers", 0);
  if (flown.flights < n) throw new Error(`${n} cards opened and closed, and only ${flown.flights} flights seen: this no longer counts what a flight writes`);
  budget("cards-flight-entries", flown.entries, "entries", 0);
  budget("cards-flight-moves", flown.moves, "writes", 0);
  budget("cards-flight-lines", Math.round(flown.lines), "kB", 100);
  budget("cards-open-ms", Math.round(quantile(times, 0.95)), "ms");
}
