// node frames.mjs PORT CHAT touch|wheel OUT
// What the screen shows as a fling up a page reaches its top, frame by
// frame as the compositor paints them (a script's view of the scroll can
// sit still at the top while the screen overshoots it). Opens CHAT on the
// face at PORT in a headless Chromium, a phone for `touch`, a desktop for
// `wheel`, at a quarter of the CPU's speed, paints the history's bottom
// as a red line, puts the page's top 1200 px above the view, and
// screencasts a fast fling up (a finger's swipe, or one long wheel
// gesture), then, once it has stopped, a fresh pull up. Prints, for the
// fling's frames, how many show the red line (the view gone past the
// page's top) and how often its row turned back, and for the pull's, how
// many show it. Writes the frames, a strip of them (OUT-strip.png) and a
// screencast (OUT.mp4). First it lists every scroll, wheel and touch
// listener the page's scripts registered, in the card and around it. Exits
// 1 if the card has one, a fling frame showed the history, the fling
// stopped short of the page's top, or the pull never showed it.
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const [port, chat, how, out] = process.argv.slice(2);
const phone = how === "touch", W = phone ? 390 : 1280, H = phone ? 844 : 900;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const cache = path.join(os.homedir(), ".cache/ms-playwright");
const build = fs.readdirSync(cache).filter((d) => d.startsWith("chromium-")).sort((a, b) => b.split("-")[1] - a.split("-")[1])[0];
const profile = `${out}-chromium`;
fs.mkdirSync(profile, { recursive: true });
const proc = spawn(process.env.CHROME ?? path.join(cache, build, "chrome-linux64/chrome"), [
  "--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--ignore-certificate-errors",
  "--no-first-run", "--hide-scrollbars", "--password-store=basic", `--window-size=${W},${H}`, "about:blank",
], { stdio: "ignore" });
process.on("exit", () => { proc.kill(); fs.rmSync(profile, { recursive: true, force: true, maxRetries: 20 }); });
let devtools;
for (let i = 0; i < 100 && !devtools; i++) {
  try { devtools = fs.readFileSync(path.join(profile, "DevToolsActivePort"), "utf8").split("\n")[0]; } catch { await sleep(100); }
}
const tab = (await (await fetch(`http://127.0.0.1:${devtools}/json/list`)).json()).find((t) => t.type === "page");
const ws = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let n = 0;
const waiting = new Map(), frames = [];
const send = (method, params = {}) => new Promise((r) => { const id = ++n; waiting.set(id, r); ws.send(JSON.stringify({ id, method, params })); })
  .then((m) => { if (m.error) throw new Error(`${method}: ${m.error.message}`); return m.result; });
ws.onmessage = (e) => {
  const m = JSON.parse(e.data);
  if (m.id && waiting.has(m.id)) { waiting.get(m.id)(m); waiting.delete(m.id); }
  if (m.method === "Page.screencastFrame") {
    frames.push({ t: m.params.metadata.timestamp, data: Buffer.from(m.params.data, "base64") });
    send("Page.screencastFrameAck", { sessionId: m.params.sessionId });
  }
};
const js = async (x) => (await send("Runtime.evaluate", { expression: x, returnByValue: true, awaitPromise: true })).result.value;
const until = async (what, x) => {
  for (let i = 0; i < 300; i++) { if (await js(x)) return; await sleep(100); }
  console.error(`waited 30 s for ${what}`); process.exit(1);
};

await send("Emulation.setDeviceMetricsOverride", { width: W, height: H, deviceScaleFactor: phone ? 2 : 1, mobile: phone });
if (phone) await send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
await send("Page.enable");
// Every scroll, wheel and touch listener the page's scripts add, by where.
await send("Page.addScriptToEvaluateOnNewDocument", { source: `(() => {
  const add = EventTarget.prototype.addEventListener, kept = window.scrollListeners = [];
  EventTarget.prototype.addEventListener = function (type, f, o) {
    if (/^(scroll|wheel|mousewheel|touch)/.test(type)) kept.push({ type, target: this, passive: typeof o === "object" && !!o?.passive });
    return add.call(this, type, f, o);
  };
})()` });
await send("Page.navigate", { url: `http://127.0.0.1:${port}/` });
await until("the page to link to the brain", `document.querySelector("#link")?.className === ""`);
await js(`location.hash = ${JSON.stringify(chat)}`);
await until("the page", `!!document.querySelector(".sheet h2")`);
await sleep(2500);
// The listeners on the chat's card and everything in it, and those on what
// holds it; the card must have none.
const listeners = await js(`(() => {
  const panel = document.querySelector("#panel");
  const name = (t) => t === window ? "window" : t === document ? "document" : t.tagName.toLowerCase() + (t.id ? "#" + t.id : "") + (t.classList?.length ? "." + [...t.classList].join(".") : "");
  const all = window.scrollListeners.map((l) => ({ ...l, inCard: l.target instanceof Node && panel.contains(l.target) }));
  for (const e of [panel, ...panel.querySelectorAll("*")]) for (const type of ["scroll", "wheel", "touchstart", "touchmove", "touchend"]) if (e["on" + type]) all.push({ type, target: e, passive: false, inCard: true });
  return all.map((l) => ({ inCard: l.inCard, text: l.type + " on " + name(l.target) + (l.passive ? " (passive)" : "") }));
})()`);
const inCard = listeners.filter((l) => l.inCard).map((l) => l.text), around = listeners.filter((l) => !l.inCard).map((l) => l.text);
console.log(`${how}: scroll, wheel and touch listeners in the card: ${inCard.join(", ") || "none"}; around it: ${around.join(", ") || "none"}`);
await js(`document.head.append(Object.assign(document.createElement("style"), { textContent: ".log { border-bottom: 8px solid #f00 !important; }" }))`);
// The page's top 1200 px above the view's, the way demos/page-bottom/run.sh puts it.
await js(`(() => { const v = document.querySelector(".scroll"), h = document.querySelector(".sheet"), inner = [...v.querySelectorAll(".leaf")];
  for (const s of inner) s.scrollTop = 0;
  for (const s of [v, ...inner]) s.scrollTop += h.getBoundingClientRect().top - v.getBoundingClientRect().top + 1200; })()`);
