// Faults on the link (docs/fast-page.md, T15): a TCP proxy between the
// soak's tab and its brain. The page loads through it, so every request
// and every socket crosses it; a tab's link (`GET /link?replica=…`) is read
// frame by frame on its way down, where a fault can drop, duplicate, delay
// or hold whole messages, or cut the socket halfway through one. What goes
// up, and every other connection, passes through untouched.
//
// The proxy keeps, for each replica, the rows its tab was handed: each
// View and Step it delivered, applied as the tab's Mirror applies them
// (substrate's `view.rs`): a View replaces the rows, a Step removes its
// `gone` and sets its `set`. A message the proxy dropped, or cut short,
// never reaches them, as it never reaches the tab.
import net from "node:net";

// How long `delay` holds each message, in order.
export const DELAY_MS = 2000;

// The rows a link has handed its tab, by key, each as the brain's JSON.
export class Mirror {
  asOf = null; // the brain's time the rows are true at, as JSON
  rows = new Map();
  listeners = new Set();
  apply(text) {
    const m = JSON.parse(text);
    if (m.View !== undefined) {
      this.rows = new Map(Object.entries(m.View.rows).map(([k, v]) => [k, JSON.stringify(v)]));
      this.asOf = JSON.stringify(m.View.as_of);
    } else if (m.Step !== undefined) {
      for (const k of m.Step.gone) this.rows.delete(k);
      for (const [k, v] of m.Step.set) this.rows.set(k, JSON.stringify(v));
      this.asOf = JSON.stringify(m.Step.as_of);
    } else return; // Live: a stream's text, not a row
    for (const l of this.listeners) l();
  }
}

// A WebSocket frame at the start of `b` (RFC 6455 5.2), or null until it
// has all arrived.
function frame(b) {
  if (b.length < 2) return null;
  let len = b[1] & 0x7f, at = 2;
  if (len === 126) { if (b.length < 4) return null; len = b.readUInt16BE(2); at = 4; }
  else if (len === 127) { if (b.length < 10) return null; len = Number(b.readBigUInt64BE(2)); at = 10; }
  if (b[1] & 0x80) at += 4; // masked: only a client masks, and the brain is no client
  if (b.length < at + len) return null;
  return { fin: (b[0] & 0x80) !== 0, opcode: b[0] & 0x0f, payload: b.subarray(at, at + len), bytes: b.subarray(0, at + len) };
}

// Starts the proxy on a free port in front of 127.0.0.1:`target()`.
export async function proxy(target) {
  const mirrors = new Map(); // replica → Mirror
  const links = new Set();
  let mode = null, cutting = null;
  const counts = { delivered: 0, dropped: 0, duplicated: 0, cut: 0 };

  // A link's downward messages, queued in order, each due at `at`.
  function link(client, server, replica) {
    const mirror = mirrors.get(replica) ?? mirrors.set(replica, Object.assign(new Mirror(), { replica })).get(replica);
    const queue = [];
    let timer = null;
    const self = { client, server, queue, pump };
    links.add(self);
    const end = () => { links.delete(self); clearTimeout(timer); client.destroy(); server.destroy(); };
    client.on("close", end);
    server.on("close", end);
    function deliver({ bytes, text }) {
      if (cutting !== null && text?.startsWith('{"Step"')) {
        client.write(bytes.subarray(0, bytes.length >> 1));
        counts.cut++;
        const done = cutting;
        cutting = null;
        end();
        return done();
      }
      const times = mode === "duplicate" && text !== null && text.length > 0 ? 2 : 1;
      for (let i = 0; i < times; i++) {
        client.write(bytes);
        if (text !== null && text.length > 0) mirror.apply(text);
      }
      counts.delivered++;
      if (times === 2) counts.duplicated++;
    }
    function pump() {
      clearTimeout(timer);
      while (queue.length > 0 && queue[0].at <= Date.now() && !client.destroyed) deliver(queue.shift());
      if (queue.length > 0 && Number.isFinite(queue[0].at)) timer = setTimeout(pump, queue[0].at - Date.now());
    }
    // A message: its frames' bytes, and its text if it is a text message.
    let pending = Buffer.alloc(0), parts = [], opcode = 0, head = true;
    server.on("data", (chunk) => {
      pending = Buffer.concat([pending, chunk]);
      if (head) { // the 101's headers
        const at = pending.indexOf("\r\n\r\n");
        if (at < 0) return;
        client.write(pending.subarray(0, at + 4));
        pending = pending.subarray(at + 4);
        head = false;
      }
      for (let f; (f = frame(pending)) !== null;) {
        pending = pending.subarray(f.bytes.length);
        if (f.opcode >= 8) { queue.push({ at: Date.now(), bytes: Buffer.from(f.bytes), text: null }); continue; } // control
        if (f.opcode !== 0) opcode = f.opcode;
        parts.push(Buffer.from(f.bytes));
        if (!f.fin) continue;
        const bytes = Buffer.concat(parts), text = opcode === 1 ? Buffer.concat(parts.map((p) => frame(p).payload)).toString("utf8") : null;
        parts = [];
        if (mode === "drop" && text?.startsWith('{"Step"')) { counts.dropped++; continue; }
        const at = mode === "hold" ? Infinity : mode === "delay" ? Date.now() + DELAY_MS : Date.now();
        queue.push({ at, bytes, text });
      }
      pump();
    });
  }

  const server = net.createServer((client) => {
    const brain = net.connect(Number(target()), "127.0.0.1");
    client.on("error", () => brain.destroy());
    brain.on("error", () => client.destroy());
    // The request line says whether this is a tab's link.
    client.once("data", (first) => {
      const line = first.toString("latin1", 0, first.indexOf("\r\n"));
      const replica = /^GET \/link\?(?:.*&)?replica=([^& ]+)/.exec(line)?.[1];
      brain.write(first);
      client.pipe(brain);
      if (replica === undefined) brain.pipe(client);
      else link(client, brain, replica);
    });
  });
  await new Promise((ok, fail) => { server.once("error", fail); server.listen(0, "127.0.0.1", () => ok(undefined)); });

  return {
    port: /** @type {net.AddressInfo} */ (server.address()).port,
    counts,
    // The rows the newest replica's tab was handed: the tab's own, in a
    // soak with one tab.
    tab: () => [...mirrors.values()].at(-1) ?? null,
    // `null` (pass), "drop" (every Step, while the stream's text and the
    // keepalives go on, so the link looks well), "duplicate", "delay" or
    // "hold" (nothing goes down, as through a sleep), from the next
    // message on. Leaving
    // `hold` sends what it held at once, in order.
    set(m) {
      if (mode === "hold") for (const l of links) { for (const q of l.queue) q.at = Date.now(); l.pump(); }
      mode = m;
    },
    // Cuts the next link to carry a Step halfway through that Step;
    // resolves once it has, and fails if no Step goes down in `s` seconds.
    cut: (s = 60) => new Promise((ok, fail) => {
      const timer = setTimeout(() => { cutting = null; fail(new Error(`no Step went down the link in ${s} s, so the cut fault cut nothing`)); }, s * 1000);
      cutting = () => { clearTimeout(timer); ok(undefined); };
    }),
    close() { for (const l of links) { l.client.destroy(); l.server.destroy(); } server.close(); },
  };
}
