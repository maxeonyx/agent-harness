#!/usr/bin/env node
// Four hitches made in a page on purpose, each read back from the brain's
// log alone: where it was, and where its time went.
//
//   node demos/page-hitches/hitches.mjs URL LOG
//
// URL is a throwaway brain's page and LOG its log (run.sh starts one). A
// headless Chromium opens the page with one more module in it, hitches.js,
// and makes: a function that runs long as a frame starts; one that makes the
// browser lay out over and over; a change that costs the script little and
// the browser a lot (thousands of paragraphs to style, lay out and paint);
// and a key pressed while a function runs long. After each it has the page
// report its health, as hiding or showing the tab does, and checks the line
// the log gained: the hitch's file and function, the part of it that took
// the time, the wait of the key, and none of the paragraphs' words. It
// prints each hitch as the log has it, the size of the line, and what
// reporting cost the page's thread. Exits 1 if any of it is wrong.
import fs from "node:fs";
import path from "node:path";
import { launch, tabIn, evaluate, quantile, wait, DESKTOP } from "../app-perf/chromium.mjs";

const [url, logFile] = process.argv.slice(2);
if (!url || !logFile) { console.error("usage: node demos/page-hitches/hitches.mjs URL LOG"); process.exit(2); }
const build = /\/page\/([0-9a-f]{16})\//.exec(await (await fetch(url)).text())?.[1];
if (!build) throw new Error(`${url} names no build of the page`);

const WORDS = "nobody else reads this";
const HITCHES = `
const box = document.createElement("div"), busy = (ms) => { for (const end = performance.now() + ms; performance.now() < end;); };
document.body.append(box);
export function runsLong() { busy(200); }
export function laysOutOverAndOver() { box.textContent = "${WORDS} ".repeat(3000); for (const end = performance.now() + 200, w = { px: 300 }; performance.now() < end;) { box.style.width = w.px++ % 600 + "px"; void box.offsetHeight; } }
export function addsThousands() { box.append(...Array.from({ length: 12000 }, (_, i) => Object.assign(document.createElement("p"), { textContent: "${WORDS} " + i }))); }
export function holdsTheKey() { busy(400); }
export function short() { busy(60); }
`;
// How long each observer's callback took, for what reporting costs.
const TIMED = `window.took = []; window.PerformanceObserver = class extends PerformanceObserver { constructor(f) { super((...a) => { const t0 = performance.now(); f(...a); took.push(performance.now() - t0); }); } };`;

const session = await launch(path.dirname(new URL(import.meta.url).pathname));
const { S, s } = await tabIn(session, undefined, DESKTOP, TIMED);
session.listeners.add((m) => {
  if (m.sessionId === s && m.method === "Fetch.requestPaused") S("Fetch.fulfillRequest", { requestId: m.params.requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: "text/javascript" }], body: Buffer.from(HITCHES).toString("base64") });
});
// The service worker would ask for it out of this tab's sight.
await S("Network.enable");
await S("Network.setBypassServiceWorker", { bypass: true });
await S("Fetch.enable", { patterns: [{ urlPattern: "*/hitches.js" }] });
await S("Page.navigate", { url });
await wait(4000);
await evaluate(S, `import("/page/${build}/hitches.js").then((m) => { window.hitches = m; return 1; })`);

// The page's next report, as the log has it.
const lines = () => fs.readFileSync(logFile, "utf8").split("\n").filter((l) => l.includes("page health in tab"));
async function report() {
  const had = lines().length;
  await evaluate(S, `document.dispatchEvent(new Event("visibilitychange")), 1`);
  for (let i = 0; i < 100; i++) { const l = lines(); if (l.length > had) return l.at(-1); await wait(100); }
  throw new Error(`the brain logged no health report in 10 s (${logFile})`);
}

const key = async () => { await wait(100); for (const type of ["keyDown", "keyUp"]) await S("Input.dispatchKeyEvent", { type, key: "Shift", code: "ShiftLeft", windowsVirtualKeyCode: 16 }); };
const total = (parts) => Object.values(parts ?? {}).reduce((a, b) => a + b, 0);
/** @type {[string, string, (h: any, by: any) => boolean, (() => Promise<any>)?][]} */
const MADE = [
  ["runsLong", "requestAnimationFrame", (_, by) => by.ms >= 190 && !(by.forced > 20)],
  ["laysOutOverAndOver", "setTimeout", (_, by) => by.forced > by.ms / 2],
  ["addsThousands", "setTimeout", (h, by) => total(h.draw) > (by?.ms ?? 0) && h.draw.layout > 0],
  ["holdsTheKey", "setTimeout", (h, by) => by.ms >= 390 && h.input?.waited >= 150, key],
];
let wrong = 0;
await report();
for (const [name, how, right, during] of MADE) {
  await evaluate(S, `${how}(hitches.${name}), 1`);
  await during?.();
  await wait(2500);
  const line = await report(), told = JSON.parse(line.slice(line.indexOf("{")));
  const hitch = told.worst.find((h) => h.scripts?.some((x) => x.at === `hitches.js ${name}`)) ?? told.worst[0];
  const by = hitch?.scripts?.find((x) => x.at === `hitches.js ${name}`);
  const ok = hitch && (by || name === "addsThousands") && right(hitch, by) && !line.includes("nobody");
  if (!ok) wrong++;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}, one of ${told.longFrames} in a line of ${line.length} bytes:\n     ${JSON.stringify(hitch)}`);
}
// Sixty more hitches, 60 ms each, for what taking one costs.
await evaluate(S, "took.length = 0, (async () => { for (let i = 0; i < 60; i++) { hitches.short(); await new Promise((r) => setTimeout(r)); } return 1; })()");
await wait(500);
const took = await evaluate(S, "took");
console.log(`reporting: a hitch takes the page's thread ${quantile(took, 0.5).toFixed(2)} ms, the median of ${took.length} calls (${quantile(took, 0.95).toFixed(2)} at p95, a busy box included)`);
session.close();
process.exit(wrong ? 1 : 0);
