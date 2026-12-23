#!/usr/bin/env node
// Whether a blob's compaction dots stay on its outline, frame by frame.
//
//   node demos/app-perf/pips.mjs [--base REF] [--bar PX]
//
// One headless Chromium draws a chat's blob as its log's dock does (128 px,
// six compactions, Max's microphone offered) and a map node with six, from
// the working tree's crates/face-web/src/page/blobs.js and from REF's
// (default the merge base with origin/main), on a phone (390x844 at DPR 2,
// CPU 4x slower) and a desktop (1920x1080). It walks the chat's blob
// through what Max sees: running with Stop shown, Interrupt joining it when
// his words wait unread, stopped on his turn, dictating with his voice
// swelling the microphone, docked small by the scroll (controls kept
// legible) and back; and zooms the map's camera in and out.
//
// Every time a blob canvas is drawn, it reads what went to the GPU: each
// blob's balls, as the fragment shader melts them into the outline it
// draws, and each dot's place. A dot belongs on the track, the outline
// offset outward by LEVEL blob units; its error is how far the field at the
// dot is from LEVEL, in device px, against the blob nearest it. It prints,
// per step, the draws seen, the dots drawn against those expected, and the
// largest error; it fails if the working tree's error passes PX (default 1)
// or a dot is missing, anywhere.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { DESKTOP, evaluate, launch, PHONE, tabIn, wait } from "./chromium.mjs";

const here = path.dirname(new URL(import.meta.url).pathname), repo = path.resolve(here, "../..");
const args = process.argv.slice(2);
const opt = (name, dflt) => { const i = args.indexOf(name); return i < 0 ? dflt : args[i + 1]; };
const git = (...a) => execFileSync("git", ["-C", repo, ...a], { encoding: "utf8" });
const base = opt("--base", null) ?? git("merge-base", "HEAD", "origin/main").trim();
const bar = +opt("--bar", 1);
const FILE = "crates/face-web/src/page/blobs.js";
const versions = { tree: fs.readFileSync(path.join(repo, FILE), "utf8"), [base.slice(0, 10)]: git("show", `${base}:${FILE}`) };

// blobs.js's SPAN and the track's level (TRACK_LEVEL), and the floats of a
// blob's instance that hold its balls: the centre's radius, then each
// satellite's and control's x, y, r.
const SPAN = 1.45, LEVEL = .05 + 8 * 2 * SPAN / 260, K = .22, INST = 56, BALLS = [8, 12, 16, 48, 52];

// What each draw sent, checked as it goes: per step, the draws, the dots
// drawn and expected, and the largest error.
const PROBE = `(() => {
  const G = WebGL2RenderingContext.prototype, use = G.useProgram, data = G.bufferData, kinds = new WeakMap();
  let current = null, blobs = null, step = null;
  window.__step = "load"; window.__steps = {};
  const field = (b, x, y) => {
    let f = Math.hypot(x, y) - b[4];
    for (const k of ${JSON.stringify(BALLS)}) {
      const r = b[k + 2];
      if (r < .005) continue;
      const d = Math.hypot(x - b[k], y - b[k + 1]) - r, h = Math.max(${K} - Math.abs(f - d), 0) / ${K};
      f = Math.min(f, d) - h * h * ${K} * .25;
    }
    return f;
  };
  G.useProgram = function (p) {
    if (!kinds.has(p)) kinds.set(p, this.getAttachedShaders(p).map((s) => this.getShaderSource(s)).join("").includes("in vec4 dot;") ? "dots" : "other");
    current = kinds.get(p);
    return use.call(this, p);
  };
  G.clear = ((clear) => function (b) {
    blobs = null; step = \`\${window.__step}, the \${this.canvas.parentElement.parentElement.id}\`;
    window.__steps[step] ??= { draws: 0, dots: 0, expect: 0, worst: 0 };
    return clear.call(this, b);
  })(G.clear);
  G.bufferData = function (target, src, usage) {
    if (usage === this.STREAM_DRAW && current !== "dots" && blobs === null) {
      blobs = Float32Array.from(src);
      const s = window.__steps[step];
      s.draws++; s.expect += 6 * blobs.length / ${INST}; // one blob a canvas, six dots each
    }
    if (usage === this.STREAM_DRAW && current === "dots") {
      const s = window.__steps[step];
      for (let d = 0; d < src.length; d += 4) {
        let best = Infinity;
        for (let o = 0; o < blobs.length; o += ${INST}) {
          const size = blobs[o + 2], unit = size / ${2 * SPAN};
          const f = field(blobs.subarray(o, o + ${INST}), (src[d] - blobs[o] - size / 2) / unit, (src[d + 1] - blobs[o + 1] - size / 2) / unit);
          const err = Math.abs(f - ${LEVEL}) * unit;
          if (err < best) best = err;
        }
        s.dots++; s.worst = Math.max(s.worst, best);
      }
    }
    return data.call(this, target, src, usage);
  };
})()`;

