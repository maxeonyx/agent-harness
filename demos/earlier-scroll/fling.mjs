// node fling.mjs PORT CHAT WIDTH touch|wheel SHOT
// Opens CHAT on the face at PORT in a headless Chromium WIDTH px wide (a
// phone below 600), each request 300 ms slower, at its live end, flings to
// the top of its log and back: raw touch swipes, each a fast drag that the
// page carries on as a fling, or a fast wheel stream. Every frame it notes
// the entries the log has drawn (a wheel this fast passes some before they
// can be read), and how far
// the block at the view's top moved since the frame before: the browser's
// scroll anchoring keeps the place as history is drawn above or put back
// to its placeholder, so in each sixtieth of a second a frame took, the
// view moves no more than a wheel event's 400 px or, for a finger, a
// screen, and never against the fling. It prints them,
// at the top and back at the live end, each once the page has stopped
// reading, with how long that took after it came to rest, against the entries the chat's
// contexts hold, takes SHOT-top.png and SHOT-end.png, then opens the chat
// afresh at an entry one and two earlier contexts deep. It exits 1 if a
// place it came to rest at was left undrawn, if a finger's trip never drew an
// entry, if a fling
// stopped short of its end or was still reading a minute later, if the view jumped or turned back, if a reply
// Max's Stop cut or a spawn's agents were not drawn
// at the top, or if an opening did not land on its entry.
import fs from "node:fs";
import path from "node:path";
import { start } from "../../dev/chromium.mjs";

const [port, chat, width, how, shot] = process.argv.slice(2);
const base = `http://127.0.0.1:${port}`;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const get = async (p) => (await fetch(base + p)).json();

// Every entry of every context the chat has had, following its compactions.
const view = await get("/view");
const task = Object.values(view.rows).map((r) => r.Task).find((t) => t?.id === chat);
const recorded = new Set(), seen = new Set(), notes = new Map();
for (const todo = [task.head]; todo.length; ) {
  const head = todo.pop();
  if (seen.has(head)) continue;
  seen.add(head);
  for (const e of (await get(`/context/${head}?after=`)).entries) {
    recorded.add(e.id);
    const note = /Turn (\d+), note 1/.exec(e.content);
    if (note) notes.set(+note[1], e.id);
    for (const w of e.by || []) if (w?.by === "compacted" && w.from) todo.push(w.from);
  }
}

const scratch = path.join(import.meta.dirname, "../../.drive.ignore/earlier-scroll");
fs.mkdirSync(scratch, { recursive: true });
const phone = +width < 600, height = phone ? 844 : 900;
const chromium = await start(scratch, [`--window-size=${width},${height}`]);
let tab;
for (let i = 0; i < 100 && !tab; i++, await sleep(100)) tab = (await (await fetch(`${chromium.http}/json/list`)).json()).find((t) => t.type === "page");
const ws = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((r) => { ws.onopen = r; });
let next = 0;
const waiting = new Map(), errors = [];
let doing = "opening", quiet = Date.now();
const reads = new Set(); // of the chat's entries, under way
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.method === "Network.loadingFailed" && !d.params.canceled && reads.has(d.params.requestId)) errors.push(`${doing}: a read failed, ${d.params.errorText}`);
  if (d.id) { waiting.get(d.id)?.(d); waiting.delete(d.id); }
  else if (d.method === "Network.requestWillBeSent" && d.params.request.url.includes("/context/")) reads.add(d.params.requestId);
  else if (["Network.loadingFinished", "Network.loadingFailed"].includes(d.method) && reads.delete(d.params.requestId)) quiet = Date.now();
  else if (d.method === "Runtime.exceptionThrown") errors.push(`${doing}: ${d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text}`);
};
const send = (method, params = {}) => new Promise((r) => { const id = ++next; waiting.set(id, r); ws.send(JSON.stringify({ id, method, params })); });
const ev = async (expr) => (await send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true })).result?.result?.value;
const snap = async (file) => fs.writeFileSync(file, Buffer.from((await send("Page.captureScreenshot", { format: "png" })).result.data, "base64"));

