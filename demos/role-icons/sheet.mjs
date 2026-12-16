#!/usr/bin/env node
// Every role's blob, before and after its letter became an icon.
//
//   node demos/role-icons/sheet.mjs [--base REF] [--out DIR]
//
// One headless Chromium draws a sheet of blobs from REF's
// crates/face-web/src/page/blobs.js (default the merge base with
// origin/main) and from the working tree's: a row per role in roles/, and
// one, `reviewer`, that no role has an icon for; each at the chat's size
// (128 px) and a map node's (64 px), at work, running a tool, waiting on
// Max, done, and hollow; and a planned join, hollow with the 2 it waits
// on. Each role's mark is what that version's draw.js gives it: its name
// where blobs.js has an icon for it (ROLE), its first letter otherwise.
//
// For each version it reads the atlas cell each blob's centre is drawn
// from, as sent to the GPU, and checks: every role in roles/ is drawn
// from a cell that is not its letter's, the three browser roles from one
// (the globe) and every other role from its own; `reviewer` from its
// letter's; the planned join from the number's. It fails if the working
// tree's version does not pass. Then, on the real clock with CPU 4x
// slower, for 6 s each, three times in turn: how often the canvas is
// drawn and the main thread's CPU a second.
//
// It writes both sheets side by side as DIR/sheet.png (default
// demos/role-icons/shots.ignore/).
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { evaluate, launch, mainThread, tabIn, traced, wait } from "../app-perf/chromium.mjs";

const here = path.dirname(new URL(import.meta.url).pathname), repo = path.resolve(here, "../..");
const args = process.argv.slice(2);
const opt = (name, dflt) => { const i = args.indexOf(name); return i < 0 ? dflt : args[i + 1]; };
const git = (...a) => execFileSync("git", ["-C", repo, ...a], { encoding: "utf8" });
const base = opt("--base", null) ?? git("merge-base", "HEAD", "origin/main").trim();
const out = path.resolve(opt("--out", path.join(here, "shots.ignore")));
const FILE = "crates/face-web/src/page/blobs.js";
const versions = { [`main ${base.slice(0, 7)}`]: git("show", `${base}:${FILE}`), "working tree": fs.readFileSync(path.join(repo, FILE), "utf8") };
const ROLES = fs.readdirSync(path.join(repo, "roles")).filter((f) => f.endsWith(".md")).map((f) => f.slice(0, -3)).sort();
const ROWS = [...ROLES, "reviewer"];
fs.mkdirSync(out, { recursive: true });

const STATES = [["streaming", "at work"], ["tools", "a tool"], ["max", "on Max"], ["done", "done"], ["children", "hollow", true]];
const SIZES = [128, 64];
const SHEET = { name: "sheet", w: 1320, h: 1560, dpr: 1, touch: false, cpu: 1 };

const ORIGIN = "https://sheet.test";
const PAGE = `<!doctype html>
<style>
  body { margin: 0; background: #faf9f5; font: 14px system-ui, sans-serif; color: #141413; --serif: Georgia, serif }
  #host { position: relative; display: grid; grid-template-columns: 130px repeat(${STATES.length * SIZES.length}, auto); gap: 4px 6px; padding: 12px; align-items: center; justify-items: center }
  .name { justify-self: start }
  .head { font-size: 12px; color: #6b6a64 }
</style>
<div id="host"></div>
<script type="module">
import * as m from "./blobs.js";
const host = document.getElementById("host"), blobs = m.layer(host);
const cell = (cls, text) => { const d = document.createElement("div"); d.className = cls; d.textContent = text; host.append(d); };
// What this version's draw.js gives a role.
const mark = (role) => m.ROLE && Object.hasOwn(m.ROLE, role) ? role : role[0].toUpperCase();
// A version without session.dress has its fields set as they were.
const dress = (s, ...d) => s.dress ? s.dress(...d) : ([s.letter, s.hollow, s.pips] = d);
window.blobs = [];
cell("head", "");
for (const px of ${JSON.stringify(SIZES)}) for (const [, label] of ${JSON.stringify(STATES)}) cell("head", label + " " + px);
const row = (name, text, hollowAll) => {
  cell("name", name);
  for (const px of ${JSON.stringify(SIZES)}) for (const [state, , hollow] of ${JSON.stringify(STATES)}) {
    const s = m.session(state);
    dress(s, text, hollowAll || !!hollow, 0);
    host.append(blobs.add(px, s));
    window.blobs.push({ row: name, state, px });
  }
};
for (const r of ${JSON.stringify(ROWS)}) row(r, mark(r), false);
row("planned join", "2", true);
// The roles' letters, as main drew them, to tell a letter's cell from an icon's.
cell("name", "letters");
for (const l of new Set(${JSON.stringify(ROWS)}.map((r) => r[0].toUpperCase()))) {
  const s = m.session("streaming");
  dress(s, l, false, 0);
  host.append(blobs.add(64, s));
  window.blobs.push({ row: "letter " + l, state: "streaming", px: 64 });
}
window.ready = true;
</script>`;

