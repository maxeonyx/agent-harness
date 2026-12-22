#!/usr/bin/env node
// A stand-in for the Edge keeper (crates/edge), speaking its protocol on a
// Unix socket: NUL-ended JSON frames, the client's Hello first, then the
// keeper's Welcome, then CDP with flattened sessions. Behind it is a
// headless shell of its own standing in for Max's Edge, with one tab of
// "Max's" open. It checks what a real keeper refuses: a method with no
// session outside BROWSER_METHODS, and closing a tab the client did not
// open or has released.
//
//   node fake-keeper.mjs SOCKET ready|switch-off
//
// SIGUSR1 is Edge restarting: each client hears Harness.closing EdgeClosed,
// its channel closes, and the tabs clients opened are closed.
import fs from "node:fs";
import net from "node:net";
import path from "node:path";
import { start } from "../../dev/chromium.mjs";

const [socket, mode] = process.argv.slice(2);
const log = (...a) => console.log(new Date().toLocaleTimeString("en-NZ", { timeZone: "Pacific/Auckland", hour12: false }), "keeper:", ...a);
const BROWSER_METHODS = ["Browser.getVersion", "Target.setDiscoverTargets", "Target.getTargets",
  "Target.createTarget", "Target.attachToTarget", "Target.detachFromTarget", "Target.activateTarget",
  "Target.closeTarget", "Harness.release"];

// The browser standing in for Max's Edge.
const chromium = await start(path.dirname(socket), [], { page: "data:text/html,<title>Max's inbox</title><h1>Inbox</h1>", shell: true });
const edge = new WebSocket(chromium.url);
await new Promise((r) => edge.addEventListener("open", r, { once: true }));

let next = 1;
const answers = new Map(); // keeper's id -> [client, client's id, method, params]
const clients = new Set();
edge.addEventListener("message", ({ data }) => {
  const m = JSON.parse(data);
  if (m.id !== undefined) {
    const [client, id, method] = answers.get(m.id) ?? [];
    answers.delete(m.id);
    if (client && method === "Target.createTarget" && m.result) client.opened.add(m.result.targetId);
    if (client?.resolve) return client.resolve(m);
    if (client) send(client, { ...m, id });
    return;
  }
  for (const c of clients) send(c, m);
});
const product = await call(null, "Browser.getVersion", {}).then((v) => v.product);

function call(_client, method, params) {
  return new Promise((resolve) => {
    const id = next++;
    answers.set(id, [{ resolve: (m) => resolve(m.result), opened: new Set() }, id, method, params]);
    edge.send(JSON.stringify({ id, method, params }));
  });
}
function send(client, message) {
  client.socket.write(JSON.stringify(message) + "\0");
}

net.createServer((s) => {
  const client = { socket: s, hello: null, opened: new Set(), released: new Set() };
  let buffer = "";
  s.on("data", (chunk) => {
    buffer += chunk.toString("utf8");
    let end;
    while ((end = buffer.indexOf("\0")) >= 0) {
      const frame = JSON.parse(buffer.slice(0, end));
      buffer = buffer.slice(end + 1);
      if (!client.hello) {
        client.hello = frame;
        log("hello", JSON.stringify(frame));
        if (mode === "switch-off") {
          s.end(JSON.stringify({ Unavailable: "SwitchOff" }) + "\0");
          log("answered Unavailable SwitchOff");
          continue;
        }
        clients.add(client);
        send(client, { Ready: { product, profile: "Profile 1" } });
        log("answered Ready", product);
        continue;
      }
      const refuse = (why) => { log("refused", frame.method, why); send(client, { id: frame.id, error: { code: -32000, message: why } }); };
      if (!frame.sessionId && !BROWSER_METHODS.includes(frame.method)) { refuse(`the keeper refuses ${frame.method} with no session`); continue; }
      if (frame.method === "Harness.release") {
        client.released.add(frame.params.targetId);
        log("released", frame.params.targetId);
        send(client, { id: frame.id, result: {} });
        continue;
      }
      if (frame.method === "Target.closeTarget"
          && (!client.opened.has(frame.params.targetId) || client.released.has(frame.params.targetId))) {
        refuse("not a tab this client opened and holds");
        continue;
      }
      if (!frame.sessionId) log(frame.method);
      const id = next++;
      answers.set(id, [client, frame.id, frame.method, frame.params]);
      edge.send(JSON.stringify({ ...frame, id }));
    }
  });
  s.on("close", () => clients.delete(client));
  s.on("error", () => clients.delete(client));
}).listen(socket, () => log(`listening on ${socket} (${mode}), ${product}`));

process.on("SIGUSR1", async () => {
  log("Edge restarts");
  for (const c of [...clients]) {
    send(c, { method: "Harness.closing", params: { why: "EdgeClosed" } });
    c.socket.end();
    for (const t of c.opened) if (!c.released.has(t)) await call(null, "Target.closeTarget", { targetId: t });
  }
});
const end = () => { fs.rmSync(socket, { force: true }); process.exit(0); };
process.on("SIGTERM", end);
process.on("SIGINT", end);