await send("Runtime.enable");
await send("Emulation.setDeviceMetricsOverride", { width: +width, height, deviceScaleFactor: phone ? 2 : 1, mobile: phone });
if (phone) await send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
// Each request takes 300 ms more, as from his phone through the tunnel.
await send("Network.enable");
await send("Network.emulateNetworkConditions", { offline: false, latency: 300, downloadThroughput: -1, uploadThroughput: -1 });
await send("Page.navigate", { url: `${base}/#${chat}` });
for (let i = 0; i < 60 && !(await ev(`!!document.querySelector("#panel .log .chunk") && !document.querySelector("#panel .pane.loading")`)); i++) await sleep(500);
await sleep(1500);
// Each frame, the entries drawn so far, and how far the first block in the
// view moved: the innermost, as one holding an earlier context grows as that
// is drawn above the words in view.
await ev(`(() => {
  const ids = window.drawnEntries = new Set();
  const steps = window.steps = [];
  let at = null, was = 0, then = 0;
  const note = () => {
    const v = document.querySelector("#panel .scroll").getBoundingClientRect();
    const now = performance.now();
    if (at?.isConnected && at.offsetHeight) steps.push([at.getBoundingClientRect().top - was, now - then]);
    then = now;
    at = null;
    for (const c of document.querySelectorAll("#panel .log :is(.chunk, .chunk > *, .compaction > *)")) {
      if (c.dataset.entry) ids.add(c.dataset.entry);
      const r = c.getBoundingClientRect();
      if ((!at || at.contains(c)) && r.height && r.bottom > v.top) { at = c; was = r.top; }
    }
    requestAnimationFrame(note);
  };
  note();
})()`);
const scroll = () => ev(`(() => { const s = document.querySelector("#panel .scroll"); return [s.scrollTop, s.scrollHeight - s.clientHeight]; })()`);
const x = +width / 2, WHEEL = 400, FRAME = 1000 / 60;
// Flings towards the top (`up`) or the live end, until the log has stopped
// there for longer than a read takes; false if it stops short.
const settled = [];
async function fling(up) {
  doing = up ? "flinging to the top" : "flinging to the live end";
  let still = 0, since = Date.now();
  for (let last = -1, i = 0; (still < 8 || Date.now() - since < 1500) && i < 600; i++) {
    if (how === "touch") {
      // A swipe across 45% of the screen in 60 ms, let go at speed. It stays
      // above the bottom fifth: one starting there does not scroll the log under
      // emulation.
      const [y0, y1] = up ? [height * 0.2, height * 0.65] : [height * 0.65, height * 0.2];
      for (let k = 0; k <= 6; k++) {
        await send("Input.dispatchTouchEvent", { type: k ? "touchMove" : "touchStart", touchPoints: [{ x, y: y0 + (y1 - y0) * k / 6 }] });
        await sleep(10);
      }
      await send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
      await sleep(150);
    } else {
      await send("Input.dispatchMouseEvent", { type: "mouseWheel", x, y: height / 2, deltaX: 0, deltaY: up ? -WHEEL : WHEEL });
      await sleep(16);
    }
    const [t, bottom] = await scroll();
    still = t === last && (up ? t === 0 : t >= bottom - 1) ? still + 1 : 0;
    if (!still) since = Date.now();
    last = t;
  }
  // What it came to rest on is drawn a context at a time, each read once the
  // one after it names it: slow is how long that takes, and a fault is a
  // place still undrawn once the page has stopped reading.
  const rest = Date.now();
  while ((reads.size || Date.now() - quiet < 1000) && Date.now() - rest < 60000) await sleep(100);
  settled.push(reads.size ? "still reading after 60 s" : `${(Math.max(0, quiet - rest) / 1000).toFixed(1)} s`);
  return still >= 8 && !reads.size;
}
// The biggest step the view took, and the steps against the fling, since
// the last count; a fling up moves the blocks down the screen.
const count = async (up) => {
  const drawn = new Set(await ev(`[...window.drawnEntries]`));
  const steps = (await ev(`window.steps.splice(0)`)).map(([d, dt]) => [up ? d : -d, dt]);
  const [d, dt] = steps.reduce((a, b) => (Math.abs(b[0]) > Math.abs(a[0]) ? b : a), [0, 0]);
  return {
    missing: [...recorded].filter((id) => !drawn.has(id)).length, gaps: await ev(`(() => {
      const v = document.querySelector("#panel .scroll").getBoundingClientRect();
      return [...document.querySelectorAll("#panel .log .gap")].filter((g) => { const r = g.getBoundingClientRect(); return r.height && r.bottom > v.top && r.top < v.bottom; }).length;
    })()`),
    jump: Math.round(Math.abs(d)), took: Math.round(dt), back: steps.filter(([d]) => d < -1).length,
    over: steps.filter(([d, dt]) => Math.abs(d) > (how === "wheel" ? WHEEL + 1 : height) * Math.max(1, dt / FRAME)).length,
  };
};
const jumped = (c) => c.over || c.back;
const reached = [await fling(true)];
await snap(`${shot}-top.png`);
const up = await count(true);
// What the history's entries draw beside themselves: the replies Max's
// Stop cut, and the agents each spawn started.
const extras = await ev(`(() => {
  const log = document.querySelector("#panel .log"), members = [...log.querySelectorAll(".members")];
  return { cuts: log.querySelectorAll(".cut > .stopped").length, spawns: members.length, filled: members.filter((m) => m.children.length).length };
})()`);
const cuts = (task.cuts || []).length;
const extrasShort = extras.cuts < cuts || extras.filled < extras.spawns;
reached.push(await fling(false));
await snap(`${shot}-end.png`);
const there = await count(false);
// Opens the chat afresh at turn N's first note, in an earlier context held
// by the live one (11) or by one of those (6); true if the log drew it and
// scrolled it into the view.
async function land(n) {
  doing = "leaving the page";
  await send("Page.navigate", { url: "about:blank" });
  doing = `opening at turn ${n}`;
  await send("Page.navigate", { url: `${base}/#${chat}@${notes.get(n)}` });
  for (let i = 0; i < 60; i++, await sleep(500)) {
    const inView = await ev(`(() => {
      const v = document.querySelector("#panel .scroll")?.getBoundingClientRect();
      const c = [...document.querySelectorAll('#panel .log [data-entry="${notes.get(n)}"]')].find((c) => c.offsetHeight);
      if (!v || !c) return false;
      const r = c.getBoundingClientRect();
      return r.bottom > v.top && r.top < v.bottom;
    })()`);
    if (inView && i >= 6) return true;
  }
  return false;
}
const landed = [];
for (const n of [11, 6]) landed.push(`turn ${n}: ${(await land(n)) ? "landed" : "did not land"}`);
const short = ["the top", "the live end"].filter((_, i) => !reached[i]);
console.log(`${width} px, ${how}: ${recorded.size} entries recorded; flung to the top, drawn ${settled[0]} after coming to rest, ${up.missing} never drawn and ${up.gaps} places in the view left undrawn, ${extras.cuts} of ${cuts} cut replies and ${extras.filled} of ${extras.spawns} spawns' agents, the view's biggest step ${up.jump} px (in a ${up.took} ms frame), ${up.over} over the bar and ${up.back} steps back; and back to the live end, drawn after ${settled[1]}, ${there.missing} never drawn and ${there.gaps} left undrawn in the view, biggest step ${there.jump} px (${there.took} ms), ${there.over} over and ${there.back} back${short.length ? `; stopped short of ${short.join(" and ")}` : ""}; opened at an earlier entry, ${landed.join(", ")}${errors.length ? `; page errors: ${errors.join(" | ")}` : ""}`);
process.exit((how === "touch" && there.missing) || up.gaps || there.gaps || extrasShort || jumped(up) || jumped(there) || short.length || landed.some((l) => l.endsWith("not land")) || errors.length ? 1 : 0);
