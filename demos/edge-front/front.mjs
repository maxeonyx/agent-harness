// Does the browser's `.front()` (Target.activateTarget) show Max a tab in his
// own Edge? Through the keeper installed on his PC, a client of PROFILE
// (default Kibra's) opens a tab in the background, brings it to the front,
// and reads the foreground window in Max's desktop session
// before and after; then closes the tab. The keeper raises the window when Max
// has been idle 10 s, and only flashes it otherwise. The demo runs only when he
// has been idle for 5 minutes (ANYWAY=1 to run it regardless).
//
//   node demos/edge-front/front.mjs [SSH-HOST]     (default winhost)
import { spawn, execFileSync } from "node:child_process";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";

const host = process.argv[2] ?? "winhost";
const profile = process.env.PROFILE ?? "kibratesfay9@gmail.com";
const url = "https://example.com/#harness-edge-front-demo";
const here = dirname(fileURLToPath(import.meta.url));
const ssh = ["-o", "BatchMode=yes", "-o", "LogLevel=ERROR"];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// One client: `ssh HOST harness-edge connect`, speaking NUL-ended JSON frames.
function client(name) {
  const relay = spawn("ssh", [...ssh, host, "harness-edge", "connect"], { stdio: ["pipe", "pipe", "ignore"] });
  let buffer = Buffer.alloc(0);
  let next = 1;
  const waiting = new Map();
  let welcomed;
  const welcome = new Promise((r) => (welcomed = r));
  relay.stdout.on("data", (chunk) => {
    buffer = Buffer.concat([buffer, chunk]);
    let end;
    while ((end = buffer.indexOf(0)) >= 0) {
      const frame = JSON.parse(buffer.subarray(0, end).toString());
      buffer = buffer.subarray(end + 1);
      if (welcomed) { welcomed(frame); welcomed = null; }
      else if (frame.id !== undefined) { waiting.get(frame.id)?.(frame); waiting.delete(frame.id); }
    }
  });
  const send = (frame) => relay.stdin.write(JSON.stringify(frame) + "\0");
  send({ client: `demo/edge-front/${name}`, profile });
  return {
    welcome,
    call(method, params = {}, sessionId) {
      const id = next++;
      send({ id, method, params, ...(sessionId && { sessionId }) });
      return new Promise((r) => waiting.set(id, r));
    },
    end: () => relay.stdin.end(),
  };
}

// What Max's desktop shows: the foreground window and his idle seconds.
function look() {
  const out = execFileSync("ssh", [...ssh, host, "powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "AppData/Local/harness-edge/session.ps1"]);
  return JSON.parse(out.toString().trim());
}

execFileSync("scp", [...ssh, "-q", `${here}/look.ps1`, `${here}/session.ps1`, `${host}:AppData/Local/harness-edge/`]);
const before = look();
console.log(`before: ${JSON.stringify(before)}`);
if (before.idle < 300 && !process.env.ANYWAY) {
  console.log("Max is at his desk: not raising a window over his work");
  process.exit(2);
}
const c = client("front");
console.log(`welcome: ${JSON.stringify(await c.welcome)}`);
const made = await c.call("Target.createTarget", { url, background: true });
if (made.error) { console.log(`no tab: ${made.error.message}`); process.exit(1); }
const tab = made.result.targetId;
await sleep(2000);
console.log(`opened in the background: ${JSON.stringify(look())}`);
const attached = await c.call("Target.attachToTarget", { targetId: tab, flatten: true });
const sessionId = attached.result.sessionId;
const fronted = await c.call("Target.activateTarget", { targetId: tab });
await sleep(1500);
console.log(`Target.activateTarget ${JSON.stringify(fronted.error ?? fronted.result)}: ${JSON.stringify(look())}`);
const visible = await c.call("Runtime.evaluate", { expression: "document.visibilityState + ' ' + document.hasFocus()", returnByValue: true }, sessionId);
console.log(`the page: ${visible.result?.result?.value}`);
await c.call("Target.closeTarget", { targetId: tab });
c.end();
await sleep(1500);
console.log(`after closing it: ${JSON.stringify(look())}`);
