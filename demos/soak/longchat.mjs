// The soak's long chat (docs/fast-page.md, V5 and T11), and its stage:
// the chat opened and scrolled through. Black-box: the chat is built
// through `drive.mjs` on the scripted model, and the page is read through
// DevTools, never through its own variables.
//
// The chat has the shape a page reads of a long working chat of Max's: one
// compaction early, then `turns` runs of `calls` tool calls (a line of
// prose and a `read` of a file in its directory, mostly 0.2-3 kB, one in 32
// 20-60 kB), said as three of his messages, each ending in a reply: a long
// one over 64 kB, a longer one, then a short one. The page cuts its pages
// at each of the agent's requests, not at his messages, so three messages
// read as many turns do, and each costs one wait for the chat to settle.
// About 2 × `calls` entries a turn: the defaults make about 1150 entries,
// about 26 pages (the stage needs 20), and over a megabyte of context
// since the compaction, as served: as long as the stage's budgets need, and
// no longer, since the scripted model's work grows with the square of a
// context's length.
import fs from "node:fs";
import path from "node:path";
import { wait } from "../app-perf/chromium.mjs";

const MB = 2 ** 20;

// Files of the sizes the reads return, in `dir`, as lines of text.
function files(dir) {
  fs.mkdirSync(dir, { recursive: true });
  const sizes = [];
  for (let i = 0; i < 64; i++) sizes.push(i % 32 === 31 ? 20000 + ((i * 7919) % 40000) : 200 + ((i * 3571) % 2800));
  sizes.forEach((size, i) => {
    let text = "";
    for (let n = 0; text.length < size; n++) text += `Line ${n} of file ${i}: some words a tool printed, of the kind a build or a grep prints.\n`;
    fs.writeFileSync(path.join(dir, `f${i}.txt`), text.slice(0, size));
  });
  return sizes.length;
}

// Turn `k` as lines of the scripted model's script: `calls` tool calls,
// each said with a line of prose.
function steps(k, calls, count) {
  const lines = [];
  for (let c = 0; c < calls; c++) {
    const f = (k * calls + c) % count;
    lines.push(`text "Turn ${k}, step ${c}: reading f${f}.txt to see what it says about the problem at hand." tool read ${JSON.stringify({ path: `f${f}.txt`, summary: `Read f${f}` })}`);
  }
  return lines;
}

// Builds the long chat on the brain `drive` drives (soak.mjs's `drive`:
// drive.mjs's arguments, its stdout back), working in `dir`, and returns
// its id. Each message is settled before the next is said.
export async function longChat(drive, dir, { turns = 24, calls = 24 } = {}) {
  const count = files(dir);
  const compact = `tool compact_and_report ${JSON.stringify({ carry: "The first turn read a few files.", report: "Compacted.", summary: "Compact" })}`;
  const id = await drive("chat", "chat", dir, `Turn 0.\n${steps(0, 3, count).join("\n")}\n${compact}`);
  await drive("settle", id, "--timeout", "300");
  const ends = ["long 2000", "long 3000", "say Done: the files say what they say."];
  for (let m = 0; m < ends.length; m++) {
    const lines = [];
    for (let k = 1 + Math.round((m * turns) / 3); k <= Math.round(((m + 1) * turns) / 3); k++) lines.push(...steps(k, calls, count));
    await drive("say", id, `Part ${m + 1}.\n${lines.join("\n")}\n${ends[m]}`);
    await drive("settle", id, "--timeout", "600");
  }
  return id;
}

