// node scroll.mjs PORT PAGED PLAIN touch|wheel|clicks OUT [BRAIN]
// The chat and its page as one scroll, measured frame by frame. Opens the
// face at PORT in a headless Chromium (a 412x915 phone for `touch`, a
// 1280x900 desktop for `wheel`), or for `clicks` a Chromium window on the X
// display $DISPLAY, wheeled by real X button clicks (xdotool), which reach
// the page as a real wheel's do, in the browser's runs of ticks, as CDP's
// wheel events do not; on chat PAGED (a long history, then a long
// page), and plays each scene below, recording every frame the view's top
// less the page's top (`rel`: 0 at the page's top, negative in the history)
// and the blob's scale. Prints a line per scene, PASS or FAIL with its
// numbers, and writes each scene's frames as a strip, OUT/SCENE.png. Exits
// 1 if a scene failed. SCENES=a,b plays only those.
//
// The scenes, for a finger (touch) or a wheel:
//   up-stop     a fling up from 1200 px down the page stops at its top;
//   up-again    a second fling, from there, carries on into the history;
//   mx          (wheel) a long stream of ticks slowing down, a free-spinning
//               wheel's, reaches the top and holds there, and ticks coming
//               faster again in the same stream (a flick of the spinning
//               wheel) carry on: CDP cannot spin a real wheel, so this is
//               approximate;
//   slow-up     (wheel) slow ticks up land the view on the top, and a scroll
//               down after it stays where it went;
//   gesture     (wheel) one smooth wheel gesture up from 1200 px stops at the
//               top, and a second one carries on;
//   down        a fling down from 1500 px up the history carries past the
//               page's top and on into the page (the wheel's to its end);
//   mid-down    a fling down from halfway down the page: the view only ever
//               moves down, and the blob never shrinks back;
//   keys        (wheel) End from the history goes to the page's end, PageUp
//               goes up a screen, Home to the chat's start;
//   earlier     jumping into the history, as its earlier entries draw, the
//               entry in view stays where it is;
//   live        at pixel ratios 2.625, 1.5 and 1, PLAIN, a chat with no
//               page, at its end while BRAIN's scripted model streams a long
//               reply: the view keeps to the end; then PAGED, at the page's
//               end while its history grows: the view stays at the end; and
//               what he reads (the log, the page) never moves one way in the
//               view and then back, by even a hundredth of a pixel.
// First it lists the scroll, wheel and touch listeners the page's scripts
// add, and, during every scene, the changes any of them made to the page
// while it ran (none may).
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const [port, paged, plain, how, out, brain = "one-scroll"] = process.argv.slice(2);
const phone = how === "touch", clicks = how === "clicks", W = phone ? 412 : 1280, H = phone ? 915 : 900;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const cache = path.join(os.homedir(), ".cache/ms-playwright");
const build = fs.readdirSync(cache).filter((d) => d.startsWith("chromium-")).sort((a, b) => Number(b.split("-")[1]) - Number(a.split("-")[1]))[0];
const profile = path.resolve(`${out}-chromium`);
fs.mkdirSync(profile, { recursive: true });
const proc = spawn(process.env.CHROME ?? path.join(cache, build, "chrome-linux64/chrome"), [
  ...(clicks ? ["--window-position=0,0"] : ["--headless=new"]), "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--hide-scrollbars",
  "--password-store=basic", `--window-size=${W},${H}`, "about:blank",
], { stdio: "ignore" });
process.on("exit", () => { proc.kill(); fs.rmSync(profile, { recursive: true, force: true, maxRetries: 20 }); });
let devtools;
for (let i = 0; i < 300 && !devtools; i++) {
  // Chromium writes the file once it listens.
  if (fs.existsSync(path.join(profile, "DevToolsActivePort"))) devtools = fs.readFileSync(path.join(profile, "DevToolsActivePort"), "utf8").split("\n")[0];
  if (!devtools) await sleep(100);
}
let tab;
for (let i = 0; i < 100 && !tab; i++) {
  tab = (await (await fetch(`http://127.0.0.1:${devtools}/json/list`)).json()).find((t) => t.type === "page");
  if (!tab) await sleep(100);
}
const ws = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let n = 0, frames = null;
const waiting = new Map();
const send = (method, params = {}) => new Promise((r) => { const id = ++n; waiting.set(id, r); ws.send(JSON.stringify({ id, method, params })); })
  .then((m) => { if (m.error) throw new Error(`${method}: ${m.error.message}`); return m.result; });