// The clock, when stepped: 1/60 s a frame until __run frames have passed.
// What the blob program last sent as its instances.
const INIT = (stepped) => `(() => {
  ${stepped ? `let t = 1000;
  const raf = window.requestAnimationFrame.bind(window);
  window.__frames = 0; window.__run = Infinity;
  performance.now = () => t;
  window.requestAnimationFrame = (cb) => raf(() => { if (window.__frames < window.__run) { t += 1000 / 60; window.__frames++; } cb(t); });` : ""}
  window.__gl = { clears: 0, inst: null };
  const G = WebGL2RenderingContext.prototype, use = G.useProgram, data = G.bufferData, clear = G.clear;
  G.clear = function (b) { window.__gl.clears++; return clear.call(this, b); };
  G.useProgram = function (p) { this.__prog = p; return use.call(this, p); };
  G.bufferData = function (t, d, u) {
    if (d instanceof Float32Array && u === this.STREAM_DRAW && this.__prog && this.getAttribLocation(this.__prog, "a13") >= 0) window.__gl.inst = d.slice();
    return data.call(this, t, d, u);
  };
})()`;

const browser = await launch(here);
const { send, listeners } = browser;
async function tab(code, stepped, dev = SHEET) {
  const { browserContextId } = await send("Target.createBrowserContext", { disposeOnDetach: true });
  const t = await tabIn(browser, browserContextId, dev, INIT(stepped));
  listeners.add((msg) => {
    if (msg.sessionId !== t.s || msg.method !== "Fetch.requestPaused") return;
    const { requestId, request } = msg.params, p = new URL(request.url).pathname;
    const [body, type] = p === "/blobs.js" ? [code, "text/javascript"] : [PAGE, "text/html"];
    t.S("Fetch.fulfillRequest", { requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: type }], body: Buffer.from(body).toString("base64") });
  });
  await t.S("Fetch.enable", { patterns: [{ urlPattern: `${ORIGIN}/*` }] });
  await t.S("Page.navigate", { url: `${ORIGIN}/` });
  while (!(await evaluate(t.S, "!!window.ready").catch(() => false))) await wait(100);
  return t;
}

// The sheet after 120 frames of the stepped clock, and the atlas cell
// each blob's centre is drawn from, as it went to the GPU.
async function sheet(code) {
  const t = await tab(code, true);
  await evaluate(t.S, "window.__run = 120; 1");
  while ((await evaluate(t.S, "window.__frames")) < 120) await wait(20);
  await wait(300);
  const png = (await t.S("Page.captureScreenshot", { format: "png" })).data;
  const blobs = await evaluate(t.S, `window.blobs.map((b, o) => ({ ...b, cell: __gl.inst[56 * o + 6] }))`);
  for (const e of t.errors) console.log(`    page error: ${e}`);
  await send("Target.closeTarget", { targetId: t.targetId });
  return { png, blobs };
}

// What a version's cells say, as failures.
function check(blobs) {
  const at = (row) => blobs.find((b) => b.row === row && b.state === "streaming").cell;
  const bad = [], icon = {};
  for (const r of ROWS) {
    const own = at(r), letter = at("letter " + r[0].toUpperCase());
    if (r === "reviewer") { if (own !== letter) bad.push(`reviewer is not drawn from its letter's cell`); continue; }
    if (own === letter) bad.push(`${r} is drawn from its letter ${r[0].toUpperCase()}'s cell`);
    icon[r] = own;
  }
  const globe = new Set(ROLES.filter((r) => r.startsWith("browser")).map((r) => icon[r]));
  if (globe.size !== 1) bad.push(`the browser roles are drawn from ${globe.size} cells, not one`);
  const others = ROLES.filter((r) => !r.startsWith("browser")).map((r) => icon[r]);
  if (new Set([...others, ...globe]).size !== others.length + 1) bad.push("two roles share a cell");
  if (ROWS.some((r) => at(r) === at("planned join"))) bad.push("the planned join's number is drawn from a role's cell");
  const rows = (r) => blobs.filter((b) => b.row === r);
  for (const r of ROWS) if (new Set(rows(r).map((b) => b.cell)).size !== 1) bad.push(`${r} changes cell with its state or size`);
  return bad;
}