async function evaluate(S, expression) {
  const r = await S("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}
async function until(S, expression, s) {
  for (const end = Date.now() + s * 1000; !(await evaluate(S, expression));) {
    if (Date.now() > end) throw new Error(`waited ${s} s for ${expression}`);
    await wait(20);
  }
}
async function heap(S) {
  await S("HeapProfiler.collectGarbage");
  await S("HeapProfiler.collectGarbage");
  const m = Object.fromEntries((await S("Performance.getMetrics")).metrics.map((x) => [x.name, x.value]));
  return m.JSHeapUsedSize;
}

const OPEN = "!document.querySelector('#panel').hidden && !!document.querySelector('#panel .log .chunk, #panel .log .tail > *')";
const CLOSED = "document.querySelector('#panel').hidden";

// The bytes the tab fetches from `/context/`, as the browser counts them on
// the wire, from when `start` is called. Needs Network.enable on `S`.
export function contextBytes(browser, s) {
  let bytes = 0, requests = 0;
  const urls = new Map();
  browser.listeners.add((m) => {
    if (m.sessionId !== s) return;
    if (m.method === "Network.requestWillBeSent" && m.params.request.url.includes("/context/")) urls.set(m.params.requestId, m.params.request.url);
    if (m.method === "Network.loadingFinished" && urls.has(m.params.requestId)) { bytes += m.params.encodedDataLength; requests++; urls.delete(m.params.requestId); }
  });
  return { start: () => { bytes = 0; requests = 0; }, read: () => ({ bytes, requests, pending: urls.size }) };
}

// Opens chat `id` as Max does: a click on its node when on screen, else its
// link. Resolves with the ms from the click to its log drawn.
export async function openCard(S, id) {
  const at = await evaluate(S, `(() => { const r = document.querySelector('#nodes .node[href="#${id}"]')?.getBoundingClientRect(); return r && r.width > 4 && r.height > 4 && r.left > 0 && r.top > 0 && r.right < innerWidth && r.bottom < innerHeight ? [r.left + r.width / 2, r.top + r.height / 2] : null; })()`);
  const mouse = (type) => S("Input.dispatchMouseEvent", { type, x: at[0], y: at[1], button: "left", buttons: type === "mousePressed" ? 1 : 0, clickCount: 1 });
  const t0 = performance.now();
  if (at) { await mouse("mousePressed"); await mouse("mouseReleased"); }
  else await evaluate(S, `location.hash = "#${id}"`);
  await until(S, OPEN, 60);
  return performance.now() - t0;
}
export async function closeCard(S) {
  for (const type of ["keyDown", "keyUp"]) await S("Input.dispatchKeyEvent", { type, key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await until(S, CLOSED, 30);
}

// The stage: the long chat opened from the map, scrolled up 1.8 screens at
// a time (pages within two are read) to its top, about 26 pages, with
// focus and a selection put on a page a few screens up, then scrolled back
// to its end. Each step waits until the page has read what is near.
//   chat-open-bytes    the `/context/` bytes opening it, until none is in
//                      flight for a second (200 KB, V5)
//   chat-page-shift    the most the entry at the view's top moved while
//                      pages were added and dropped after a scroll (1 px,
//                      V5); one that left the view's top blank, or left
//                      the document, is Infinity
//   chat-kept-lost     the focus and the selection put on that page, lost
//                      once scrolled back (0)
//   chat-reads-up      the reads scrolling up to the top (reported; at
//                      least 20, or the chat is too short to test)
//   chat-pages-read    the reads scrolling up and back (reported)
//   chat-entries-most  the most entries drawn at once: what the window
//                      keeps, whatever the chat's length (300, about seven
//                      pages)
//   chat-heap-scrolled the JS heap after GC back at the end, less the same
//                      once opened (reported; V5's long run's is 10 MB)
//   chat-show-all      then, at the last read of the one file over the
//                      face's 32 KB cut (`Read f63`), what is wrong once
//                      its round and its call are opened and its hole's
//                      Show all is clicked (0): no hole drawn as the
//                      page's own element, or with no button to click; the
//                      hole's mark in the text; the entry still holding a
//                      hole, or grown by less than the hole said it lacked
//   details-built-closed the DOM nodes of what a row or an agent's part
//                      shows once opened (a tool's input and result, an
//                      agent's words), with none of them opened, once
//                      the chat is opened (0: built when opened, T18)
export async function screenful(S, net, id, budget) {
  if (!(await evaluate(S, CLOSED))) await closeCard(S);
  await wait(1000);
  net.start();
  await openCard(S, id);
  await quiet(net, 1000);
  budget("chat-open-bytes", net.read().bytes, "bytes", 200_000);
  budget("details-built-closed", await evaluate(S, `[...document.querySelectorAll('#panel .log .row:not(.expanded) > .detail, #panel .log .member:not(.open) > .prose')]
    .reduce((n, d) => n + d.querySelectorAll('*').length + d.childNodes.length, 0)`), "nodes", 0);
  const opened = await heap(S);
  await evaluate(S, `(() => {
    const sc = document.querySelector('#panel .scroll');
    // The entry at the view's top, a little below its edge (the first
    // point that lands on one), and where it is.
    window.__eye = () => {
      const box = sc.getBoundingClientRect();
      for (const dy of [2, 8, 16, 32, 64]) {
        const e = document.elementFromPoint(box.left + box.width / 2, box.top + dy)?.closest('.chunk');
        if (e) return e;
      }
      return null;
    };
    window.__step = (up) => {
      sc.scrollTop += (up ? -1.8 : 1.8) * sc.clientHeight;
      window.__at = window.__eye();
      return window.__at?.getBoundingClientRect().top ?? null;
    };
  })()`);
  const entries = "document.querySelectorAll('#panel .log .chunk').length";
  const top = "document.querySelector('#panel .scroll').scrollTop";
  const atEnd = "(() => { const sc = document.querySelector('#panel .scroll'); return sc.scrollTop + sc.clientHeight >= sc.scrollHeight - 1; })()";
  let shift = 0, most = await evaluate(S, entries), reads = 0;
  const step = async (up) => {
    const [before, under] = await evaluate(S, `[__step(${up}), __at ? null : document.elementFromPoint(...(({ left, width, top }) => [left + width / 2, top + 2])(document.querySelector('#panel .scroll').getBoundingClientRect()))?.className]`);
    net.start();
    await settled(S, net);
    reads += net.read().requests;
    const [after, drawn] = await evaluate(S, `new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r([__at?.isConnected ? __at.getBoundingClientRect().top : null, ${entries}]))))`);
    if (before === null) console.log(`  chat-page-shift: scrolled ${up ? "up" : "down"}, the view's top was no entry but ${under ? `.${under}` : "nothing"}`);
    else if (after === null) console.log(`  chat-page-shift: scrolled ${up ? "up" : "down"}, the entry at the view's top left the document`);
    shift = Math.max(shift, before === null || after === null ? Infinity : Math.abs(after - before));
    most = Math.max(most, drawn);
  };
  for (let i = 0; i < 6; i++) await step(true);
  // Focus on a control and a selection over text in the first entry at or
  // below the view's top with both.
  const put = await evaluate(S, `(() => {
    const top = __eye().getBoundingClientRect().top;
    for (const e of document.querySelectorAll('#panel .log .chunk')) {
      const control = e.querySelector('button'), text = [...e.querySelectorAll('p, pre')].find((p) => p.textContent.trim());
      if (e.getBoundingClientRect().top < top || !control || !text) continue;
      control.focus({ preventScroll: true });
      const r = document.createRange();
      r.selectNodeContents(text);
      getSelection().removeAllRanges();
      getSelection().addRange(r);
      window.__kept = { control, text: getSelection().toString() };
      return document.activeElement === control && window.__kept.text.length > 0;
    }
    return false;
  })()`);
  if (!put) throw new Error("no control or text to put focus and a selection on");
  for (let i = 0; !(await evaluate(S, `${top} === 0`)); i++) {
    if (i > 4000) throw new Error("scrolled up 4000 screens without reaching the top");
    await step(true);
  }
  // Pages wholly four screens away drop, so 20 reads up has dropped many.
  if (reads < 20) throw new Error(`scrolled to the top after ${reads} reads: the chat is too short to show pages dropping`);
  const up = reads;
  for (let i = 0; !(await evaluate(S, atEnd)); i++) {
    if (i > 4000) throw new Error("scrolled down 4000 screens without reaching the end");
    await step(false);
  }
  const lost = await evaluate(S, "(document.activeElement === __kept.control && __kept.control.isConnected ? 0 : 1) + (getSelection().toString() === __kept.text ? 0 : 1)");
  const back = await heap(S);
  budget("chat-page-shift", shift === Infinity ? shift : +shift.toFixed(2), "px", 1);
  budget("chat-kept-lost", lost, "kept", 0);
  budget("chat-reads-up", up, "reads");
  budget("chat-pages-read", reads, "reads");
  budget("chat-entries-most", most, "entries", 300);
  budget("chat-heap-scrolled", +((back - opened) / MB).toFixed(2), "MB");
  budget("chat-show-all", await showAll(S, step), "wrong", 0);
  await evaluate(S, "delete window.__eye, delete window.__step, delete window.__at, delete window.__kept");
  await closeCard(S);
}
// The stage: one more turn on the long chat, open as Max watches it (two
// of its steps, then a reply), so its head moves at each request and each
// response, and the page reads what each move added. Each read's answer
// says what it visited in the brain's fold (`X-Visited`, face-web's
// `Visited`), read off DevTools:
//   head-move-calls     the most model calls one read visited to say who
//                       wrote the blocks it serves (8: those that sent
//                       them, T10)
//   head-move-versions  the most entries one read walked to find where
//                       what it serves has versions (0: the chat has none,
//                       so nothing to walk, T10)
//   head-move-chain     the most entries of its context one read walked
//                       back from its head (reported: a range is counted
//                       from the context's start)
//   head-move-reads     the reads the turn made (reported)
export async function headMoves(browser, s, S, id, drive, budget) {
  const seen = [];
  const on = (m) => {
    if (m.sessionId !== s || m.method !== "Network.responseReceived" || !/\/(context|versions)\//.test(m.params.response.url)) return;
    const header = Object.entries(m.params.response.headers).find(([k]) => k.toLowerCase() === "x-visited")?.[1] ?? "";
    seen.push(Object.fromEntries(header.split(", ").filter(Boolean).map((kv) => kv.split("=")).map(([k, v]) => [k, Number(v)])));
  };
  browser.listeners.add(on);
  try {
    await openCard(S, id);
    await wait(1000);
    seen.length = 0;
    await drive("say", id, `One more.\n${steps(1, 2, 64).join("\n")}\nsay Done again.`);
    await drive("settle", id, "--timeout", "300");
    await wait(2000);
  } finally {
    browser.listeners.delete(on);
  }
  const most = (k) => Math.max(0, ...seen.map((v) => v[k] ?? Infinity));
  budget("head-move-calls", most("calls"), "calls", 8);
  budget("head-move-versions", most("versions"), "entries", 0);
  budget("head-move-chain", most("chain"), "entries");
  budget("head-move-reads", seen.length, "reads");
  await closeCard(S);
}
// What is wrong with the hole in the last read of `f63` drawn, after
// scrolling up with `step` until one is, once its Show all is clicked, its
// round of calls (unless it is one call) and its call opened first as Max
// opens them; each wrong thing is said. A row's result is built only once
// it is opened, so the row is found by its summary.
async function showAll(S, step) {
  const wrong = (why) => { console.log(`  chat-show-all: ${why}`); return 1; };
  const find = `(() => { window.__row = [...document.querySelectorAll('#panel .log .chunk .row')].findLast((r) => r.querySelector(':scope > .line > .sum')?.textContent === 'Read f63');
    return __row ? __row.closest('.chunk').dataset.entry : null; })()`;
  let entry = await evaluate(S, find);
  for (let i = 0; !entry && i < 40; i++) { await step(true); entry = await evaluate(S, find); }
  if (!entry) return wrong("no read of f63 drawn within 40 steps up");
  // A click on what `pick` (of the row, or its hole) names, once scrolled
  // into view, unless `done` already holds; the element over it if that
  // is not what it names.
  const click = async (pick, done) => {
    if (await evaluate(S, `(() => { const r = __row, h = window.__hole; return ${done}; })()`)) return null;
    const at = await evaluate(S, `new Promise((ok) => { const n = (() => { const r = __row, h = window.__hole; return ${pick}; })(); n.scrollIntoView({ block: 'center' });
      requestAnimationFrame(() => requestAnimationFrame(() => { const b = n.getBoundingClientRect(), x = b.left + Math.min(b.width / 2, 20), y = b.top + b.height / 2;
        const top = document.elementFromPoint(x, y); ok(n.contains(top) ? [x, y] : top?.outerHTML.slice(0, 200) ?? 'nothing'); })); })`);
    if (typeof at === "string") return at;
    for (const type of ["mousePressed", "mouseReleased"]) await S("Input.dispatchMouseEvent", { type, x: at[0], y: at[1], button: "left", buttons: type === "mousePressed" ? 1 : 0, clickCount: 1 });
    return null;
  };
  for (const [what, pick, done] of [
    ["its round of calls", "r.closest('.fold').querySelector(':scope > .line')", "!r.closest('.fold.folded:not(.one)')"],
    ["its call", "r.querySelector(':scope > .line')", "r.classList.contains('expanded')"],
  ]) {
    const on = await click(pick, done);
    if (on) return wrong(`${what} is under ${on}`);
  }
  const chunk = `document.querySelector('#panel .log .chunk[data-entry="${entry}"]')`;
  const h = await evaluate(S, `(() => { window.__hole = __row.querySelector('.hole'); if (!__hole) return null;
    const c = ${chunk}, m = /([\\d.]+) (B|KB|MB) not shown/.exec(__hole.textContent);
    return { length: c.textContent.length, button: !!__hole.querySelector('button'),
      lacks: m ? Math.round(+m[1] * { B: 1, KB: 1024, MB: 1024 ** 2 }[m[2]]) : 0, marked: /[\\uE000-\\uF8FF]/u.test(c.textContent) }; })()`);
  if (!h) return wrong("no hole drawn as its own element in the opened read of f63");
  if (!h.button) return wrong("a hole with no button");
  const on = await click("h.querySelector('button')", "false");
  if (on) return wrong(`Show all is under ${on}`);
  await until(S, `!${chunk}?.querySelector('.hole')`, 30);
  const grown = await evaluate(S, `(delete window.__hole, delete window.__row, ${chunk}.textContent.length)`) - h.length;
  // Bytes of `read`'s lines are characters here: the files are ASCII.
  return (h.marked ? wrong("the hole's mark is in the entry's text") : 0)
    + (grown < h.lacks * 0.95 ? wrong(`the entry grew ${grown} characters, where the hole lacked ${h.lacks} bytes`) : 0);
}
// Until no `/context/` read has been in flight for `ms`.
async function quiet(net, ms) {
  for (let still = 0; still < ms;) { await wait(50); still = net.read().pending ? 0 : still + 50; }
}
// Until no read is in flight and no gap is within 1.95 screens of the view
// (the page reads every gap within 2, and a step moves 1.8), as a reader
// pausing on each screen would find it; on a loaded machine the page may
// start a read only after a quiet spell, so quiet alone would let the steps
// outrun it and land the view's top on a gap.
async function settled(S, net) {
  const near = `(() => { const v = document.querySelector('#panel .scroll').getBoundingClientRect();
    return [...document.querySelectorAll('#panel .log .gap')].some((g) => { const r = g.getBoundingClientRect();
      return Math.max(0, r.top - v.bottom, v.top - r.bottom) < 1.95 * v.height; }); })()`;
  for (const t0 = Date.now(); ;) {
    await quiet(net, 100);
    if (!(await evaluate(S, near))) return;
    if (Date.now() - t0 > 20_000) throw new Error("a gap near the view stayed unread for 20 s");
  }
}
