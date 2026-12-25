#!/usr/bin/env node
// The map heals itself, with no reload, when what lays it out fails. A
// project's layout crosses between the page and a worker as what changed
// (crates/face-web/src/page/layout.js), so a change lost on either side
// would leave the map wrong or frozen. A scripted chat spawns, again and
// again, with its map open in a tab whose `Worker` loses, breaks or kills
// one crossing each time:
//
//   throws        an answer the page can't take in
//   throws twice  the same, and again as the page asks once more, so the map
//                 heals at the next change
//   dies          the worker throws with a change asked of it
//   hangs         the worker never hears what it was asked (a minute)
//   differs       an answer loses a line, so the page's copy isn't the worker's
//   kept differs  the layout kept on the device isn't what the worker lays:
//                 this one is found on a reload, the only one there is
//
// After each, the map must come to be the one a tab opened fresh, with
// nothing kept, lays out for itself: each node's place, and each line. Each
// must also have reached the brain's log as a page error. Then one more
// spawn, with nothing wrong, must cross as a change. Fails if any does not.
//
//   node demos/map-heals/map-heals.mjs [--brain NAME]
//
// Free (scripted), on the test brain `map-heals`, about 3 min.
import { execFile, execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { promisify } from "node:util";
import { DESKTOP, evaluate, launch, tabIn, wait } from "../app-perf/chromium.mjs";

const repo = path.resolve(import.meta.dirname, "../..");
const args = process.argv.slice(2);
const name = args[0] === "--brain" ? args[1] : "map-heals";
const at = path.join(repo, ".drive.ignore", name);
const script = path.join(repo, "dev/drive.mjs");
const drive = async (...a) => (await promisify(execFile)(process.execPath, [script, ...a, "--brain", name, "--allow", "page error in tab"], { cwd: repo, encoding: "utf8" })).stdout.trim();
// The page errors the faults cause: any other fails this.
const CAUSED = /laying out a project of the map|drawing a project from its kept layout|Cannot destructure property 'put' of 'object null'/;
const log = () => fs.readFileSync(path.join(at, "brain.log"), "utf8");

// In the page before its scripts. `__faults` holds the faults still to
// cause, each taken by the first crossing it fits; `__carried` what each
// layout's landing carried, of how much.
const INIT = `
window.__faults = []; window.__carried = [];
new PerformanceObserver((l) => { for (const e of l.getEntries()) { const m = e.name.match(/^layout \\S+: (\\d+) of (\\d+) /); if (m) __carried.push([Number(m[1]), Number(m[2])]); } }).observe({ type: "measure" });
const take = (...names) => names.includes(__faults[0]) && __faults.shift();
window.Worker = class extends Worker {
  constructor(url, how) {
    super(url, how);
    this.lays = String(url).includes("/layout-worker.js");
    // Heard before the page's own handler, which is set after.
    if (this.lays) this.addEventListener("message", ({ data }) => {
      if (!data.lines) return;
      if (take("throws")) data.lines = null;
      else if (data.lines.put.length && take("differs")) data.lines.put.pop();
    });
  }
  postMessage(m, ...more) {
    if (this.lays && m.id && take("hangs")) return;
    if (this.lays && m.id && take("dies")) super.postMessage(null);
    super.postMessage(m, ...more);
  }
};`;
// The map as drawn: each node's place, and the paths its lines are joined
// in, one a colour, where they sit; a small dot is its lines' end.
const PICTURE = `JSON.stringify({
  nodes: [...document.querySelectorAll("#nodes a")].map((a) => (a.getAttribute("href") ?? a.id) + " " + a.style.transform).sort(),
  lines: [...document.querySelectorAll("#edges path")].map((p) => p.closest("g[transform]")?.getAttribute("transform") + " " + p.getAttribute("fill") + " " + p.getAttribute("d")).sort(),
})`;
// The device's kept layouts, each with a dot 40 px over, as if laid so.
const BEND = `(async () => {
  const ended = (r) => new Promise((ok, no) => { r.onsuccess = () => ok(r.result); r.onerror = () => no(r.error); });
  let bent = 0;
  for (const { name } of await indexedDB.databases()) {
    const db = await ended(indexedDB.open(name));
    if (db.objectStoreNames.contains("laid")) {
      const store = db.transaction("laid", "readwrite").objectStore("laid");
      for (const k of await ended(store.getAll())) {
        const q = [...k.layout.at.values()].at(-1);
        q.x += 40; q.mark += 1; k.layout.mark += 1;
        await ended(store.put(k));
        bent++;
      }
    }
    db.close();
  }
  return bent;
})()`;

let failed = 0;
const say = (ok, what) => { if (!ok) failed++; console.log(`${ok ? "ok  " : "FAIL"} ${what}`); };

await drive("down", "--wipe");
await drive("up", "scripted");
process.on("exit", () => execFileSync(process.execPath, [script, "down", "--brain", name, "--allow", "page error in tab"], { cwd: repo }));
const url = `http://127.0.0.1:${fs.readFileSync(path.join(at, "port"), "utf8").trim()}/`;
const work = path.join(at, "work");
fs.mkdirSync(work, { recursive: true });
let turns = 0;
const spawning = () => `Spawn ${++turns}.\n${["one", "two"].map((n) => `tool spawn ${JSON.stringify({ name: `${n}-${turns}`, as: "fork", mandate: "say done" })}`).join(" ")}\nsay spawned`;
const chat = await drive("chat", "chat", work, spawning());
const append = async () => { await drive("say", chat, spawning()); await drive("settle", chat, "--timeout", "120"); };
await drive("settle", chat, "--timeout", "120");

const browser = await launch(at);
const fresh = async (init = "") => {
  const { browserContextId } = await browser.send("Target.createBrowserContext");
  const t = await tabIn(browser, browserContextId, DESKTOP, init);
  await t.S("Page.navigate", { url });
  return { ...t, close: () => browser.send("Target.disposeBrowserContext", { browserContextId }) };
};
// The picture in `t`, once it has been the same for 2 s with nodes in it.
async function still(t) {
  for (let was = null, since = Date.now(), end = Date.now() + 60_000; Date.now() < end; await wait(250)) {
    const now = await evaluate(t.S, PICTURE);
    if (now !== was) { was = now; since = Date.now(); }
    else if (JSON.parse(now).nodes.length && Date.now() - since > 2000) return now;
  }
  throw new Error("a tab's map did not come to rest in a minute");
}
// Whether `t` comes to draw what a fresh tab does within `secs`.
async function heals(t, secs) {
  const f = await fresh(), right = await still(f);
  await f.close();
  const t0 = Date.now();
  let now;
  do { now = await evaluate(t.S, PICTURE); if (now === right) return { ok: true, shows: `${JSON.parse(right).lines.join("").split("M").length - 1} pieces of line` }; await wait(250); } while (Date.now() - t0 < secs * 1000);
  const a = JSON.parse(now), b = JSON.parse(right), off = (k) => b[k].filter((x) => !a[k].includes(x)).length;
  return { ok: false, off: `${off("nodes")} of ${b.nodes.length} nodes and ${off("lines")} of ${b.lines.length} joined paths not as a fresh tab draws them` };
}

const t = await fresh(INIT);
await still(t);
await evaluate(t.S, "window.__same = true");
const start = await heals(t, 10);
say(start.ok, `with nothing wrong, the map is a fresh tab's: ${start.ok ? start.shows : start.off}`);

for (const { what, faults, reported, secs = 15 } of [
  { what: "throws", faults: ["throws"], reported: /laying out a project of the map.*Cannot destructure/ },
  { what: "throws twice", faults: ["throws", "throws"], reported: /while running.*Cannot destructure/ },
  { what: "dies", faults: ["dies"], reported: /laying out a project of the map.*the worker laying it out failed: Uncaught/ },
  { what: "differs", faults: ["differs"], reported: /laying out a project of the map.*the page's copy of a layout is not the one its worker sent/ },
  { what: "hangs", faults: ["hangs"], reported: /laying out a project of the map.*no answer in 60 s/, secs: 90 },
]) {
  const from = log().length;
  await evaluate(t.S, `__faults = ${JSON.stringify(faults)}`);
  await append();
  if (what === "throws twice") {
    // Both tries fail before the change that heals it.
    for (let i = 0; i < 40 && (await evaluate(t.S, "__faults.length")); i++) await wait(250);
    await append();
  }
  const h = await heals(t, secs);
  const left = await evaluate(t.S, "__faults.length"), same = await evaluate(t.S, "window.__same === true");
  if (left) say(false, `${what}: no crossing came to cause it on, so this proves nothing`);
  say(h.ok && same, `${what}: ${h.ok ? `the map is a fresh tab's, ${h.shows}` : h.off}${same ? "" : ", but the page reloaded"}`);
  say(reported.test(log().slice(from)), `${what}: the brain's log says so (${reported})`);
}

await evaluate(t.S, "__carried = []");
await append();
const well = await heals(t, 15), crossed = await evaluate(t.S, "__carried");
say(well.ok, `then a spawn with nothing wrong: ${well.ok ? "the map is a fresh tab's" : well.off}`);
say(crossed.length > 0 && crossed.some(([n, of]) => n > 0 && n < of), `and it crossed as a change: ${crossed.map(([n, of]) => `${n}/${of}`).join(", ")}`);

// Rows and layouts are kept on timers of 5 s each.
await wait(12_000);
const from = log().length, bent = await evaluate(t.S, BEND);
if (!bent) say(false, "kept differs: the device kept no layout to bend, so this proves nothing");
await t.S("Page.reload");
await still(t);
const kept = await heals(t, 15);
say(kept.ok, `kept differs: ${kept.ok ? "the map is a fresh tab's" : kept.off}`);
say(log().slice(from).includes("was kept in one layout and lays out in another"), "kept differs: the brain's log says so");

const others = log().split("\n").filter((l) => l.includes("page error in tab") && !CAUSED.test(l));
say(others.length === 0, `no page error but the ones caused${others.map((l) => `\n     ${l}`).join("")}`);
browser.close();
console.log(failed ? `${failed} failed` : "the map healed from each");
process.exit(failed ? 1 : 0);