const ORIGIN = "https://pips.test";
const PAGE = `<!doctype html><meta name="viewport" content="width=device-width">
<style>body { margin: 0; background: #faf9f5; --serif: Georgia, serif } #chat, #map { position: relative; width: 340px; height: 300px }
#chat { display: flex; align-items: center; justify-content: center }</style>
<div id="chat"></div><div id="map"></div>
<script type="module">
import { layer, session } from "./blobs.js";
const chat = session("streaming"), node = session("brain");
chat.dress("O", false, 6); node.dress("E", false, 6);
const docked = layer(document.getElementById("chat")), map = layer(document.getElementById("map"));
document.getElementById("chat").append(docked.add(128, chat));
map.camera(170, 150, 1); map.put(64, node).at(0, 0);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// Each step: what it does, then a second and a half of it.
const steps = [
  ["running, Stop shown", () => chat.offer(["max", "stop"])],
  ["Interrupt joins Stop", () => chat.offer(["max", "stop", "interrupt"])],
  ["Interrupt goes", () => chat.offer(["max", "stop"])],
  ["stopped: Max's turn", () => { chat.set("max"); chat.offer(["max"]); }],
  ["Interrupt on Max's turn", () => chat.offer(["max", "interrupt"])],
  ["dictating, voice swelling", async () => { chat.offer(["max"]); for (let k = 0; k < 40; k++) { chat.hear(.5 + .5 * Math.sin(k / 2)); await sleep(50); } chat.hear(null); }],
  ["running again, docked small", async () => { chat.set("streaming"); chat.offer(["max", "stop"]); for (let k = 0; k <= 12; k++) { chat.scaled(1 - k / 12 * (1 - 96 / 128)); await sleep(60); } }],
  ["undocked", async () => { for (let k = 12; k >= 0; k--) { chat.scaled(1 - k / 12 * (1 - 96 / 128)); await sleep(60); } }],
  ["map zoomed in and out", async () => { for (let k = 0; k <= 30; k++) { map.camera(170, 150, 1 + Math.sin(k / 30 * Math.PI) * 1.5); await sleep(40); } }],
];
window.run = async () => {
  for (const [name, act] of steps) { window.__step = name; await act(); await sleep(1500); }
  return window.__steps;
};
window.ready = true;
</script>`;

const browser = await launch(here);
const { send, listeners } = browser;
async function walk(dev, code) {
  const { browserContextId } = await send("Target.createBrowserContext", { disposeOnDetach: true });
  const t = await tabIn(browser, browserContextId, dev, PROBE);
  listeners.add((msg) => {
    if (msg.sessionId !== t.s || msg.method !== "Fetch.requestPaused") return;
    const { requestId, request } = msg.params, p = new URL(request.url).pathname;
    const [body, type] = p === "/blobs.js" ? [code, "text/javascript"] : /^\/icons[\w-]*\.js$/.test(p) ? [fs.readFileSync(path.join(repo, path.dirname(FILE), p), "utf8"), "text/javascript"] : [PAGE, "text/html"];
    t.S("Fetch.fulfillRequest", { requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: type }], body: Buffer.from(body).toString("base64") });
  });
  await t.S("Fetch.enable", { patterns: [{ urlPattern: `${ORIGIN}/*` }] });
  await t.S("Page.navigate", { url: `${ORIGIN}/` });
  while (!(await evaluate(t.S, "!!window.ready").catch(() => false))) await wait(100);
  await wait(1000);
  const steps = await evaluate(t.S, "run()");
  for (const e of t.errors) console.log(`    page error: ${e}`);
  await send("Target.closeTarget", { targetId: t.targetId });
  return steps;
}

let failed = false;
for (const dev of [PHONE, DESKTOP]) {
  console.log(dev.name);
  for (const [name, code] of Object.entries(versions)) {
    const steps = await walk(dev, code);
    let bad = false;
    for (const [step, s] of Object.entries(steps)) {
      const wrong = s.worst > bar || s.dots < s.expect;
      bad ||= wrong;
      console.log(`  ${name}: ${step}: ${s.draws} draws, ${s.dots} of ${s.expect} dots drawn, worst ${s.worst.toFixed(2)} device px off the track${wrong ? "  <- off" : ""}`);
    }
    if (name === "tree" && bad) failed = true;
    console.log(`  ${name}: ${bad ? "FAIL" : "PASS"}: every dot within ${bar} device px of the track in every draw`);
  }
}
browser.close();
process.exit(failed ? 1 : 0);