ws.onmessage = (e) => {
  const m = JSON.parse(e.data);
  if (m.id && waiting.has(m.id)) { waiting.get(m.id)(m); waiting.delete(m.id); }
  if (m.method === "Page.screencastFrame") {
    frames?.push(Buffer.from(m.params.data, "base64"));
    send("Page.screencastFrameAck", { sessionId: m.params.sessionId });
  }
};
const js = async (x) => {
  const r = await send("Runtime.evaluate", { expression: x, returnByValue: true, awaitPromise: true });
  if (r.exceptionDetails) throw new Error(`${x.slice(0, 80)}: ${r.exceptionDetails.exception?.description ?? r.exceptionDetails.text}`);
  return r.result.value;
};
const until = async (what, x) => {
  for (let i = 0; i < 300; i++) { if (await js(x)) return; await sleep(100); }
  console.error(`waited 30 s for ${what}`); process.exit(1);
};

await send("Emulation.setDeviceMetricsOverride", { width: W, height: H, deviceScaleFactor: phone ? 2.625 : 1, mobile: phone });
if (phone) await send("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
await send("Page.enable");
// Every scroll, wheel and touch listener the page's scripts add, each run
// through a wrapper that keeps what it changed in the page while it ran: the
// mutations queued between just before its call and just after.
await send("Page.addScriptToEvaluateOnNewDocument", { source: `(() => {
  const add = EventTarget.prototype.addEventListener, kept = window.scrollListeners = [], wrote = window.listenerWrites = [];
  let seen;
  const watch = () => { seen = new MutationObserver(() => {}); seen.observe(document, { subtree: true, attributes: true, childList: true, characterData: true }); };
  EventTarget.prototype.addEventListener = function (type, f, o) {
    if (!/^(scroll|wheel|mousewheel|touch)/.test(type) || typeof f !== "function") return add.call(this, type, f, o);
    kept.push({ type, target: this, passive: typeof o === "object" && !!o?.passive });
    const g = function (e) {
      if (!seen) watch();
      seen.takeRecords();
      try { return f.call(this, e); } finally { for (const m of seen.takeRecords()) wrote.push(type + ": " + m.type + " " + (m.attributeName ?? "")); }
    };
    return add.call(this, type, g, o);
  };
})()` });
await send("Page.navigate", { url: `http://127.0.0.1:${port}/` });
await until("the page to link to the brain", `document.querySelector("#link")?.className === ""`);
const open = async (chat) => {
  await js(`location.hash = ${JSON.stringify(chat)}`);
  await until("the chat", `document.querySelector(".log")?.children.length > 0`);
  await sleep(2500);
};
await open(paged);
await until("the page", `!!document.querySelector(".sheet h2")`);
const listeners = await js(`(() => {
  const panel = document.querySelector("#panel");
  const name = (t) => t === window ? "window" : t === document ? "document" : t.tagName.toLowerCase() + (t.classList?.length ? "." + [...t.classList].join(".") : "");
  return window.scrollListeners.map((l) => l.type + " on " + name(l.target) + (l.passive ? " (passive)" : "") + (l.target instanceof Node && panel.contains(l.target) ? " in the card" : ""));
})()`);
console.log(`${how}: scroll, wheel and touch listeners: ${listeners.join(", ") || "none"}`);
// The history's bottom, a red line.
await js(`document.head.append(Object.assign(document.createElement("style"), { textContent: ".log { border-bottom: 8px solid #f00 !important; }" }))`);

// The view's top less the page's top, through every scroll the chat has.
const REL = `(() => { const v = document.querySelector(".pane > .scroll"), h = document.querySelector(".sheet");
  return Math.round(v.getBoundingClientRect().top - h.getBoundingClientRect().top) + 0; })()`;
const rel = () => js(REL);
// Puts the view's top `r` below the page's top: the chat's scroll first,
// then, where the page scrolls on its own, the page's.
const at = async (r) => {
  await js(`(() => { const v = document.querySelector(".pane > .scroll"), h = document.querySelector(".sheet"), inner = [...v.querySelectorAll(".leaf")];
    for (const s of inner) s.scrollTop = 0;
    for (const s of [v, ...inner]) s.scrollTop += h.getBoundingClientRect().top - v.getBoundingClientRect().top + ${r}; })()`);
  await sleep(400);
  // Until the page has drawn what the jump brought into view.
  await js(`new Promise((r) => requestIdleCallback(r, { timeout: 3000 }))`);
};
// The page's end: `rel` with every scroll at its bottom.
const toEnd = `(() => { const v = document.querySelector(".pane > .scroll"); for (const s of [v, ...v.querySelectorAll(".leaf")]) s.scrollTop = s.scrollHeight; })()`;
await js(toEnd);
await sleep(400);
const bottom = await rel();
console.log(`${how}: the page's end is at rel ${bottom}`);
// Every frame's rel and blob scale while `f` runs and the scroll settles.
await js(`window.track = []; (function tick() { const d = document.querySelector(".dock"), m = getComputedStyle(d).transform.match(/matrix\\(([^,]+)/);
  if (window.tracking) window.track.push([${REL}, m ? +(+m[1]).toFixed(3) : 1]); requestAnimationFrame(tick); })()`);
const settle = async () => {
  for (let last, still = 0, i = 0; still < 6 && i < 100; i++, await sleep(100)) { const r = await rel(); still = r === last ? still + 1 : 0; last = r; }
};
const results = [];
fs.mkdirSync(out, { recursive: true });
const only = process.env.SCENES?.split(",");
async function scene(name, f, judge) {
  if (only && !only.includes(name)) return;
  await js(`window.listenerWrites.length = 0`);
  frames = [];
  await send("Page.startScreencast", { format: "png", maxWidth: W, maxHeight: H, everyNthFrame: 1 });
  await js(`window.track = []; window.tracking = true`);
  const facts = (await f()) ?? {};
  await settle();
  await js(`window.tracking = false`);
  await send("Page.stopScreencast");
  const track = await js(`window.track`), path_ = track.map((t) => t[0]), scale = track.map((t) => t[1]);
  const steps = path_.slice(1).map((p, i) => Math.sign(p - path_[i])).filter((s) => s);
  let reversals = 0;
  for (let i = 1; i < steps.length; i++) if (steps[i] !== steps[i - 1]) reversals++;
  const m = { from: path_[0], to: await rel(), min: Math.min(...path_), max: Math.max(...path_), reversals, frames: path_.length,
    shrinks: scale.slice(1).filter((s, i) => s < scale[i] - 0.01).length, writes: (await js(`window.listenerWrites.length`)), ...facts };
  const [ok, said] = judge(m);
  const pass = ok && m.writes === 0;
  results.push(pass);
  console.log(`${how} ${name}: ${pass ? "PASS" : "FAIL"} ${said}; rel from ${m.from} to ${m.to}, min ${m.min}, max ${m.max}, ${m.reversals} reversals, blob shrank on ${m.shrinks} of ${m.frames} frames, ${m.writes} writes by listeners`);
  strip(name, frames);
  frames = null;
}
function strip(name, shot) {
  if (!shot.length) return;
  const dir = path.join(out, `${name}.frames`);
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir);
  const keep = shot.filter((_, i) => i % Math.ceil(shot.length / 48) === 0);
  keep.forEach((f, i) => fs.writeFileSync(path.join(dir, `${String(i).padStart(3, "0")}.png`), f));
  const rows = Math.ceil(keep.length / 12);
  execFileSync("ffmpeg", ["-loglevel", "error", "-y", "-framerate", "1", "-i", path.join(dir, "%03d.png"), "-vf",
    `scale=${phone ? 130 : 320}:-1,tile=12x${rows}:padding=4:color=white`, "-frames:v", "1", path.join(out, `${name}.png`)]);
  fs.rmSync(dir, { recursive: true, force: true });
}

