// The soak's streaming stage (docs/fast-page.md, T18): a long reply of
// Markdown streamed into the open card, first with Max at its end, then
// with him scrolled up. Black-box: what DevTools reads of the tab (a
// MutationObserver it puts there) and what crosses the link.
//
//   stream-blocks-redrawn  the most of the reply's blocks (its top-level
//                          elements) taken out of the live text by one
//                          draw while it streams: only the last block, the
//                          one still being written, is drawn again (2; the
//                          reply is 60 blocks)
//   stream-nodes-per-piece the DOM nodes written into the live text,
//                          descendants counted, per streamed piece (a
//                          line): the last block and each finished block
//                          once (10; about 2)
//   stream-announce-extra  announcements (what is added to a live region)
//                          beyond one per block of the reply: it is
//                          announced per block, not per piece (0)
//   stream-unannounced     the reply's blocks not announced (0)
//   stream-away-redrawn    with Max scrolled up, more than a screen above
//                          the live end, the blocks taken out of the live
//                          text while a second reply streams (1: the block
//                          being written as he left goes once finished,
//                          and the next is drawn once he comes near)
//   stream-away-moved      how far the entry at the top of his view moved
//                          meanwhile (1 px)
//   stream-new-uncounted   how far the count of what is new, once that
//                          reply and the turns before it landed, is from
//                          the turns that landed (0)
//   stream-new-stuck       whether the count still shows once he clicks
//                          it and is taken to the end (0)
import fs from "node:fs";
import path from "node:path";
import { wait } from "../app-perf/chromium.mjs";