const view = await js(`(() => { const r = document.querySelector(".scroll").getBoundingClientRect(); return [r.top, r.bottom]; })()`);
await sleep(500);
await send("Emulation.setCPUThrottlingRate", { rate: 4 });
await send("Page.startScreencast", { format: "png", maxWidth: W, maxHeight: H, everyNthFrame: 1 });
await sleep(500);

// A finger from Y, MOVES moves of STEP px, one a frame by their times
// (however slowly the busy page takes them in).
const touch = async (y, step, moves) => {
  const t0 = Date.now() / 1000, at = (i) => ({ timestamp: t0 + i / 60 });
  await send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: W / 2, y }], ...at(0) });
  for (let i = 1; i <= moves; i++) await send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: W / 2, y: (y += step) }], ...at(i) });
  await send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [], ...at(moves) });
};
const wheel = (yDistance, speed) => send("Input.synthesizeScrollGesture", { x: W / 2, y: H / 2, yDistance, speed, gestureSourceType: "mouse" });
// The view's top less the page's: 0 at the page's top, negative above it.
const rel = `Math.round(document.querySelector(".scroll").getBoundingClientRect().top - document.querySelector(".sheet").getBoundingClientRect().top) + 0`;
// Once the scroll has held still for half a second.
const settled = async () => {
  for (let last, still = 0, i = 0; still < 5 && i < 80; i++, await sleep(100)) {
    const at = await js(`document.querySelector(".sheet").getBoundingClientRect().top`);
    still = at === last ? still + 1 : 0;
    last = at;
  }
};
if (phone) await touch(100, 85, 8); else await wheel(3000, 4000);
await settled();
const stopped = await js(rel);
const pulled = Date.now() / 1000;
if (phone) await touch(250, 15, 30); else await wheel(800, 1500);
await settled();
const after = await js(rel);
await send("Page.stopScreencast");
await send("Emulation.setCPUThrottlingRate", { rate: 1 });

// The row of the view where the red line shows in a frame, or -1.
const H0 = Math.ceil(view[0]), H1 = Math.floor(view[1]);
function redRow(png) {
  const raw = execFileSync("ffmpeg", ["-loglevel", "error", "-i", "pipe:0", "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"], { input: png, maxBuffer: 1 << 26 });
  const w = raw.length / 3 / H, x0 = Math.round(w / 2 - 135), x1 = Math.round(w / 2 + 135);
  for (let y = H0; y < H1; y++) {
    let red = 0;
    for (let x = x0; x < x1; x++) { const i = (y * w + x) * 3; if (raw[i] > 200 && raw[i + 1] < 70 && raw[i + 2] < 70) red++; }
    if (red > 200) return y;
  }
  return -1;
}
const fling = frames.filter((f) => f.t < pulled).map((f) => redRow(f.data));
const pull = frames.filter((f) => f.t >= pulled).map((f) => redRow(f.data));
const shown = fling.filter((y) => y >= 0);
let turns = 0;
for (let i = 2; i < shown.length; i++) if (Math.sign(shown[i] - shown[i - 1]) * Math.sign(shown[i - 1] - shown[i - 2]) < 0) turns++;
console.log(`${how}: the view's top less the page's: 1200 before the fling, ${stopped} after it, ${after} after the pull`);
console.log(`${how}: ${fling.length} frames of the fling; ${shown.length} show the history, at rows ${shown.join(" ") || "-"}; it turned back ${turns} times`);
console.log(`${how}: ${pull.length} frames of the fresh pull; ${pull.filter((y) => y >= 0).length} show the history`);

fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(out, { recursive: true });
frames.forEach((f, i) => fs.writeFileSync(path.join(out, `${String(i).padStart(3, "0")}.png`), f.data));
const ff = (...a) => execFileSync("ffmpeg", ["-loglevel", "error", "-y", ...a]);
const cols = 12, rows = Math.ceil(frames.length / cols);
ff("-framerate", "1", "-i", path.join(out, "%03d.png"), "-vf", `scale=${phone ? 130 : 320}:-1,tile=${cols}x${rows}:padding=4:color=white`, "-frames:v", "1", `${out}-strip.png`);
ff("-framerate", "30", "-i", path.join(out, "%03d.png"), "-pix_fmt", "yuv420p", "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2", `${out}.mp4`);
process.exit(!inCard.length && shown.length === 0 && Math.abs(stopped) <= 2 && pull.some((y) => y >= 0) ? 0 : 1);
