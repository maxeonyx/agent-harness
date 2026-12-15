// Edge reopens Kibra's profile under a client that stays connected, and the
// client carries on: the keeper follows the profile's new browser context
// with no new Hello. Through the keeper installed on Max's PC, a Kibra
// client opens a tab; the demo closes every window of Kibra's profile (only
// if the profile shows no tab but its own, so none of Max's or another
// agent's goes); then the same client, and a new one, each open a tab and
// must get it, in their view, in a new context.
//
//   node demos/edge-rehello/run.mjs [SSH-HOST]     (default winhost)
//
// Exits non-zero if either client gets no tab after the reopen.
import { spawn, execFileSync } from "node:child_process";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";

const host = process.argv[2] ?? "winhost";
const profile = "kibratesfay9@gmail.com";
const url = "https://example.com/#harness-edge-rehello-demo";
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
  send({ client: `demo/edge-rehello/${name}`, profile });
  return {
    welcome,
    call(method, params = {}) {
      const id = next++;
      send({ id, method, params });
      return new Promise((r) => waiting.set(id, r));
    },
    end: () => relay.stdin.end(),
  };
}

const view = async (c) =>
  (await c.call("Target.getTargets")).result.targetInfos.filter((t) => t.type === "page");

// Opens a tab, waits for it in the client's view, and says its context.
async function open(c, who) {
  const made = await c.call("Target.createTarget", { url, background: true });
  if (made.error) {
    console.log(`${who}: no tab: ${made.error.message}`);
    return null;
  }
  const tab = made.result.targetId;
  for (const until = Date.now() + 10_000; Date.now() < until; await sleep(200)) {
    const info = (await view(c)).find((t) => t.targetId === tab);
    if (info) {
      console.log(`${who}: opened ${tab}, in its view, in browser context ${info.browserContextId}`);
      return info;
    }
  }
  console.log(`${who}: opened ${tab}, but it never showed in its view`);
  return null;
}

const first = client("stays");
console.log(`stays: ${JSON.stringify(await first.welcome)}`);
const before = await open(first, "stays, before");
if (!before) process.exit(1);
// Its own tabs, this run's and any an earlier run left, may go.
const others = (await view(first)).filter((t) => t.url !== url);
if (others.length) {
  console.log(`Kibra's profile shows ${others.length} other tabs, so its windows stay open: ${others.map((t) => t.url).join(", ")}`);
  await first.call("Target.closeTarget", { targetId: before.targetId });
  first.end();
  process.exit(2);
}

execFileSync("scp", [...ssh, "-q", `${here}/close-kibra.ps1`, `${here}/run.ps1`, `${host}:AppData/Local/harness-edge/`]);
const ps = execFileSync("ssh", [...ssh, host, "powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "AppData/Local/harness-edge/run.ps1"]);
console.log(ps.toString().trim());
// Edge lets a profile go a few seconds after its last window closes.
await sleep(15_000);

const after = await open(first, "stays, after the reopen");
const fresh = client("new");
console.log(`new: ${JSON.stringify(await fresh.welcome)}`);
const late = await open(fresh, "new, after the reopen");
for (const [c, info] of [[first, after], [fresh, late]]) {
  if (info) await c.call("Target.closeTarget", { targetId: info.targetId });
}
first.end();
fresh.end();
const reopened = after && after.browserContextId !== before.browserContextId;
console.log(reopened ? "Edge reopened the profile in a new context, and both clients carried on" :
  after ? "the profile kept its context: Edge did not reopen it, so this shows nothing" :
  "the client that stayed got no tab after the reopen");
process.exit(after && late && reopened ? 0 : 1);
