// Opens a tab in each of Max's real Edge profiles through the installed
// Edge keeper, checks it shows in that profile's view and nowhere else,
// then closes it. Edge opens a client's tabs itself only in its last-used
// profile, so with two profiles at least one tab goes through a host tab.
//
//   node demos/edge-open-tab/run.mjs [SSH-HOST]     (default winhost)
//
// Exits non-zero on the first profile that gets no tab.
import { spawn } from "node:child_process";

const host = process.argv[2] ?? "winhost";
const profiles = ["maxeonyx@gmail.com", "Kibra"];
const url = "https://example.com/#harness-edge-open-tab-demo";

// One client: `ssh HOST harness-edge connect`, speaking NUL-ended JSON frames.
function client(profile) {
  const relay = spawn("ssh", ["-o", "BatchMode=yes", host, "harness-edge", "connect"], { stdio: ["pipe", "pipe", "ignore"] });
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
  send({ client: `demo/edge-open-tab/${profile}`, profile });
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

const pages = async (c) =>
  (await c.call("Target.getTargets")).result.targetInfos.filter((t) => t.type === "page").map((t) => t.targetId);

const clients = Object.fromEntries(profiles.map((p) => [p, client(p)]));
let failed = false;
for (const [profile, c] of Object.entries(clients)) {
  console.log(`${profile}: ${JSON.stringify(await c.welcome)}`);
}
for (const [profile, c] of Object.entries(clients)) {
  const started = Date.now();
  const made = await c.call("Target.createTarget", { url, background: true });
  const seconds = ((Date.now() - started) / 1000).toFixed(1);
  if (made.error) {
    console.log(`${profile}: no tab after ${seconds}s: ${made.error.message}`);
    failed = true;
    continue;
  }
  const tab = made.result.targetId;
  const others = profiles.filter((p) => p !== profile);
  // A tab joins a view once Edge says where it is.
  let mine = false;
  for (const until = Date.now() + 10_000; !mine && Date.now() < until; ) {
    mine = (await pages(c)).includes(tab);
    if (!mine) await new Promise((r) => setTimeout(r, 200));
  }
  const elsewhere = (await Promise.all(others.map((p) => pages(clients[p])))).flat().includes(tab);
  console.log(`${profile}: opened ${tab} in ${seconds}s; in its view: ${mine}; in another's: ${elsewhere}`);
  failed ||= !mine || elsewhere;
  await c.call("Target.closeTarget", { targetId: tab });
}
Object.values(clients).forEach((c) => c.end());
process.exit(failed ? 1 : 0);