// A finger from Y, MOVES moves of STEP px, one a frame by their times.
const touch = async (y, step, moves) => {
  const t0 = Date.now() / 1000, at_ = (i) => ({ timestamp: t0 + i / 60 });
  await send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: W / 2, y }], ...at_(0) });
  for (let i = 1; i <= moves; i++) { await send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: W / 2, y: (y += step) }], ...at_(i) }); await sleep(16); }
  await send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [], ...at_(moves) });
};
// Wheel ticks every DT ms, each DELTA px (negative: up), DELTA scaled by
// DECAY each tick.
// Each tick carries the time it was meant for, so the page sees the cadence
// however late a busy machine delivers it.
// By X clicks, a click (120 px) each time the ticks have added up to one,
// sent in runs of clicks at one spacing (to 10 ms), since xdotool takes
// about 100 ms over each command but keeps a run's spacing.
const wheels = async (count, dt, delta, decay = 1) => {
  if (clicks) {
    const at_ = [], button = delta < 0 ? 4 : 5;
    for (let i = 0, sum = 0; i < count; i++, delta *= decay) for (sum += Math.abs(delta); sum >= 120; sum -= 120) at_.push(i * dt);
    const steps = ["mousemove", W / 2, H / 2];
    for (let i = 0; i < at_.length;) {
      const gap = Math.max(1, Math.round(((at_[i + 1] ?? at_[i] + dt) - at_[i]) / 10) * 10);
      let n = 1;
      while (i + n < at_.length && Math.round(((at_[i + n + 1] ?? at_[i + n] + dt) - at_[i + n]) / 10) * 10 === gap) n++;
      steps.push("click", "--repeat", n, "--delay", gap, button);
      i += n;
    }
    execFileSync("xdotool", steps.map(String));
    return;
  }
  const t0 = Date.now() / 1000;
  for (let i = 0; i < count; i++) {
    send("Input.dispatchMouseEvent", { type: "mouseWheel", x: W / 2, y: H / 2, deltaX: 0, deltaY: Math.round(delta), timestamp: t0 + i * dt / 1000 });
    delta *= decay;
    await sleep(dt);
  }
};
const gesture = (yDistance, speed) => send("Input.synthesizeScrollGesture", { x: W / 2, y: H / 2, yDistance, speed, gestureSourceType: "mouse" });
const near = (a, b, d = 2) => Math.abs(a - b) <= d;

