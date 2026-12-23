// Starts the keeper and drives two clients through it; see run.sh.
import { spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import net from "node:net";
import { start } from "../../dev/chromium.mjs";

const [bin, dir] = process.argv.slice(2);
const socket = `${dir}/keeper.sock`;
const log = `${dir}/keeper.log`;
// The keeper reaches the browser through here, so that Edge can close for it
// while the browser, which others may use, runs on.
const browser = await start(dir), { hostname, port, pathname } = new URL(browser.url);
const through = new Set();
const edge = net.createServer((s) => {
  const b = net.connect(+port, hostname);
  through.add(s);
  s.on("error", () => b.destroy()).on("close", () => { through.delete(s); b.destroy(); }).pipe(b);
  b.on("error", () => s.destroy()).on("close", () => s.destroy()).pipe(s);
});
await new Promise((ok) => edge.listen(0, "127.0.0.1", ok));
const at = `ws://127.0.0.1:${edge.address().port}${pathname}`;
const keeper = spawn("sh", ["-c", `exec "$0" keep --stand-in "$1" --socket "$2" 2>"$3"`, bin, at, socket, log], { detached: true, stdio: "ignore" });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// One client: `harness-edge connect`, speaking NUL-ended JSON frames.
function client(name, profile) {
  const relay = spawn(bin, ["connect", "--socket", socket], { stdio: ["pipe", "pipe", "inherit"] });
  let buffer = Buffer.alloc(0);
  let next = 1;
  const waiting = new Map();
  let welcomed;
  const welcome = new Promise((r) => (welcomed = r));
  const closed = new Promise((r) => relay.on("exit", r));
  relay.stdout.on("data", (chunk) => {
    buffer = Buffer.concat([buffer, chunk]);
    let end;
    while ((end = buffer.indexOf(0)) >= 0) {
      const frame = JSON.parse(buffer.subarray(0, end).toString());
      buffer = buffer.subarray(end + 1);
      if (welcomed) { welcomed(frame); welcomed = null; }
      else if (frame.id !== undefined) { waiting.get(frame.id)?.(frame); waiting.delete(frame.id); }
      else if (frame.method === "Harness.closing") console.log(`${name}: ${JSON.stringify(frame)}`);
    }
  });
  const send = (frame) => relay.stdin.write(JSON.stringify(frame) + "\0");
  send({ client: name, profile });
  return {
    welcome,
    call(method, params = {}, sessionId) {
      const id = next++;
      send({ id, method, params, ...(sessionId ? { sessionId } : {}) });
      return new Promise((r) => waiting.set(id, r));
    },
    closed,
    async drop() { relay.stdin.end(); await closed; },
  };
}

async function show(who, what, promise) {
  const answer = await promise;
  console.log(`${who}: ${what}\n    ${JSON.stringify(answer.result ?? answer.error ?? answer)}`);
  return answer;
}
const tabs = (answer) => answer.result.targetInfos.filter((t) => t.type === "page").map((t) => `${t.title} (${t.targetId.slice(0, 8)})`);

try {
  for (let i = 0; i < 50 && !(await import("node:fs")).existsSync(socket); i++) await sleep(100);
  let max = client("demo/vm/browser:max", "maxeonyx@gmail.com");
  const kibra = client("demo/vm/browser:kibra", "Kibra");
  console.log("max: Hello →", JSON.stringify(await max.welcome));
  console.log("kibra: Hello →", JSON.stringify(await kibra.welcome));
  const nobody = client("demo/vm/browser:nobody", "someone@example.com");
  console.log("nobody: Hello →", JSON.stringify(await nobody.welcome));

  const mine = (await show("max", "Target.createTarget", max.call("Target.createTarget", { url: "data:text/html,<title>Max's Gmail</title>" }))).result.targetId;
  const hers = (await show("kibra", "Target.createTarget", kibra.call("Target.createTarget", { url: "data:text/html,<title>Kibra's ChatGPT</title>" }))).result.targetId;
  await sleep(300);
  console.log("max: Target.getTargets →", tabs(await max.call("Target.getTargets")));
  console.log("kibra: Target.getTargets →", tabs(await kibra.call("Target.getTargets")));

  const session = (await show("max", "Target.attachToTarget its tab", max.call("Target.attachToTarget", { targetId: mine }))).result.sessionId;
  await show("max", "Runtime.evaluate document.title, on its session", max.call("Runtime.evaluate", { expression: "document.title" }, session));
  await show("max", "Target.attachToTarget Kibra's tab", max.call("Target.attachToTarget", { targetId: hers }));
  await show("max", "Target.closeTarget Kibra's tab", max.call("Target.closeTarget", { targetId: hers }));
  await show("max", "Browser.close", max.call("Browser.close"));
  await show("max", "Target.closeTarget Kibra's tab, on its own tab's session", max.call("Target.closeTarget", { targetId: hers }, session));

  console.log("max: drops its channel, and comes back under the same name");
  await max.drop();
  max = client("demo/vm/browser:max", "maxeonyx@gmail.com");
  console.log("max: Hello →", JSON.stringify(await max.welcome));
  console.log("max: Target.getTargets →", tabs(await max.call("Target.getTargets")));
  await show("max", "Target.closeTarget the tab it opened before dropping", max.call("Target.closeTarget", { targetId: mine }));

  await show("kibra", "Harness.release its tab, handing it to Kibra", kibra.call("Harness.release", { targetId: hers }));
  await show("kibra", "Target.closeTarget the tab it released", kibra.call("Target.closeTarget", { targetId: hers }));
  await sleep(300);
  console.log("kibra: Target.getTargets →", tabs(await kibra.call("Target.getTargets")));
  await max.drop();
  console.log("Edge closes");
  edge.close();
  for (const s of through) s.destroy();
  await kibra.closed;
  console.log("kibra: its channel closed");
} finally {
  process.kill(-keeper.pid);
  browser.close();
  edge.close();
  console.log("\n== the keeper's log\n" + readFileSync(log, "utf8"));
}
