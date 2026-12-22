import { $, el, fail } from "./base.js";
import { ended, fillMembers, keep, logState, result, toolRow } from "./log.js";

// ─── What a program ran: the calls of a `run`, under its line ──────────────
// The line of a `run` says how many calls its program has made, how many
// failed and, while it runs, the tool of the newest one running. Opened, it
// lists them in order, each a row as any call's, which opens to its own
// input and result. A program can make a thousand calls in seconds, so the
// link says nothing of them (the face's `ran.rs`): what the line says comes
// with the result, or while the program runs, in an answer that waits until
// there is more to say, at most one every BEAT; the calls are read STEP at a
// time, as the end of those drawn nears the view; and a call's whole input
// and result, as it is opened.
//
// A row's record `r` (log.js `toolRow`) holds `ran`, what its line says: `{
// id, made, settled, failed, running, now }`; and `list`, its calls while it
// is open.
const STEP = 100, BEAT = 1000, AGAIN = 5000;

// `ran` on the line of `r`, and followed while the program runs.
export function tell(s, r, ran) {
  r.ran = ran;
  const line = $(":scope > .line", r.row);
  let at = $(":scope > .ran", line);
  if (!at) line.insertBefore(at = el("span", "ran"), $(":scope > .st", line));
  const now = el("span", null, "now ");
  now.append(el("span", "tool", ran.now ?? ""));
  at.replaceChildren(...(ran.made ? [el("span", null, `${ran.made} ${ran.made === 1 ? "call" : "calls"}`)] : []),
    ...(ran.now ? [now] : []), ...(ran.failed ? [el("span", "bad", `${ran.failed} failed`)] : []));
  if (ran.running) follow(s, r);
}
// The program of run `id`, just seen running, on the line of `r`.
export function running(s, r, id) { if (r.ran?.id !== id) tell(s, r, { id, made: 0, settled: 0, failed: 0, running: true, now: null }); }

const pause = (ms) => new Promise((done) => setTimeout(done, ms));
const seen = () => new Promise((done) => { if (document.hidden) document.addEventListener("visibilitychange", done, { once: true }); else done(); });
async function follow(s, r) {
  if (r.following) return;
  r.following = true;
  // The row is in the log once whatever is drawing it is done.
  await null;
  while (logState === s && r.row.isConnected && r.ran.running) {
    const got = await read(s, `/calls/${r.ran.id}?seen=${r.ran.made}.${r.ran.settled}`);
    if (got) { tell(s, r, got); r.list?.read(); }
    await pause(got ? BEAT : AGAIN);
    await seen();
  }
  r.following = false;
}
// What the face answers at `url`, or null: the log closed, or there is no
// brain to ask just now (it is relaunching, or the device is offline).
async function read(s, url) {
  const r = await fetch(url, { cache: "no-store", signal: s.abort.signal }).catch(() => null);
  if (r?.ok) return r.json().catch(() => null);
  if (r) fail("reading what a program ran", new Error(`HTTP ${r.status} for ${url}`));
  return null;
}

// The calls of `r`'s program, under its line while it is open. `d` is what
// their rows draw with, `calls` each call drawn, in order, with its record.
export function ranList(s, r, t) {
  const d = { rows: new Map(), group: null }, calls = [], foot = el("div", "line more");
  const box = el("div", "fold");
  box.append(foot);
  let want = STEP, reading = false, stale = false;
  foot.near = () => { if (calls.length < r.ran.made) { want = Math.max(want, calls.length + STEP); list.read(); } };
  const list = {
    el: box,
    refill: () => { for (const id of d.rows.keys()) fillMembers(d, id); },
    // Read on from the first call that may have changed; asked again
    // meanwhile, once more after.
    async read() {
      stale = true;
      if (reading) return;
      reading = true;
      while (stale && logState === s) {
        stale = false;
        const open = calls.findIndex((c) => c.how === "running");
        for (let at = open < 0 ? calls.length : open; at < want;) {
          const got = await read(s, `/calls/${r.ran.id}?from=${at}&limit=${STEP}`);
          if (!got || logState !== s || !box.isConnected) break;
          keep(() => { got.calls.forEach((c, i) => put(at + i, c)); tell(s, r, got); });
          at += got.calls.length;
          if (got.calls.length === 0 || at >= got.made) break;
        }
      }
      reading = false;
      const more = r.ran.made - calls.length;
      foot.textContent = more > 0 ? `${more} more` : "";
      box.hidden = r.ran.made === 0;
      // Said again even if it never left the view.
      if (logState === s) { s.soon.unobserve(foot); if (more > 0) s.soon.observe(foot); }
    },
  };
  // Call `c` at `i`: a new row, or the one there as it stands now.
  function put(i, c) {
    const was = calls[i];
    if (was && was.how === c.how && was.agents.length === c.agents.length) return;
    calls[i] = c;
    if (was && c.how === "running") { const r = d.rows.get(c.id); r.agents = c.agents; fillMembers(d, c.id); return; }
    const opened = was && d.rows.get(c.id).row.classList.contains("expanded"), old = was && d.rows.get(c.id).row;
    const { row } = toolRow(d, { id: c.id, name: c.tool, input: c.input ?? {}, part: true, agents: c.agents }, t);
    if (c.how !== "running") ended(row, c.how);
    const open = row.open;
    row.open = (on) => { open(on); if (on) whole(c.id, row); };
    if (old) old.replaceWith(row); else foot.before(row);
    if (opened) row.open(true);
  }
  // Call `id`'s row drawn again with all of its input and result, open.
  async function whole(id, row) {
    const c = await read(s, `/call/${id}`);
    if (!c || logState !== s || !row.isConnected || !row.classList.contains("expanded")) return;
    const { row: full } = toolRow(d, { id, name: c.tool, input: c.input ?? {}, agents: c.agents }, t);
    if (c.how !== "running") result(d, { tool_use_id: id, content: c.content ?? "", is_error: c.how === "failed" }, c.how === "stopped");
    keep(() => { row.replaceWith(full); full.open(true); });
  }
  return list;
}