// On the real clock, the sheet's blobs at work wobbling, CPU 4x: redraws and main-thread CPU a second.
async function cost(code) {
  const t = await tab(code, false, { ...SHEET, cpu: 4 });
  await wait(2000);
  const t0 = await evaluate(t.S, "__gl.clears = 0; performance.now()");
  const { events } = await traced(browser, () => wait(6000));
  const { clears, t1 } = await evaluate(t.S, "({ clears: __gl.clears, t1: performance.now() })");
  const secs = (t1 - t0) / 1000, { tops } = mainThread(events);
  await send("Target.closeTarget", { targetId: t.targetId });
  return { redraws: clears / secs, main: tops.reduce((a, x) => a + x.cpu, 0) / secs };
}

let failed = false;
const shots = [];
for (const [name, code] of Object.entries(versions)) {
  const { png, blobs } = await sheet(code);
  shots.push([name, png]);
  const bad = check(blobs);
  const r = Object.fromEntries(ROWS.map((row) => [row, blobs.find((b) => b.row === row).cell]));
  console.log(`${name}: centre cells ${ROWS.map((row) => `${row} ${r[row]}`).join(", ")}`);
  console.log(`  ${bad.length ? "FAIL" : "PASS"}${bad.length ? ": " + bad.join("; ") : ": every role drawn from its icon's cell, reviewer from its letter's"}`);
  if (name === "working tree" && bad.length) failed = true;
}
// Three runs each, taking turns, so the box's load falls on both alike.
const runs = Object.fromEntries(Object.keys(versions).map((n) => [n, []]));
for (let k = 0; k < 3; k++) for (const [name, code] of Object.entries(versions)) runs[name].push(await cost(code));
const median = (xs) => xs.toSorted((a, b) => a - b)[1];
for (const [name, rs] of Object.entries(runs)) {
  console.log(`${name}: the sheet on the real clock, CPU 4x, median of 3: canvas drawn ${median(rs.map((r) => r.redraws)).toFixed(1)} a second, main thread ${median(rs.map((r) => r.main)).toFixed(0)} ms CPU a second (runs: ${rs.map((r) => r.main.toFixed(0)).join(", ")} ms)`);
}

// Both sheets side by side under their names, as a PNG.
const t = await tabIn(browser, (await send("Target.createBrowserContext", { disposeOnDetach: true })).browserContextId, SHEET, "");
const png = await evaluate(t.S, `(async () => {
  const shots = ${JSON.stringify(shots)}, img = async (d) => { const i = new Image(); i.src = "data:image/png;base64," + d; await i.decode(); return i; };
  const imgs = await Promise.all(shots.map(([, d]) => img(d))), w = imgs[0].width, h = imgs[0].height, top = 44;
  const c = new OffscreenCanvas(2 * w + 24, h + top), g = c.getContext("2d");
  g.fillStyle = "#faf9f5"; g.fillRect(0, 0, c.width, c.height);
  g.fillStyle = "#141413"; g.font = "600 24px system-ui, sans-serif";
  shots.forEach(([name], k) => { g.fillText(name, k * (w + 24) + 14, 32); g.drawImage(imgs[k], k * (w + 24), top); });
  g.fillStyle = "#d8d5cc"; g.fillRect(w + 11, 0, 2, c.height);
  const bytes = new Uint8Array(await (await c.convertToBlob({ type: "image/png" })).arrayBuffer());
  let s = ""; for (let i = 0; i < bytes.length; i += 32768) s += String.fromCharCode(...bytes.subarray(i, i + 32768));
  return btoa(s);
})()`);
const file = path.join(out, "sheet.png");
fs.writeFileSync(file, Buffer.from(png, "base64"));
console.log(`sheet: ${path.relative(process.cwd(), file)}`);
browser.close();
process.exit(failed ? 1 : 0);