async function evaluate(S, expression) {
  const r = await S("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}
async function until(S, expression, s) {
  for (const end = Date.now() + s * 1000; !(await evaluate(S, expression));) {
    if (Date.now() > end) throw new Error(`waited ${s} s for ${expression}`);
    await wait(100);
  }
}

// Counts what is written into the live text and the live regions, per
// mutation callback: one draw, since each draw is a task of its own.
const WATCH = `(() => {
  const w = window.__w = { removed: 0, most: 0, added: 0, announced: 0 };
  const nodes = (n) => n.nodeType === 1 ? 1 + n.querySelectorAll('*').length : 1;
  w.observer = new MutationObserver((records) => {
    let removed = 0;
    for (const r of records) {
      const at = r.target.nodeType === 1 ? r.target : r.target.parentElement;
      if (at?.closest('.live-holder')) {
        for (const n of r.removedNodes) if (n.nodeType === 1) removed++;
        for (const n of r.addedNodes) w.added += nodes(n);
      }
      const region = at?.closest('[aria-live]');
      if (region && region.getAttribute('aria-live') !== 'off') w.announced += r.addedNodes.length;
    }
    w.removed += removed;
    w.most = Math.max(w.most, removed);
  });
  w.observer.observe(document.querySelector('#panel'), { childList: true, subtree: true });
})()`;
const READ = "(() => { const { observer, ...w } = __w; observer.disconnect(); delete window.__w; return w; })()";
const COUNT = "(() => { const n = document.querySelector('#panel .news'); return n && !n.hidden ? n.textContent : ''; })()";

// The stage, on chat `id`, working in `dir`, its card open: `say` says
// words to it, `settle` waits until it is done, `pieces(t)` are the live
// pieces of its model calls the link brought since `t`, and `context(q)`
// reads its context (`/context/ID?q`).
export async function streaming(S, { id, dir, say, settle, pieces, context }, budget) {
  await until(S, `!document.querySelector('#panel').hidden && location.hash.startsWith('#${id}')`, 30);
  const scroll = "document.querySelector('#panel .scroll')";
  await evaluate(S, `${scroll}.scrollTop = ${scroll}.scrollHeight`);
  await wait(1000);

  // At the end.
  await evaluate(S, WATCH);
  let t0 = Date.now();
  await say("Stream.\nslow 40 markdown 60");
  await settle();
  await wait(2000);
  const at = await evaluate(S, READ);
  const streamed = pieces(t0).length;
  const blocks = await evaluate(S, "(() => { const p = [...document.querySelectorAll('#panel .log .chunk[data-role=assistant] .prose.entry')].at(-1); return p ? p.querySelectorAll(':scope > :not(button)').length : 0; })()");
  console.log(`  a reply of ${blocks} blocks in ${streamed} pieces: ${at.added} nodes written, ${at.removed} blocks taken out (${at.most} at most at once), ${at.announced} announced`);
  if (blocks < 60 || streamed < 100) throw new Error(`the reply drew ${blocks} blocks from ${streamed} pieces, so the streaming stage would prove nothing`);
  budget("stream-blocks-redrawn", at.most, "blocks", 2);
  budget("stream-nodes-per-piece", +(at.added / streamed).toFixed(2), "nodes", 10);
  budget("stream-announce-extra", Math.max(0, at.announced - blocks), "announcements", 0);
  budget("stream-unannounced", Math.max(0, blocks - at.announced), "blocks", 0);

  // Scrolled up, at the log's top, while three turns of tools land and a
  // reply streams after them.
  const head = (await context("limit=1")).entries.at(-1).id;
  fs.writeFileSync(path.join(dir, "away.txt"), "What a tool read while Max was away.\n");
  await evaluate(S, `${scroll}.scrollTop = 0`);
  await wait(1500);
  const far = await evaluate(S, `(() => { const s = ${scroll}, t = document.querySelector('#panel .log .tail'); return (t.getBoundingClientRect().top - s.getBoundingClientRect().bottom) / s.clientHeight; })()`);
  if (far < 1.2) throw new Error(`scrolled to the log's top, its live end is only ${far.toFixed(2)} screens below the view, so stream-away-redrawn would prove nothing`);
  // The entry at the top of the view: the first a point a little below its
  // edge lands on.
  const eye = "(() => { const b = document.querySelector('#panel .scroll').getBoundingClientRect(); for (const dy of [2, 8, 16, 32, 64, 128]) { const c = document.elementFromPoint(b.left + b.width / 2, b.top + dy)?.closest('.chunk'); if (c) return c; } return null; })()";
  if (!(await evaluate(S, `!!(window.__eye = ${eye}) && (window.__y = __eye.getBoundingClientRect().top, true)`))) throw new Error("no entry at the top of the view, scrolled to the log's top");
  await evaluate(S, WATCH);
  t0 = Date.now();
  const tool = `text "Reading what it left." tool read ${JSON.stringify({ path: "away.txt", summary: "Read away.txt" })}`;
  await say(`Away.\n${tool}\n${tool}\n${tool}\nslow 40 markdown 20`);
  await settle();
  await wait(2000);
  const away = await evaluate(S, READ);
  const moved = await evaluate(S, "(() => { const d = __eye.isConnected ? Math.abs(__eye.getBoundingClientRect().top - __y) : Infinity; delete window.__eye; delete window.__y; return d; })()");
  const landed = (await context(`after=${head}`)).entries.filter((e) => e.role === "assistant").length;
  const shown = await evaluate(S, COUNT);
  console.log(`  scrolled up ${far.toFixed(1)} screens above the live end: ${pieces(t0).length} pieces, ${away.removed} blocks taken out, ${landed} turns landed, the count says "${shown}"`);
  budget("stream-away-redrawn", away.removed, "blocks", 1);
  budget("stream-away-moved", moved === Infinity ? moved : +moved.toFixed(2), "px", 1);
  budget("stream-new-uncounted", Math.abs((parseInt(shown, 10) || 0) - landed), "turns", 0);
  if (shown) await evaluate(S, "document.querySelector('#panel .news').click()");
  await wait(3000);
  budget("stream-new-stuck", (await evaluate(S, COUNT)) ? 1 : 0, "counts", 0);
}