const flingUp = () => (phone ? touch(150, 85, 8) : wheels(30, 16, -100));
await scene("up-stop", async () => { await at(1200); await js(`window.track = []`); await flingUp(); },
  (m) => [near(m.to, 0) && m.min >= -2, "stops at the page's top"]);
await sleep(300);
await scene("up-again", async () => { await flingUp(); }, (m) => [m.to < -300, "carries on into the history"]);
if (!phone) {
  // About 1700 px of ticks slowing from 60 to 16 px, then, without a pause,
  // a flick: ticks of 120 px.
  await scene("mx", async () => {
    await at(1200); await js(`window.track = []`);
    await wheels(140, 16, -60, 0.99);
    const held = await rel();
    await wheels(20, 16, -120);
    return { held };
  }, (m) => [near(m.held, 0) && m.to < -300, `held at ${m.held} while the wheel spun, then carried on`]);
  // Ticks up a third of a second apart, each glide over before the next:
  // the tick that would pass is held and the view goes the rest of the way,
  // and a scroll down a second later is not pulled back.
  await scene("slow-up", async () => {
    await at(550); await js(`window.track = []`);
    await wheels(8, 330, -120);
    await sleep(1000);
    const held = await rel();
    await js(`document.querySelector(".pane > .scroll").scrollBy({ top: 400, behavior: "instant" })`);
    await sleep(1500);
    return { held, after: await rel() };
  }, (m) => [near(m.held, 0) && near(m.after, m.held + 400), `held at ${m.held}, and a scroll 400 px down after it rests at ${m.after}`]);
  if (!clicks) await scene("gesture", async () => {
    await at(1200); await js(`window.track = []`);
    await gesture(3000, 4000);
    await settle();
    const stopped = await rel();
    await sleep(300);
    await gesture(800, 1500);
    return { stopped };
  }, (m) => [near(m.stopped, 0) && m.to < -300, `stopped at ${m.stopped}, then the second gesture carried on`]);
}
await scene("down", async () => {
  await at(-1500); await js(`window.track = []`);
  if (phone) await touch(650, -60, 8); else await wheels(Math.ceil((bottom + 1700) / 100), 16, 100);
}, (m) => [phone ? m.to > 300 : near(m.to, bottom), phone ? "carries on into the page" : `reaches the page's end, ${bottom}`]);
await scene("mid-down", async () => {
  await at(Math.round(bottom / 2)); await js(`window.track = []`);
  if (phone) await touch(650, -60, 8); else await wheels(Math.ceil(bottom / 200) + 5, 16, 100);
}, (m) => [m.reversals === 0 && m.shrinks === 0 && m.to > m.from, "only ever moves down, the blob never shrinking"]);
if (!phone && !clicks) {
  await scene("keys", async () => {
    await at(-2000);
    await send("Input.dispatchMouseEvent", { type: "mousePressed", x: W / 2, y: 200, button: "left", clickCount: 1 });
    await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: W / 2, y: 200, button: "left", clickCount: 1 });
    const key = async (k, code) => { for (const type of ["rawKeyDown", "keyUp"]) await send("Input.dispatchKeyEvent", { type, key: k, code: k, windowsVirtualKeyCode: code }); await settle(); return rel(); };
    const end = await key("End", 35), pageUp = await key("PageUp", 33);
    // Home reaches the chat's start as it was, above which earlier entries
    // then draw, keeping the view where it is.
    const start = await js(`${REL} - document.querySelector(".pane > .scroll").scrollTop`);
    await key("Home", 36);
    return { end, pageUp, home: (await js(`Math.min(...window.track.map((t) => t[0]))`)) <= start + 1 };
  }, (m) => [near(m.end, bottom) && m.pageUp < m.end - 300 && m.home, `End took it to ${m.end}, PageUp to ${m.pageUp}, Home ${m.home ? "to" : "short of"} the chat's start`]);
}
await scene("earlier", async () => {
  await at(-3000);
  await js(`window.watched = document.elementFromPoint(${W / 2}, document.querySelector(".pane > .scroll").getBoundingClientRect().top + ${H / 2})`);
  const y0 = await js(`Math.round(window.watched.getBoundingClientRect().top)`);
  await sleep(2000);
  const y1 = await js(`window.watched.isConnected ? Math.round(window.watched.getBoundingClientRect().top) : null`);
  return { moved: y1 === null ? "gone" : y1 - y0 };
}, (m) => [m.moved === 0, `the entry in view moved ${m.moved} px`]);
await scene("live", async () => {
  const say = (chat) => execFileSync("node", ["dev/drive.mjs", "say", "--brain", brain, chat, "slow 60 long 60"]);
  // Every frame, where what he reads is in the view (with no page the log's
  // top, which only ever goes up; at the page's end the page's top, which
  // stays), and the view's distance from the end, while the reply streams.
  const watch = async (chat, ref) => {
    await js(`window.seen = []; window.watching = true; (function g() { if (!window.watching) return;
      const v = document.querySelector(".pane > .scroll"), r = document.querySelector(${JSON.stringify(ref)});
      window.seen.push([r.getBoundingClientRect().top - v.getBoundingClientRect().top, v.scrollHeight - v.clientHeight - v.scrollTop]);
      requestAnimationFrame(g); })()`);
    const before = await js(`document.querySelector(".log").scrollHeight`);
    say(chat);
    await sleep(6000);
    await js(`window.watching = false`);
    const grew = (await js(`document.querySelector(".log").scrollHeight`)) - before, seen = await js(`window.seen`);
    const steps = seen.slice(1).map(([y], i) => y - seen[i][0]).filter((d) => Math.abs(d) > 0.01).map(Math.sign);
    return { grew, gap: Math.max(...seen.map(([, g]) => g)), reversals: steps.slice(1).filter((s, i) => s !== steps[i]).length };
  };
  // At each of a phone's, a laptop's and a plain screen's pixel ratios.
  const runs = [];
  for (const dpr of [2.625, 1.5, 1]) {
    await send("Emulation.setDeviceMetricsOverride", { width: W, height: H, deviceScaleFactor: dpr, mobile: phone });
    await open(plain);
    await js(`document.querySelector(".pane > .scroll").scrollTop = 1e9`);
    await sleep(500);
    runs.push({ dpr, page: false, ...await watch(plain, ".log") });
    await open(paged);
    await js(toEnd);
    await sleep(500);
    runs.push({ dpr, page: true, ...await watch(paged, ".sheet") });
  }
  await send("Emulation.setDeviceMetricsOverride", { width: W, height: H, deviceScaleFactor: phone ? 2.625 : 1, mobile: phone });
  return { runs };
}, (m) => [m.runs.every((r) => r.grew > 200 && r.gap <= 1 && r.reversals === 0), m.runs.map((r) =>
  `at DPR ${r.dpr} ${r.page ? "at the page's end" : "with no page"} the log grew ${r.grew} px, the view was at most ${r.gap.toFixed(2)} px from the end and what he reads reversed ${r.reversals} times`).join("; ")]);
process.exit(results.every(Boolean) ? 0 : 1);
