// Opens one chat of a test brain's face in headless Chromium at WIDTH px,
// and prints what its log draws against what its context holds: how many
// entries the context has and how many the log drew, which of the WORDS
// show, the lines saying something could not be drawn, and what the page
// threw. Screenshots the log to SHOT. With BREAK, drawing words or a
// compaction's carry that hold BREAK throws, injected through DevTools
// before the page loads, as a bug in one entry would. Exits 1 if the log drew fewer entries than the
// context holds, if any of the WORDS is not drawn, or, with BREAK, if no
// line says something could not be drawn.
//
//   node demos/log-crash/look.mjs PORT CHAT WIDTH SHOT [--break BREAK] WORDS...
import fs from "node:fs";
import path from "node:path";
import { spawn } from "node:child_process";

const args = process.argv.slice(2);
const at = args.indexOf("--break");
const sabotage = at === -1 ? null : args.splice(at, 2)[1];
const [port, chat, width, shot, ...words] = args;
const base = `http://127.0.0.1:${port}`;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// A live process's group: undefined once it is gone or only waits to be reaped.
const groupOf = (pid) => {
  try {
    const [state, , group] = fs.readFileSync(`/proc/${pid}/stat`, "utf8").split(") ")[1].split(" ");
    return state === "Z" ? undefined : Number(group);
  } catch { return undefined; }
};

const cache = path.join(process.env.HOME, ".cache/ms-playwright");
const build = process.env.CHROME ? undefined : fs.readdirSync(cache).filter((d) => /^chromium-\d+$/.test(d)).sort((a, b) => b.split("-")[1] - a.split("-")[1])[0];
const profile = fs.mkdtempSync(path.join(path.dirname(shot), "chrome-"));
const phone = +width < 600, height = phone ? 844 : 1000;
const proc = spawn(process.env.CHROME ?? path.join(cache, build, "chrome-linux64/chrome"), [
  "--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`,
  "--no-first-run", "--password-store=basic", "--hide-scrollbars", `--window-size=${width},${height}`, "about:blank",
], { stdio: "ignore", detached: true }); // its own group, so its helpers end with it
const portFile = path.join(profile, "DevToolsActivePort");
for (let i = 0; i < 100 && !fs.existsSync(portFile); i++) await sleep(100);
const devtools = fs.readFileSync(portFile, "utf8").split("\n")[0];
const tab = (await (await fetch(`http://127.0.0.1:${devtools}/json/list`)).json()).find((x) => x.type === "page");
const ws = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((r) => { ws.onopen = r; });
let next = 0;
const waiting = new Map(), threw = [];
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.id) { waiting.get(d.id)(d); waiting.delete(d.id); }
  else if (d.method === "Runtime.exceptionThrown") threw.push((d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text).split("\n")[0]);
};
const send = (method, params = {}) => new Promise((r) => { const id = ++next; waiting.set(id, r); ws.send(JSON.stringify({ id, method, params })); });
const ev = async (expression) => (await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true })).result?.result?.value;

await send("Runtime.enable");
if (sabotage) {
  await send("Page.enable");
  await send("Page.addScriptToEvaluateOnNewDocument", { source: `{
    for (const how of ["append", "before"]) {
      const real = Element.prototype[how];
      Element.prototype[how] = function (...nodes) {
        if (nodes.some((n) => (n?.classList?.contains("bubble") || n?.matches?.(".fold.one")) && n.textContent.includes(${JSON.stringify(sabotage)}))) throw new Error("injected: drawing these words fails");
        return real.apply(this, nodes);
      };
    }
  }` });
}
await send("Emulation.setDeviceMetricsOverride", { width: +width, height, deviceScaleFactor: 2, mobile: phone });
await send("Page.navigate", { url: `${base}/#${chat}` });
for (let i = 0; i < 60; i++) {
  await sleep(500);
  if (await ev(`document.querySelectorAll("#panel .log .chunk").length > 0 && !document.querySelector("#panel .pane.loading")`)) break;
}
await sleep(1500);

const view = await (await fetch(`${base}/view`)).json();
const task = Object.values(view.rows).map((r) => r.Task).find((t) => t?.id === chat);
const { entries: context } = await (await fetch(`${base}/context/${task.head}?after=`)).json();
const seen = await ev(`(() => {
  const log = document.querySelector("#panel .log"), text = log.innerText;
  return {
    drawn: log.querySelectorAll(":scope > .chunk[data-entry]").length,
    words: ${JSON.stringify(words)}.map((w) => [w, text.includes(w)]),
    broken: [...log.querySelectorAll(".card.ended")].map((c) => c.textContent).filter((t) => t.includes("could not be drawn")),
  };
})()`);
await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: false }).then((r) => fs.writeFileSync(shot, Buffer.from(r.result.data, "base64")));
// Its renderer and GPU helpers outlive it and write into its profile, so
// the whole group goes, and the profile once nothing is left to write.
const exited = new Promise((r) => proc.once("exit", r));
process.kill(-proc.pid, "SIGKILL");
await exited;
for (let i = 0; i < 200 && fs.readdirSync("/proc").some((p) => /^\d+$/.test(p) && groupOf(p) === proc.pid); i++) await sleep(50);
fs.rmSync(profile, { recursive: true, force: true, maxRetries: 20 });

console.log(`${width} px: the context holds ${context.length} entries; the log drew ${seen.drawn}`);
for (const [w, shown] of seen.words) console.log(`  ${shown ? "drawn  " : "MISSING"} ${JSON.stringify(w)}`);
for (const b of seen.broken) console.log(`  line: ${b}`);
for (const t of threw) console.log(`  the page threw: ${t}`);
console.log(`  screenshot ${shot}`);
process.exit(seen.words.every(([, shown]) => shown) && seen.drawn === context.length && (!sabotage || seen.broken.length > 0) ? 0 : 1);
