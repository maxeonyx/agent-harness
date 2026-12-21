import { $, ahead, clock, el, fail, getJson, gist, icon, ICONS, kTokens, logEl, markdown, panel, parse, proseHtml, reduced, scrollEl } from "./base.js";
import { act, can } from "./tab.js";
import { byId, detailOf, glyph, isDone, look, mandateOf, order, shortName, view } from "./map.js";
import { dress, paint, trouble } from "./draw.js";
import { go } from "./card.js";
import { dictate, editMessage, micOn, modelName, readOnly, say, sending, takeBack } from "./compose.js";
import { layer, session } from "./blobs.js";
import { controlsOf, halt } from "./actions.js";
import { aim } from "./hints.js";
import { renderSheet, sheetSeen, sheetUnseen, toSheet } from "./sheet.js";

// ─── The log: the context, marked up, or exactly as sent ─────────────────
// The open card's log, or null: what it has drawn, and everything it holds
// while it is open, which closing it lets go (`closeLog`): the contexts it
// read, the observers that draw and load what nears the view, and the live
// text of its streams. So a card opened and closed leaves nothing behind,
// and a chat opened again is read again.
export let logState = null;
// A log for chat `id`, opened at entry `at` (or its end), marked up or
// exactly as sent (`exact`), in place of the open one. The same chat's log
// drawn again (as sent, or marked up again) keeps what it read and the live
// text it holds.
export function openLog(id, at, exact = false) {
  const same = logState?.id === id ? logState : null;
  closeLog(!same);
  const abort = new AbortController();
  const watching = (screens, f) => new IntersectionObserver((seen) => { for (const e of seen) f(e.target, e.isIntersecting); },
    { root: scrollEl, rootMargin: `${screens * 100}% 0px` });
  const inSight = watching(NEAR, (p, near) => { if (near) p.draw(); });
  const nearby = watching(FAR, (b, near) => {
    if (!b.draw) { if (!near) b.unload(); return; }
    nearby.unobserve(b);
    if (near) b.draw(); else inSight.observe(b);
  });
  const soon = new IntersectionObserver((seen) => {
    for (const s of seen) if (s.isIntersecting) { soon.unobserve(s.target); for (const img of s.target.waiting) img.src = img.dataset.src; s.target.waiting = []; }
  }, { root: scrollEl, rootMargin: `${ahead * 100}% 0px` });
  logState = {
    id, at, exact, head: undefined, rendered: [], rows: new Map(), group: null, follow: true,
    contexts: same?.contexts ?? new Map(), pieces: same?.pieces ?? new Map(), watchers: new Map(),
    model: null, calls: new Set(), tail: undefined, abort, inSight, nearby, soon,
    cuts: new ResizeObserver((seen) => {
      for (const { target } of seen) if (!target.classList.contains("full")) target.classList.toggle("cut", target.cutShort());
    }),
  };
  logEl.replaceChildren();
  logEl.classList.toggle("exact", exact);
  return logState;
}
// The open log, for what draws into it: everything drawn is drawn into the
// open log, while it is open (a read that comes after it closed checks it is
// still the one it was read for), so drawing with none open is a mistake.
function theLog() {
  if (!logState) throw new Error("something drew into the log with no card open");
  return logState;
}
// The open log closed: its reads are given up, its observers end, its
// streams stop, and unless it is drawn again at once (`openLog`), what it
// read and streamed goes.
export function closeLog(all = true) {
  const s = logState;
  if (!s) return;
  logState = null;
  s.abort.abort();
  for (const o of [s.inSight, s.nearby, s.cuts, s.soon]) o.disconnect();
  clearTimeout(s.model?.timer);
  s.watchers.clear();
  if (all) { s.contexts.clear(); s.pieces.clear(); }
}

// The contexts the open log has read, by head, in memory alone: agent output
// never reaches a disk. Each is `{ task, chain }`, its chain a promise of its
// entries, root first. A chat's context is read on from the last the log
// read of that chat, so a new entry costs its own bytes, and comes whole
// when it no longer descends from that (a compaction, a move to another
// version: the face's reset). With no log open, a context is read and kept
// by no one.
function contextOf(head, task) {
  const contexts = logState?.contexts;
  if (!contexts) return read(head);
  const { signal } = logState.abort;
  let c = contexts.get(head);
  if (c === undefined) {
    const held = task === undefined ? undefined : [...contexts.values()].findLast((c) => c.task === task);
    c = { task, chain: read(head, held?.chain, signal) };
    c.chain.then((chain) => { if (!chain) contexts.delete(head); });
    contexts.set(head, c);
  }
  return c.chain;
}
// The context a chat's card shows: its head's.
export const chatContext = (t) => contextOf(t.head, t.id);
// The context ending at `head`, joined onto `held` (a promise of the chain
// of an earlier head) when it descends from it; null if it can't be read.
async function read(head, held, signal) {
  const earlier = await held;
  const last = earlier?.[earlier.length - 1].id;
  const doing = `loading the context ending at ${head}`;
  const got = await getJson(`/context/${head}?after=${last ?? ""}`, doing, null, { cache: "no-store", signal });
  if (!got) return null;
  // A brain on a build before ranges answers any read with the whole
  // context, as an array.
  if (Array.isArray(got)) return got;
  const whole = last === undefined || got.reset;
  const at = whole ? 0 : earlier.length;
  if (got.at !== at || got.at + got.entries.length !== got.length) {
    fail(doing, new Error(`the face sent entries ${got.at} to ${got.at + got.entries.length} of ${got.length}, where the page wanted from ${at} to the end`));
    return null;
  }
  return whole ? got.entries : earlier.concat(got.entries);
}

// Where the task's context has other versions, read again with each head
// and each request that ends, since any request can add one.
const versionsOf = (task) => getJson(`/versions/${task}`, `loading the versions of task ${task}`, {});

export async function renderLog(t) {
  const s = logState;
  if (!s || s.id !== t.id) return;
  // The version he chose while it worked, once his stop has landed.
  if (s.back && !working(t)) { const to = s.back; s.back = null; moveBack(to); }
  // A chat just opened: its own blob at once, not the last chat's while its log loads.
  if (!dock.hidden && blobTask !== t.id) showBlob(t);
  // Not read yet, it opens with its mandate, which is not on its row: the
  // log is drawn once that has come, so it never grows under Max.
  const mandate = !t.head && mandateOf(t.id);
  if (mandate && mandate.text === undefined) return mandate.ready.then(() => mandate.text !== undefined && byId[t.id] && renderLog(byId[t.id]));
  const seen = `${t.head} ${t.ended}`;
  if (s.seen !== seen) {
    s.seen = seen;
    const head = t.head, moved = s.head !== head;
    if (moved && head && s.rendered.length === 0 && !s.contexts.has(head)) load(t);
    const versions = versionsOf(t.id), chain = moved && head ? await chatContext(t) : [];
    if (logState !== s || s.seen !== seen) return;
    if (!chain) { s.seen = undefined; return; }
    if (moved) { s.head = head; stick(() => appendChain(s, chain, t)); }
    // Its versions mark it when they come: a context the page holds draws at once.
    versions.then((v) => { if (logState === s && s.seen === seen) { s.versions = v; stick(() => markVersions(s)); } });
  }
  stick(() => {
    try { renderTail(s, t); } catch (err) {
      const tail = $(".tail", logEl);
      s.tail = undefined;
      tail.replaceChildren(broken(`the end of task ${t.id}'s log`, err));
    }
  });
  if (pane.classList.contains("loading") && (s.head || !t.head)) settle(t);
  const fresh = renderSheet(t);
  const drawn = s.head || !t.head;
  if (s.at && s.head) land(s, t);
  // A page opens at its top once its chat is drawn above it; a version
  // that comes while the chat is open leaves Max where he is.
  else if (fresh && drawn) {
    if (!s.shown) { s.follow = false; toSheet(false); }
    sheetSeen(t);
  }
  if (drawn) s.shown = true;
}
// Opened at an entry of the log, or at a call of its work (`#TASK@CALL`):
// the entry that made the call.
function land(s, t) {
  if (detailOf(t.id).page !== null) sheetSeen(t);
  const w = t.work?.find((w) => w.call === s.at);
  if (w) s.at = w.at;
  return landAt(s);
}

// Opened at an entry (`#TASK@ENTRY`, card.js): the log scrolls to it and
// marks it, drawing the earlier contexts it lies in as scrolling up would.
// An entry the log does not hold (one of a version Max moved away from)
// lands just after the latest of its ancestors the log does hold: where
// the log's own version diverged, its arrows leading to the other.
async function landAt(s) {
  const id = s.at;
  s.at = null;
  s.follow = false;
  const chain = await contextOf(id);
  for (const want of chain ? chain.map((e) => e.id).reverse() : [id]) {
    const found = await drawn(s, want);
    if (logState !== s) return;
    if (!found) continue;
    // An entry drawn into the block of an earlier one (a tool call's
    // result, a turn of only tools) is marked as that block. A chunk holds
    // the earlier context of a compaction before its own entry, so what
    // came before an entry precedes it without holding it, and what came
    // after it follows it and is not in it.
    const chunks = [...logEl.querySelectorAll(".chunk")].filter((c) => c.offsetHeight);
    const before = chunks.filter((c) => c === found || (!c.contains(found) && c.compareDocumentPosition(found) & Node.DOCUMENT_POSITION_FOLLOWING));
    const after = chunks.find((c) => !found.contains(c) && found.compareDocumentPosition(c) & Node.DOCUMENT_POSITION_FOLLOWING);
    const at = want === id ? before.pop() : after || before.pop();
    if (!at) return;
    // The earlier contexts near it draw first, as they would once he is
    // there, so they do not push it from under him.
    const near = (p) => p.draw && Math.abs(p.getBoundingClientRect().top - at.getBoundingClientRect().top) < FAR * scrollEl.clientHeight;
    for (let p; (p = [...logEl.querySelectorAll(".earlier")].filter(near).pop()); ) p.draw();
    scrollEl.scrollTop = scrollEl.scrollTop + at.getBoundingClientRect().top - scrollEl.getBoundingClientRect().top - (scrollEl.clientHeight - at.offsetHeight) / 2;
    at.classList.remove("revealed"); void at.offsetWidth; at.classList.add("revealed");
    at.addEventListener("animationend", () => at.classList.remove("revealed"), { once: true });
    return;
  }
}
// The chunk that draws entry `id`, once the earliest context holding it is
// drawn (contexts compacted afresh share their first entries, and A's start
// is the first one's); none if no context of the log holds it. One that
// shows nothing of its own (a request of only results) is drawn with the
// context that holds the calls they answer. One the drawn log does not
// reach draws the history not drawn yet a turn at a time, down to the one
// holding it or holding the earlier context it lies in.
async function drawn(s, id) {
  for (;;) {
    let opened = false;
    for (const p of [...logEl.querySelectorAll(".earlier")].reverse()) {
      // compaction() reads the same context first, and sets `holds`.
      if (p.dataset.from) await contextOf(p.dataset.from);
      if (logState !== s) return null;
      if (p.isConnected && p.holds?.has(id)) { reach(p); opened = true; break; }
    }
    if (opened) continue;
    const all = [...logEl.querySelectorAll(`[data-entry="${id}"]`)];
    const found = all.filter((c) => c.offsetHeight).pop() || all.pop();
    const history = $(":scope > .earlier", logEl);
    if (found || !history) return found || null;
    reach(history);
  }
}
// A placeholder drawn as scrolling up to it would, so it stays drawn rather
// than going back to its placeholder as far away (`onSight`).
function reach(p) {
  scrollEl.scrollTop = scrollEl.scrollTop + p.getBoundingClientRect().top - scrollEl.getBoundingClientRect().top;
  p.draw();
}

// New entries append; entries no longer in the chain (Max moved it back, to
// another version, or a compaction replaced them) go, and the chain is drawn
// on from where the two share their prefix. A log drawn afresh draws its
// live end, and the history before it as Max nears it (`history`), so a long
// chat opens at the cost of what shows. `s.rendered` holds every entry of
// the chain, its `el` once drawn; the first `s.from` are not drawn yet.
function appendChain(s, chain, t) {
  const ids = chain.map((e) => e.id);
  let keep = s.rendered.findIndex((r, i) => r.id !== ids[i]);
  if (keep === -1) keep = Math.min(s.rendered.length, ids.length);
  // A change in the history not drawn yet draws the log afresh.
  if (keep < s.from) { keep = 0; $(":scope > .earlier", logEl)?.remove(); }
  if (keep < s.rendered.length) {
    for (const r of s.rendered.splice(keep)) r.el?.remove();
    s.group = null;
  }
  s.chain = chain;
  if (s.rendered.length || !chain.length) { drawEntries(s, s.rendered.length, chain.length, t); return; }
  s.rendered = chain.map((e) => ({ id: e.id, el: null }));
  s.from = chain.length;
  drawEntries(s, turnStart(chain, s.from), s.from, t);
  if (s.from) s.rendered[s.from].el.before(history(s, s.from));
}
// The first `to` entries of the chain, not drawn yet: an empty placeholder
// that draws their last turns once it is in sight (`onSight`), after a
// placeholder for the rest. Each draw takes whole turns, at least BATCH
// entries, so a screen of short turns costs a draw and a layout, not one
// for each turn, and no draw grows with the history; the new placeholder
// draws another while it is still in sight.
const BATCH = 16;
function history(s, to) {
  const p = el("div", "earlier");
  p.holds = new Set(s.rendered.slice(0, to).map((r) => r.id));
  onSight(p, () => {
    let from = to;
    do from = turnStart(s.chain, from); while (from && to - from < BATCH);
    const turns = new DocumentFragment();
    if (from) turns.append(history(s, from));
    drawEntries(s, from, to, byId[s.id], turns);
    return turns;
  });
  return p;
}
// Where the turn ending before entry `to` starts: the agent's
// last request before it, or the chain's start. From one of the agent's
// requests on, the log draws the same on its own as after the rest: each
// request starts a new group of calls, and a result answers a call of the
// request just before it.
function turnStart(chain, to) {
  let i = to - 1;
  while (i > 0 && chain[i].role !== "assistant") i--;
  return i;
}
// Entries `from` to `to` of `s.chain`, and the replies Max's Stop cut
// after them: into `into`, or before the drawn entry after them, or at the
// live end.
function drawEntries(s, from, to, t, into) {
  const chain = s.chain, next = s.rendered[to]?.el ?? $(".tail", logEl), group = s.group;
  if (to < chain.length) s.group = null;
  for (let i = from; i < to; i++) {
    const e = chain[i];
    const chunk = el("div", "chunk");
    chunk.dataset.entry = e.id;
    drawEntry(s, chunk, chain, i, t);
    chunk.dataset.role = e.role;
    s.rendered[i] = { id: e.id, el: chunk };
    markVersions(s, s.rendered[i]);
    if (into) into.append(chunk); else if (next) next.before(chunk); else logEl.append(chunk);
  }
  drawCuts(s, t, from, to);
  if (to < chain.length) s.group = group;
  if (from < s.from) s.from = from;
}

// Entry `i` of `chain` into `into`, after the compaction it carries. Each
// is contained: one that throws while drawing costs only what it drew.
function drawEntry(s, into, chain, i, t, part) {
  const e = chain[i];
  contain(s, into, `the compaction before entry ${e.id} of task ${t.id}`, () => {
    const carry = !s.exact && carryBefore(chain, i);
    if (carry) into.append(compaction(carry, t));
  });
  contain(s, into, `entry ${e.id} of task ${t.id}`, () => {
    if (s.exact) exactEntry(into, e);
    else entry(s, into, e, i, t, chain[i - 1]?.id, part);
  });
}
// `draw` into `into`; if it throws, what it drew is taken back and a line
// says so in its place.
function contain(s, into, what, draw) {
  const had = into.childNodes.length;
  try { draw(); } catch (err) {
    closeGroup(s);
    while (into.childNodes.length > had) into.lastChild.remove();
    into.append(broken(what, err));
  }
}
// What shows in place of something in the log that threw while drawing, so
// it costs only itself: the error goes to the brain's log as a page error.
function broken(what, err) {
  fail(`drawing ${what}`, err);
  return el("div", "entry card ended", `This could not be drawn (${err}); the page reported it to the brain's log.`);
}

function exactEntry(into, e) {
  const div = el("div", `exact-entry ${e.role}`);
  const who = e.role[0].toUpperCase() + e.role.slice(1);
  div.append(el("div", "who", e.role === "root" ? `${who}: ${e.model}` : who));
  if (e.role === "root") {
    const system = el("div", "io"), tools = el("div", "io");
    div.append(system, tools);
    rootValues(e).then(([s, t]) => { system.textContent = s; tools.textContent = t; },
      (err) => div.append(broken(`the system prompt and tools of entry ${e.id}`, err)));
  } else { const c = parse(e.content); div.append(el("div", "io", c === undefined ? e.content : JSON.stringify(c, null, 2))); }
  into.append(div);
}
// The root's system prompt and tools, which come by reference: fetched when
// shown, and kept only as what draws them.
// A brain on a build before that sends them inline, as text.
const rootValues = (e) => Promise.all([e.system, e.tools].map((v) => typeof v?.value !== "string" ? v ?? "" :
  fetch(`/value/${v.value}`, { cache: "no-store" }).then((r) => { if (!r.ok) throw new Error(`HTTP ${r.status} for value ${v.value}`); return r.text(); })));

export function blocksOf(e) {
  let c = parse(e.content);
  if (c === undefined) c = e.content;
  if (typeof c === "string") c = [{ type: "text", text: c }];
  return Array.isArray(c) ? c : [];
}

// `only` draws part of a message: its tool results ("results"), or all
// but them ("words").
function entry(s, into, e, _index, t, parent, only) {
  if (e.role === "root") { into.append(rootEntry(e)); return; }
  const blocks = blocksOf(e);
  // What the harness sent: each block as whoever wrote it, by the face's
  // account of the request that sent it. Max's words are his bubbles; the
  // harness's labels for them are not shown.
  if (e.role === "user") {
    const by = e.by || [];
    let run = null; // Max's bubble or the mandate's card a block continues
    // A compaction's carry keeps his words from what it replaced: the
    // harness handing them back, so a note of his words, not a new turn.
    const carry = by.some((w) => w?.by === "compacted");
    blocks.forEach((b, k) => {
      const who = by[k] || { by: "harness" };
      if (run && run.by !== who.by) run = null;
      if (b.type === "tool_result") { if (only !== "words") result(s, b, who.stopped); return; }
      if (only === "results") return;
      closeGroup(s);
      if (b.type === "image") { into.append(image(b.source)); return; }
      if (b.type !== "text" || who.by === "label") return;
      const text = b.text || "";
      if (who.by === "max" && carry) {
        if (run) { run.text += `\n${text}`; run.el.lastChild.replaceWith(quiet(run.text, true)); return; }
        run = { by: "max", text, el: el("div", "note kept") };
        const w = el("span", "who", "Max wrote");
        w.title = `Carried from the work it replaced; he wrote it at ${clock(who.at)}`;
        run.el.append(w, quiet(text, true));
        into.append(run.el);
      } else if (who.by === "max") {
        if (run) { $(".bubble", run.el).textContent += `\n${text}`; return; }
        run = { by: "max", el: said(text, clock(who.at)) };
        // His message: edit it, unless the agent finished and is read-only.
        if (!carry && !s.past && !readOnly(t) && !$(".moves", into)) {
          const bubble = $(".bubble", run.el);
          run.el.append(moves([
            ["edit", "Edit", "Edit this message: it stops if it is working, the box holds it, and sending replaces it and what followed", () => editMessage(t.id, parent, bubble.textContent)],
          ]));
        }
        into.append(run.el);
      } else if (who.by === "prompt") {
        into.append(prompted(who.prompt, text));
      } else if (who.by === "compacted") {
        // The harness's framing is its note; the summary is the agent's
        // own, one row like a tool call's, opened to all of it.
        const carried = text.match(/^What you carried:\n\n([\s\S]*)$/);
        if (!carried) { into.append(note(text)); return; }
        const detail = el("div", "detail");
        detail.append(markdown(carried[1]));
        const card = el("div", "fold one");
        card.append(foldRow("Carried", firstLine(carried[1]), "", detail));
        into.append(card);
      } else if (who.by === "brief" || who.by === "mandate") {
        if (!run) {
          run = { by: who.by, el: mandateCard(who.by === "brief" ? "The brief its spawn shares" : `From ${byId[t.owner]?.name || "its owner"}`) };
          into.append(run.el);
        }
        $(".body", run.el).append(markdown(text));
      } else into.append(note(text));
    });
    return;
  }
  // The assistant's turn: its words read as prose; its tool uses as steps.
  closeGroup(s);
  for (const b of joined(blocks)) {
    if (b.type === "thinking") {
      if (!b.thinking) continue;
      const d = el("details", "thought"); d.append(el("summary", null, b.thinking.trim()));
      d.title = "Its thinking";
      (s.group ? s.group.el : into).append(d);
    } else if (b.type === "text") {
      closeGroup(s);
      const p = markdown(b.text || "");
      p.classList.add("entry");
      for (const a of p.querySelectorAll('a[title^="cite: "]')) { a.className = "cite"; a.title = a.title.slice(6); }
      const shown = p.cloneNode(true);
      $(".raw-toggle", shown).remove();
      const html = shown.innerHTML;
      const copy = icon("copy", "copy", "Copy");
      copy.onclick = () => copied(copy, b.text || "", html);
      p.append(copy);
      into.append(p);
    } else if (b.type === "tool_use" || b.type === "server_tool_use") {
      step(s, into, b, t);
    } else if (b.type === "web_search_tool_result" || b.type === "web_fetch_tool_result") {
      served(s, b);
    }
  }
  const r = e.response;
  if (r && r.ended) {
    const meta = el("div", "meta");
    for (const [text, title] of [
      [clock(r.ended), "When it ended"], [`${((r.ended - r.sent) / 1000).toFixed(1)}s`, "How long it took"],
      [`${modelName(r.model)}${r.effort ? ` ${r.effort}` : ""}`, "The model, and its effort"],
      [`${kTokens(r.context)} context`, "The context it was sent"], [`${kTokens(r.output)} out`, "What it wrote"],
    ]) { const s = el("span", null, text); s.title = title; meta.append(s); }
    // A turn of only tools keeps its timing on its last step, so a folded group shows one.
    (s.group ? s.group.rows[s.group.rows.length - 1] : into).append(meta);
  }
}

// The root, marked up, as one folded block like a round of tool calls: the
// system prompt as it reads, a section to each of its blocks, then each tool
// by its name and the first line of what it says it does, opened to the rest
// and its parameters.
function rootEntry(e) {
  const d = fold(el("span", "what", `System prompt and ${e.tools?.count ?? "its"} tools`), el("span", "n", modelName(e.model)));
  // Folded it shows only its head, so the rest is fetched and drawn the first time it opens.
  let drawn = false;
  $(".head", d).addEventListener("click", () => {
    if (drawn) return;
    drawn = true;
    rootValues(e).then(([system, tools]) => rootBody(d, system, parse(tools) || []))
      .catch((err) => d.append(broken(`the system prompt and tools of entry ${e.id}`, err)));
  });
  return d;
}
function rootBody(d, text, tools) {
  const system = parse(text);
  for (const b of Array.isArray(system) ? system : [{ text }]) {
    const section = markdown(b.text || "");
    section.classList.add("section");
    d.append(section);
  }
  for (const { name, description = "", input_schema, ...rest } of tools) {
    const [first, ...more] = description.split("\n");
    const detail = el("div", "detail");
    if (more.join("").trim()) detail.append(markdown(more.join("\n")));
    detail.append(params(input_schema || rest));
    d.append(foldRow(name, first, "", detail));
  }
}
// A tool's parameters, each by its name and what it is for, a list of
// records by the fields of each.
function params(schema) {
  const d = el("div", "args");
  for (const [k, p] of Object.entries(schema?.properties || {})) {
    const v = el("div", "v");
    const inner = p.items?.properties ? p.items : p.properties ? p : null;
    if (p.description || !inner) v.append(markdown(p.description || p.type || ""));
    if (inner) v.append(params(inner));
    const f = el("div", "arg");
    f.append(el("span", "k", schema.required?.includes(k) ? k : `${k}?`), v);
    d.append(f);
  }
  return d;
}

// A block that folds to one line, its head, opened to rows that each open
// in turn: a round of tool calls, or the root.
function fold(...head) {
  const d = el("div", "fold folded");
  const h = el("div", "line head");
  h.append(...head);
  h.onclick = () => d.classList.toggle("folded");
  d.append(h);
  return d;
}
function foldRow(name, summary, glimpse, detail) {
  const row = el("div", "row"), line = el("div", "line");
  line.append(el("span", "tool", name));
  // The summary says what the call is for; its arguments are one click further.
  line.append(summary ? el("span", "sum", summary) : el("span", "gist", glimpse));
  line.onclick = () => row.classList.toggle("expanded");
  row.append(line, detail);
  return row;
}

// A compaction, as it happened, where its new context starts: what it
// replaced, drawn once Max scrolls up to it; the harness's words the agent
// compacted on, and its compaction call; then a line across. The new
// context follows: a fresh one's root, then the carry.
const isCarry = (e) => e?.by?.some((w) => w?.by === "compacted");
// The carry whose compaction is drawn before entry `i`, and the checkpoint
// it went back to (none for a fresh context): a fresh context's before its
// root, one onto a checkpoint before itself.
function carryBefore(chain, i) {
  if (chain[i].role === "root") return isCarry(chain[i + 1]) ? { carry: chain[i + 1] } : null;
  return i > 1 && isCarry(chain[i]) ? { carry: chain[i], onto: chain[i - 1].id } : null;
}
function compaction({ carry, onto }, t) {
  const from = carry.by.find((w) => w?.by === "compacted").from;
  const box = el("div", "compaction");
  const earlier = el("div", "earlier", "Earlier context"), last = el("div"), line = el("div", "divider");
  earlier.dataset.from = from;
  line.append(el("span", null, onto ? "Compacted back to a checkpoint" : "Compacted into a new context"));
  box.append(earlier, last, line);
  const s = logState;
  contextOf(from).then((old) => {
    if (!old || logState !== s) return;
    const start = onto ? old.findIndex((e) => e.id === onto) + 1 : 0;
    const end = old.length - 1;
    const call = old[end].role === "assistant" && blocksOf(old[end]).some((b) => b.type === "tool_use" && b.name.startsWith("compact"));
    // The message the call answered: its words show with the call, its
    // results with the calls above that they answer.
    const said = call && end - 1 >= start && old[end - 1].role === "user" ? end - 1 : -1;
    const only = (i) => i === said ? "results" : undefined;
    if (call) {
      line.lastChild.textContent += ` at ${clock(old[end].response?.ended)}`;
      keep(last, () => {
        const s = { rows: new Map(), group: null, past: true };
        if (said >= 0) drawPast(s, last, old, said, said + 1, t, () => "words");
        drawPast(s, last, old, end, end + 1, t);
      });
    } else line.lastChild.textContent = "Full: the harness started the context again";
    const to = call ? end : end + 1;
    if (start >= to) { earlier.remove(); return; }
    earlier.holds = new Set(old.slice(start, to).map((e) => e.id));
    onSight(earlier, () => {
      const body = el("div", "replaced");
      drawPast({ rows: new Map(), group: null, past: true }, body, old, start, to, t, only);
      return body;
    }, true);
  });
  return box;
}
// Entries `from` to `to` of a context that is no longer the task's.
function drawPast(s, into, chain, from, to, t, only = () => undefined) {
  for (let i = from; i < to; i++) {
    const chunk = el("div", "chunk");
    chunk.dataset.entry = chain[i].id;
    drawEntry(s, chunk, chain, i, t, only(i));
    into.append(chunk);
  }
}
// `placeholder` replaced by what `draw` makes, once it is in sight or
// something calls its `draw`; and put back once he is far from it, so the
// log holds only the history near him. The open log's observers say which
// (`openLog`): a placeholder within NEAR screens of the view, above or
// below, is drawn, so one a fling carried past is drawn as well as one he
// reaches, one nested in another is drawn once the one holding it is, and
// one is drawn before he reaches it though the browser says so a frame
// late and a fling covers a screen in a few. One that could only be drawn
// after he reached it (`late`: its context came after) is drawn if it lies
// within FAR screens. What was drawn goes back to its placeholder, as tall
// as it was, once it is FAR screens away, so nothing moves: the browser's
// scroll anchoring does not keep the view when one far above goes. What he
// sees stays put (`keep`).
function onSight(placeholder, draw, late = false) {
  const { inSight, nearby } = theLog();
  placeholder.classList.add("ready");
  placeholder.draw = () => {
    if (!placeholder.isConnected) return;
    inSight.unobserve(placeholder);
    nearby.unobserve(placeholder);
    const body = draw();
    // A turn of the live context, drawn into the log itself, stays.
    if (body.nodeType === Node.ELEMENT_NODE) {
      // Its layout height: the camera's scale skews the rect while a card flies.
      body.unload = () => { nearby.unobserve(body); placeholder.style.height = `${body.offsetHeight}px`; body.replaceWith(placeholder); inSight.observe(placeholder); };
      nearby.observe(body);
    }
    keep(placeholder, () => placeholder.replaceWith(body));
    placeholder.style.height = "";
  };
  (late ? nearby : inSight).observe(placeholder);
}
// A change at `at` that leaves what Max sees where it was. The browser keeps
// his view on the first thing he sees (scroll anchoring) everywhere but
// with the log at its very top; there, a change at the log's start keeps
// what follows it where it was, as it would if he had scrolled up to it,
// and one further down keeps what is above it, as anchoring does.
function keep(at, change) {
  const after = at.nextElementSibling;
  let first = true;
  for (let n = at; first && n !== logEl; n = n.parentElement) first = !n.previousElementSibling;
  if (scrollEl.scrollTop > 0 || !after || !first) return change();
  const y = after.getBoundingClientRect().top;
  change();
  scrollEl.scrollTop += after.getBoundingClientRect().top - y;
}

// Words in a bubble on the right: Max's, or what his user is to an agent.
// When and how they were sent is on hover.
function said(text, when, cls = "") {
  const d = el("div", `entry said ${cls}`);
  const words = parse(text);
  const body = Array.isArray(words) ? words.map((w) => w.type === "image" ? "[image]" : w.text || "").join("\n") : text;
  const bubble = el("div", "bubble", body);
  if (when) bubble.title = when;
  d.append(bubble);
  return d;
}
// A standard prompt, as the act it is: an abandon, his or the agent's
// owner's; in records from before, his Done, and his Stop, which parked
// it. The harness's instruction is a line under it, in full
// when clicked. Other standard prompts are the harness's notes.
const PROMPTS = { Done: "Done", Tidy: "Abandon", Park: "Stop" };
function prompted(prompt, text) {
  if (!PROMPTS[prompt]) return note(text);
  const d = said(PROMPTS[prompt], null, "prompt");
  d.append(quiet(text));
  return d;
}
function note(text) {
  const n = el("div", "note");
  n.append(quiet(text));
  return n;
}
// What its CSS cuts short (`cutShort` says when) opens to all of it at a
// tap on itself, and closes again at another; what fits has no affordance.
// The open log's `cuts` watches each one's size.
function openable(node, cutShort) {
  node.cutShort = cutShort;
  node.addEventListener("click", (e) => {
    if (node.classList.contains("cut") && !e.target.closest("a, button") && !getSelection().toString()) node.classList.toggle("full");
  });
  theLog().cuts.observe(node);
}
// The harness's words, one quiet line of Markdown. Max's words it hands
// back are plain, as his bubbles are.
function quiet(text, plain) {
  const q = plain ? el("div", "prose") : markdown(text.replace(/^\[harness\] /, ""));
  if (plain) q.append(el("div", "plain", text));
  q.classList.add("quiet");
  openable(q, () => {
    const parts = [...q.children].filter((c) => !c.matches(".raw-toggle"));
    return parts.length > 1 || parts.some((c) => c.scrollWidth > c.clientWidth || c.scrollHeight > c.clientHeight + 1 || (c.matches(".plain") && c.textContent.includes("\n")));
  });
  return q;
}
// What Max copies: the Markdown as plain text, and as rich text where it
// is pasted somewhere that takes it.
async function copied(button, text, html) {
  const item = window.ClipboardItem && new ClipboardItem({
    "text/plain": new Blob([text], { type: "text/plain" }), "text/html": new Blob([html], { type: "text/html" }),
  });
  await (item ? navigator.clipboard.write([item]) : navigator.clipboard.writeText(text));
  $("svg", button).innerHTML = ICONS.tick;
  setTimeout(() => { $("svg", button).innerHTML = ICONS.copy; }, 1200);
}

// One response's tool calls, with no words between them, are one block, folded
// to what they did: each call's summary in turn, or the tools' names when
// the calls have none. A block of one call is just its row.
function step(s, into, b, t) {
  if (!s.group) {
    const g = fold();
    s.group = { el: g, head: $(".head", g), rows: [] };
    into.append(g);
  }
  const row = toolRow(s, b, t);
  s.group.el.append(row);
  s.group.rows.push(row);
  groupHead(s.group);
}
function groupHead(g) {
  const n = g.rows.length;
  g.el.classList.toggle("one", n === 1);
  if (n === 1) return;
  const what = el("span", "what");
  what.append(...g.rows.flatMap((r, i) => [...(i ? [" → "] : []), el("span", "tool", $(".tool", r).textContent)]));
  g.head.replaceChildren(what, el("span", "n", `${n} calls`));
}
function closeGroup(s) { s.group = null; }

const FILES = /\.(md|markdown|svg|html?|txt|json|rs|py|js|ts|toml|ya?ml|sh|css)$/i;
// A call's row: its tool, the agent's summary of it (its input's last
// field, `summary`), and a glimpse of its real arguments; opened, its input
// and result. A compaction carries on with its `carry`; one recorded before
// `carry` existed has its text in `summary` instead.
function toolRow(s, b, t) {
  let input = b.input || {};
  if (b.name.startsWith("compact") && input.carry === undefined) {
    const { summary: carry, ...rest } = input;
    input = { ...rest, carry };
  }
  const inner = b.name === "background" ? input.input || {} : input;
  const name = b.name === "background" ? `${input.tool} ↷` : b.name;
  const said = input.summary ?? inner.summary;
  const summary = typeof said === "string" ? said : "";
  const detail = el("div", "detail");
  detail.append(readable(unsummarised(input, b.name === "background")));
  const row = foldRow(name, summary, gist(inner), detail);
  const line = $(".line", row);
  // A compaction call has no result: the context it would go to is gone.
  const compact = b.name.startsWith("compact");
  line.append(el("span", compact ? "st" : "st run", compact ? "✓" : ""));
  const path = inner.path;
  if (path && FILES.test(path) && (b.name === "write" || input.tool === "write")) {
    const open = icon("open", "open-file", "Open"); open.onclick = (e) => { e.stopPropagation(); viewFile(path, inner.content); };
    line.insertBefore(open, line.lastChild);
  }
  // A present: the page it put in front of Max, as it stands now.
  if (b.name === "present" && detailOf(t.id).page !== null) {
    const open = icon("open", "open-file", "Go to the page");
    open.onclick = (e) => { e.stopPropagation(); s.follow = false; toSheet(false); };
    line.insertBefore(open, line.lastChild);
  }
  // What a spawn or add_sibling started, under its parameters.
  if (b.name === "spawn" || b.name === "add_sibling" || (b.name === "background" && input.tool === "spawn")) {
    row.members = el("div", "members");
    row.append(row.members);
  }
  s.rows.set(b.id, { row, b, inner, results: new Map(), open: new Set() });
  fillMembers(s, b.id);
  return row;
}
function unsummarised(input, wrapped) {
  const { summary: _summary, ...rest } = input;
  if (wrapped && rest.input && typeof rest.input === "object") { const { summary: _summary, ...inner } = rest.input; rest.input = inner; }
  return rest;
}
// What the provider's web search or fetch found, in the row of its use.
function served(s, b) {
  const r = s.rows.get(b.tool_use_id);
  if (!r) return;
  const c = b.content, failed = c && !Array.isArray(c) && c.error_code;
  const st = $(".st", r.row);
  st.className = `st${failed ? " bad" : ""}`;
  st.textContent = failed ? "Failed" : "✓";
  const found = Array.isArray(c) ? c.filter((x) => x.url) : c?.url ? [{ url: c.url, title: c.content?.title }] : [];
  const out = el("div", "io found");
  if (failed) out.textContent = c.error_code;
  for (const x of found) {
    const a = el("a", null, x.title || x.url);
    a.href = x.url; a.target = "_blank"; a.rel = "noopener";
    const li = el("div"); li.append(a, el("span", "host", ` ${new URL(x.url).host}${x.page_age ? `, ${x.page_age}` : ""}`)); out.append(li);
  }
  $(".detail", r.row).append(out);
}
// Consecutive text blocks read as one passage: a cited answer comes as
// many small blocks, each cited one followed by links to its sources.
function joined(blocks) {
  const out = [];
  for (const b of blocks) {
    if (b.type !== "text") { out.push(b); continue; }
    const urls = [...new Set((b.citations || []).map((c) => c.url).filter(Boolean))];
    const text = (b.text || "") + urls.map((u) => {
      const title = (b.citations.find((c) => c.url === u)?.title || u).replace(/["\\]/g, "");
      return ` [${new URL(u).host.replace(/^www\./, "")}](${u} "cite: ${title}")`;
    }).join("");
    const prev = out[out.length - 1];
    if (prev?.type === "text") prev.text += text;
    else out.push({ type: "text", text });
  }
  return out;
}
// The agents a call started: a pill to each while it works, and once it
// is done a line, opened to its part of the call's result. Each name goes
// to the agent. A part no agent here answers to (one the map has not
// shown yet) is a line by its name alone.
function fillMembers(s, toolUse, started = view.tasks.filter((x) => x.started_by === toolUse)) {
  const r = s.rows.get(toolUse);
  if (!r?.row.members) return;
  const members = started.toSorted(order);
  const partOf = (m) => r.results.has(m.name) ? m.name : shortName(m);
  const key = JSON.stringify([members.map((m) => [m.id, look(m).cls, glyph(m), shortName(m)]), [...r.results.keys()], [...r.open]]);
  if (r.row.members.dataset.key === key) return;
  r.row.members.dataset.key = key;
  const working = members.filter((m) => !isDone(m) && !r.results.has(partOf(m)));
  const named = new Set(members.map(partOf));
  const lines = [
    ...members.filter((m) => !working.includes(m)).map((m) => memberLine(r, partOf(m), m)),
    ...[...r.results.keys()].filter((n) => !named.has(n)).map((n) => memberLine(r, n, null)),
  ];
  const pills = el("div", "chips");
  pills.append(...working.map(chip));
  r.row.members.replaceChildren(...lines, ...(working.length > 0 ? [pills] : []));
}
function memberLine(r, name, m) {
  const said = r.results.get(name);
  const d = el("div", `member${r.open.has(name) ? " open" : ""}${said === undefined ? "" : " has"}`);
  const line = el("div", "line");
  line.append(m ? chip(m) : el("span", "tool", name), el("span", "gist", said === undefined ? "" : firstLine(said)));
  if (said !== undefined) line.onclick = (e) => { if (e.target.closest("a")) return; if (!r.open.delete(name)) r.open.add(name); d.classList.toggle("open"); };
  d.append(line);
  if (said !== undefined) d.append(markdown(said));
  return d;
}
const firstLine = (text) => text.split("\n").map((l) => l.replace(/^[#>*\-\s]+/, "").replace(/[*_`]/g, "")).find((l) => l.trim()) || "";
function chip(m) {
  const l = look(m);
  const a = el("a", `chip ${l.cls}`);
  a.href = `#${m.id}`;
  a.onclick = (e) => { if (e.button || e.ctrlKey || e.metaKey) return; e.preventDefault(); go(m.id); };
  a.append(paint(el("span", "d", glyph(m)), m), shortName(m));
  a.title = l.text;
  return a;
}
// A scope's result, each agent's part under its name (harness-program's
// `meta::result`): `## name` alone in a text block, for a name the call
// gave, then what it said.
function parts(content, names) {
  if (!Array.isArray(content)) return null;
  const out = new Map();
  let name = null;
  for (const b of content.map((x) => x.type === "text" ? x.text : `[${x.type}]`)) {
    const head = /^## ([^\n]+)$/.exec(b);
    if (head && names.has(head[1])) { name = head[1]; out.set(name, ""); continue; }
    if (name === null) return null;
    out.set(name, [out.get(name), b].filter((x) => x).join("\n\n"));
  }
  return out;
}
// Moving the chat: a row of small buttons under an entry, refused with
// the reason while the task cannot move.
function moves(list) {
  const row = el("div", "moves");
  for (const [glyph, label, title, run] of list) {
    const b = el("button", "mv");
    b.innerHTML = `<svg viewBox="0 0 24 24">${ICONS[glyph]}</svg>`;
    b.append(label);
    b.type = "button"; b.title = title;
    b.onclick = (ev) => { ev.stopPropagation(); run(); };
    row.append(b);
  }
  return row;
}
// Each drawn entry's versions, drawn anew: the arrows between its siblings,
// and how many times the model gave it, when more than once.
function markVersions(s, ...only) {
  for (const r of only.length ? only : s.rendered) {
    if (!r.el) continue;
    $(".versions", r.el)?.remove();
    const v = s.versions?.[r.id];
    if (v) r.el.prepend(versionArrows(v, r.el.dataset.role));
  }
}
function versionArrows(v, role) {
  const d = el("div", `versions ${role}`);
  const go = (to, word) => {
    const b = el("button", "mv", word);
    b.type = "button"; b.disabled = !to;
    b.title = word === "‹" ? "The version before" : "The version after";
    b.onclick = (ev) => { ev.stopPropagation(); moveBack(to); };
    return b;
  };
  if (v.of) d.append(go(v.prev, "‹"), el("span", "n", `${v.n}/${v.of}`), go(v.next, "›"));
  if (v.tries) {
    const n = el("span", "tries", `Said ${v.tries} times`);
    n.title = `Asked ${v.tries} times: the model gave these same words each time`;
    d.append(n);
  }
  return d;
}
// Why the task cannot be moved now, if it cannot. One that is working can
// be once it stops: an edit stops it first.
export function unmovable(t) {
  if (!t) return "no task";
  if (isDone(t)) return "it has finished";
  if (t.waiting?.kind === "starting") return "it is starting";
  return null;
}
export const working = (t) => ["model", "calls"].includes(t.waiting?.kind);
// Another version: one that is working stops first, and moves there once
// the stop has landed, since a task moves only while it waits.
async function moveBack(to) {
  const s = logState, t = byId[s?.id];
  const blocked = unmovable(t);
  if (blocked) return say(`Version: ${blocked}`, true);
  if (!to) return;
  if (working(t)) {
    s.back = to;
    const why = await act(halt(t));
    if (why) { s.back = null; say(`Version: ${why}`, true); }
    return;
  }
  const why = await act({ Task: [t.id, { Moved: { Back: { to } } }] });
  if (why) say(`Version: ${why}`, true);
}

// How a call ended, on its row: stopped on request is quiet, not a failure.
function ended(row, how) {
  const st = $(".st", row);
  st.className = `st${how === "failed" ? " bad" : ""}`;
  st.textContent = { completed: "✓", stopped: "Stopped" }[how] ?? "Failed";
  // Its output stays open as far as it got, but no longer as live.
  row.classList.replace("live", "watched");
}
// A tool use's result, shown in its row: again, if a move back drew it anew.
function result(s, b, stopped) {
  const r = s.rows.get(b.tool_use_id);
  if (!r) return;
  for (const old of r.row.querySelectorAll(".res")) old.remove();
  // A call watched live folds when it settles, so its output does not stay in the chat.
  if (r.row.classList.contains("live") || r.row.classList.contains("watched")) r.row.classList.remove("live", "watched", "expanded");
  const text = typeof b.content === "string" ? b.content : (b.content || []).map((x) => x.type === "text" ? x.text : `[${x.type}]`).join("\n");
  const failed = b.is_error && !stopped;
  ended(r.row, stopped ? "stopped" : failed ? "failed" : "completed");
  const detail = $(".detail", r.row);
  const fields = parse(text);
  const out = fields && typeof fields === "object" ? readable(fields) : el("div", "io", text);
  out.classList.add("res");
  if (failed) out.classList.add("err");
  const path = r.inner.path;
  if (r.b.name === "read" && path && /\.(md|markdown|svg|html?)$/i.test(path) && !b.is_error) {
    const raw = text.split("\n").map((l) => l.replace(/^\s*\d+[\t│|:] ?/, "")).join("\n");
    const open = icon("open", "open-file res", "Open");
    open.onclick = (e) => { e.stopPropagation(); viewFile(path, raw); };
    $(".line", r.row).insertBefore(open, $(".st", r.row));
  }
  // A spawn's result is its agents' parts, each in its agent's line.
  const byAgent = r.b.name === "spawn" && !failed ? parts(b.content, new Set(memberNames(r.inner))) : null;
  if (byAgent) { r.results = byAgent; fillMembers(s, b.tool_use_id); return; }
  for (const x of Array.isArray(b.content) ? b.content : []) if (x.type === "image") detail.append(image(x.source, "res", r.row));
  detail.append(out);
}
// The names of the members a spawn's input starts: its forks, resumes and
// fresh agents by role, or, in a record from before, its one list of tasks.
function memberNames(input) {
  const { brief: _brief, quotes: _quotes, ...roles } = input.start || {};
  return [...(input.tasks || []), ...(input.fork || []), ...Object.values(roles).flat()].map((x) => x.name)
    .concat((input.resume || []).map((x) => x.agent));
}
// An image of the log, from where the face serves it, sized before it
// comes so the log does not move when it does. It is fetched only once it
// is about to be seen: once `near` (the image itself, or the folded tool
// call it is in, one tap from showing it) is within `ahead` screens of the view.
// One that fails keeps its room, and is fetched again once the device is
// back online.
// The open log's `soon` watches where each waits.
function image(source, cls, near) {
  const img = el("img", cls);
  if (source?.width !== undefined) { img.width = source.width; img.height = source.height; img.style.aspectRatio = `${source.width} / ${source.height}`; }
  img.dataset.src = source?.url ?? "";
  img.onerror = () => {
    fail("loading a picture the brain holds", `${img.dataset.src} did not load`);
    addEventListener("online", () => { img.src = img.dataset.src; }, { once: true });
  };
  const at = near ?? img;
  at.waiting = [...(at.waiting ?? []), img];
  theLog().soon.observe(at);
  return img;
}
// A tool's input, or a result that is data, as it reads: each field by its
// name, an empty one left out; a string as text (an agent's own words as
// markdown), code as a block; a list or a record as fields of its own.
const CODE = new Set(["command", "content", "code", "script", "patch", "old", "new", "old_string", "new_string"]);
const WORDS = new Set(["mandate", "brief", "note", "text", "message", "question", "prompt", "description"]);
function readable(value, key) {
  if (typeof value === "string") {
    if (CODE.has(key)) return el("div", "io", value);
    if (WORDS.has(key)) { const m = markdown(value); m.classList.add("v"); return m; }
    return el("div", value.includes("\n") ? "v long" : "v", value);
  }
  if (!value || typeof value !== "object") return el("div", "v code", JSON.stringify(value));
  const d = el("div", "args");
  for (const [k, v] of Object.entries(value)) {
    if (v === "" || v == null) continue;
    const f = el("div", "arg");
    f.append(el("span", "k", Array.isArray(value) ? `${+k + 1}` : k), readable(v, k));
    d.append(f);
  }
  return d;
}

// A file an agent wrote or read, shown as itself beside the log.
function viewFile(path, content) {
  const v = $(".viewer", panel);
  v.hidden = false;
  const head = el("header");
  const raw = el("button", "btn", "Raw"), close = el("button", "x"); close.title = "Close";
  // Markdown has its own Raw.
  raw.hidden = /\.(md|markdown)$/i.test(path);
  head.append(el("span", "path", path), raw, close);
  const body = el("div", "content");
  const show = (asRaw) => {
    body.className = "content";
    if (asRaw) body.replaceChildren(el("div", "io", content));
    else if (/\.svg$/i.test(path)) { const img = el("img"); img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(content)}`; img.style.maxWidth = "100%"; body.replaceChildren(img); }
    else if (/\.html?$/i.test(path)) { const f = el("iframe"); f.sandbox = ""; f.srcdoc = content; body.className = "content frame"; body.replaceChildren(f); }
    else if (/\.(md|markdown)$/i.test(path)) body.replaceChildren(markdown(content));
    else body.replaceChildren(el("div", "io", content));
  };
  let asRaw = false;
  raw.onclick = () => { asRaw = !asRaw; raw.classList.toggle("armed", asRaw); show(asRaw); };
  close.onclick = () => { v.hidden = true; };
  show(false);
  v.replaceChildren(head, body);
}

// What is not in the context yet: what is streaming now, what Max sent that
// the agent has not read, how it went wrong.
function renderTail(s, t) {
  let tail = $(".tail", logEl);
  if (!tail) { tail = el("div", "tail"); logEl.append(tail); }
  if (s.rows.size) {
    const by = new Map();
    for (const x of view.tasks) if (x.started_by != null) (by.get(x.started_by) ?? by.set(x.started_by, []).get(x.started_by)).push(x);
    for (const [id] of s.rows) fillMembers(s, id, by.get(id) ?? []);
  }
  logEl.classList.toggle("unversionable", unmovable(t) !== null);
  // Running calls of the round: their rows show them running.
  for (const c of t.waiting?.kind === "calls" ? t.waiting.calls : []) {
    if (c.children.length || c.use == null) continue;
    const r = s.rows.get(c.use);
    if (r && c.status === "running") followCall(s, c, r.row);
  }
  const { pending, settled } = detailOf(t.id);
  // Settled, and not read yet: each row says how it ended at once.
  for (const c of settled) {
    const r = s.rows.get(c.use);
    if (r) ended(r.row, { completed: "completed", interrupted: "stopped" }[c.outcome] ?? "failed");
  }
  drawCuts(s, t, 0, s.rendered.length);
  const parts = [];
  if (t.waiting?.kind === "model") parts.push(followModel(s, t.waiting.call));
  else stopModel(s);
  showBlob(t);
  // Not read yet: dashed, until the request that reads it.
  for (const p of pending) {
    const when = `${clock(p.at)}${p.from ? `, from ${p.from}` : ""}, not read yet`;
    const words = p.prompt ? said(PROMPTS[p.prompt] || p.prompt, when, "queued-words prompt") : said(p.content, when, "queued-words");
    if (p.id) words.append(moves([["undo", "Take back", "Take these words back before it reads them: they go back into your draft", () => takeBack(t.id, p.id, p.content)]]));
    parts.push(words);
  }
  // Sent from this tab, and not yet taken by a brain.
  const unsent = sending(t.id);
  for (const p of unsent) parts.push(said(p.content, `${clock(p.at)}, not sent yet: waiting for the brain`, "queued-words"));
  if (!t.head && !isDone(t)) parts.push(t.owner ? unread(t) : said(mandateOf(t.id).text, "Not read yet", "queued-words"));
  const bad = trouble(t);
  if (bad) parts.push(el("div", "entry card ended", bad));
  const o = t.outcome;
  if (o?.kind === "failed") parts.push(el("div", "entry card ended", `Failed: ${o.reason}`));
  const key = JSON.stringify([t.waiting?.kind, t.waiting?.call, pending, unsent, bad, o, t.head]);
  // The live text's holder is the same while the same request streams.
  if (s.tail !== key) {
    s.tail = key;
    tail.replaceChildren(...parts);
  }
}

// A reply Max's Stop cut, as far as it streamed, after the entry it was
// sent from, marked quietly as stopped: for drawn entries `from` to `to`.
function drawCuts(s, t, from, to) {
  for (const c of detailOf(t.id).cuts) {
    const i = s.rendered.findIndex((r) => r.id === c.after), at = s.rendered[i]?.el;
    if (i < from || i >= to || !at || $(".cut > .stopped", at)) continue;
    const p = markdown(c.text);
    p.classList.add("entry", "cut");
    p.append(el("span", "stopped", "Stopped"));
    closeGroup(s);
    at.append(p);
  }
}

// The log ends in its blob (`blobs.js`): what it waits on, its compactions
// as on its map node, and a disk for each piece of data; still once the
// chat is idle. It sits big below the last entry; scrolled past, it docks small on the line above the entry box.
// Where it is and how big is the scroll's alone (`card.css`). Beside its
// microphone grow Max's controls (`controlsOf`): Stop while the loop runs,
// Interrupt while his words wait unread. A tap is on the blob or nothing,
// on either side of the line, and acts on the ball whose region it is in
// (`blobs.js`'s `at`): on the centre it goes to the bottom, on the
// microphone it starts or stops dictation and goes to the bottom, and on a
// control it writes it (`actionsOf`). A mouse over a ball swells it and
// names its action (`keys` makes each a button too).
const blobSession = session(), dock = $(".pane > .dock", panel), pane = dock.parentElement;
let blobs, blobBox = null, blobTask = null, actions = [];
function actionsOf(t) {
  const out = [{ ball: "centre", label: "Scroll to the bottom", run: toBottom }];
  if (readOnly(t)) return out;
  if (can.dictation) out.push({ ball: "max", get label() { return micOn ? "Stop dictating" : "Dictate"; }, run: () => { toBottom(); dictate(false); } });
  for (const c of controlsOf(t)) out.push({ ball: c.ball, label: c.label, run: async () => { const why = await act(c.facts); if (why) say(`${c.label}: ${why}`, true); } });
  return out;
}
// While a chat's log loads its blob waits, loading, in the middle of the
// empty log (`card.css`); once the log is drawn it glides from there to its
// place below the last entry, and shows the chat's state.
function load(t) { pane.classList.add("loading"); showBlob(t); }
function settle(t) {
  const from = dock.getBoundingClientRect().top;
  pane.classList.remove("loading");
  showBlob(t);
  if (reduced()) return;
  dock.animate([{ translate: `0 ${from - dock.getBoundingClientRect().top}px` }, { translate: "0 0" }], { duration: 700, easing: "cubic-bezier(.3, 0, .2, 1)" });
}
function showBlob(t) {
  if (blobs === undefined) blobs = layer(dock);
  dock.hidden = !blobs;
  actions = actionsOf(t);
  showKeys();
  if (!blobs) return;
  if (!blobBox) dock.append(blobBox = blobs.add(128, blobSession));
  dress(blobSession, t, blobTask !== t.id, pane.classList.contains("loading") ? "loading" : undefined);
  blobSession.offer(actions.slice(1).map((a) => a.ball));
  blobTask = t.id;
}
// Each action as a button too, for a keyboard and a screen reader, which
// see nothing of a ball (`card.css` shows one only while it has the
// keyboard's focus, or always with no blob to draw); focused, it swells
// its ball. Made again only when the balls change, so one with focus
// keeps it while the chat moves on; named again as the microphone turns
// on and off (`compose.js`).
const keys = pane.appendChild(el("div", "keys"));
export function showKeys() {
  if (actions.map((a) => a.ball).join() !== [...keys.children].map((b) => b.dataset.ball).join()) {
    keys.replaceChildren(...actions.map(({ ball }) => {
      const b = el("button");
      b.dataset.ball = ball;
      // Its action is gone if the chat moved on since the button was made.
      b.onclick = () => actions.find((a) => a.ball === ball)?.run();
      b.onfocus = () => blobBox && blobs.hover(blobBox, ball);
      b.onblur = () => blobBox && blobs.hover(blobBox, null);
      return b;
    }));
  }
  actions.forEach((a, k) => { keys.children[k].textContent = a.label; });
}
// Its layer (a GL context) costs ~20 ms on a phone slowed 4x: made while the page idles
// (Safari has no requestIdleCallback: soon after it starts), not on the first tap.
(self.requestIdleCallback ?? setTimeout)(() => { if (blobs === undefined) blobs = layer(dock); });
// The ball of the blob a pointer is on, or null.
const ballAt = (e) => (blobBox && !dock.hidden && !pane.classList.contains("loading") ? blobs.at(blobBox, e.clientX, e.clientY) : null);
// Before anything under it sees the tap: a press on a ball focuses nothing
// and selects nothing, and the click that ends it is the ball's alone. The
// ball is the one under the press: a touch's click can land a few px away,
// moved towards something the browser thinks clickable.
let pressed = null;
panel.addEventListener("pointerdown", (e) => { pressed = ballAt(e); if (pressed) e.preventDefault(); }, true);
panel.addEventListener("pointercancel", () => { pressed = null; }, true);
panel.addEventListener("click", (e) => {
  const ball = e.detail ? pressed : null; // a keyboard's click had no press
  pressed = null;
  if (!ball) return;
  e.preventDefault(); e.stopPropagation();
  // Its action is gone if the chat moved on between the press and the click.
  actions.find((a) => a.ball === ball)?.run();
}, true);
// The ball a mouse is over: swollen, its action named in a hint over the
// blob (`hints.js`), and the pointer shows it can be clicked (`card.css`).
function point(ball) {
  if (ball === (panel.dataset.ball ?? null)) return;
  if (ball) panel.dataset.ball = ball; else delete panel.dataset.ball;
  aim(blobBox, ball === null ? null : actions.find((a) => a.ball === ball)?.label ?? null);
  if (blobBox) blobs.hover(blobBox, ball);
}
panel.addEventListener("pointermove", (e) => { if (e.pointerType === "mouse") point(ballAt(e)); });
panel.addEventListener("pointerleave", (e) => { if (e.pointerType === "mouse") point(null); });
// How small the scroll has docked the blob (`card.css`), so its controls
// stay big enough to read: the share of the scroll's last 72 px in view.
const docking = CSS.supports("animation-timeline: scroll()") && new IntersectionObserver(([e]) => blobSession.scaled(96 / 128 + e.intersectionRatio * (1 - 96 / 128)),
  { root: scrollEl, threshold: [...Array(13).keys()].map((k) => k / 12) });
if (docking) docking.observe($(".end", panel));
// How loud Max is while he dictates, 0 to 1; null when he is not.
export const hear = (level) => blobSession.hear(level);
const toBottom = () => scrollEl.scrollTo({ top: scrollEl.scrollHeight, behavior: "smooth" });
function unread(t) {
  const c = mandateCard(`From ${byId[t.owner]?.name || "its owner"}`);
  $(".body", c).append(markdown(mandateOf(t.id).text));
  return c;
}
// A card of an agent's brief or mandate, cut short when long.
function mandateCard(title) {
  const c = el("div", "entry card mandate"), body = el("div", "body");
  c.title = title;
  c.append(body);
  openable(c, () => body.scrollHeight > body.clientHeight + 1);
  return c;
}

// The log keeps to its end while Max is there, so live text scrolls into
// view; once he scrolls up, by however little, it stays where he is, so a
// finger dragging the log up is never pulled back down, and reaching the
// end again keeps to it. The browser does it: it keeps his view on what he
// sees as the log changes (scroll anchoring), and at the end the first
// thing it sees is the anchor, the scroll's last pixel (`card.css`). The
// page, below the history, ends the chat, so reading it keeps the history's
// end, and he stays where he is on the page while the history grows above
// (sheet.js). The browser anchors nothing in a scroll at its top, so a log
// outgrowing the view is taken to its end here; nor does it keep the end
// when the view shrinks from below (a phone's keyboard opening, the entry
// box growing), so that is done here too, as the browser says it resized,
// before it says whether the end is still in view.
let atEnd = true, tall = 0;
new IntersectionObserver(([e]) => { atEnd = e.isIntersecting; }, { root: scrollEl }).observe($(".anchor", panel));
new ResizeObserver(([e]) => {
  if (atEnd && e.contentRect.height < tall) scrollEl.scrollTop = scrollEl.scrollHeight;
  tall = e.contentRect.height;
}).observe(scrollEl);
function stick(change) {
  const outgrows = atEnd && scrollEl.scrollTop === 0;
  change();
  if (outgrows || logState?.follow) scrollEl.scrollTop = scrollEl.scrollHeight;
  // Followed to where its reading starts: a page not yet landed on, at its
  // top; otherwise the live end.
  if (logState?.follow) { toSheet(!sheetUnseen(byId[logState.id])); logState.follow = false; }
}

// A request streaming, or a command printing: neither is a fact. Each
// arrives on the link as pieces of the stream's text from a byte offset, for
// the streams of the open card alone; the tab says what it holds of each as
// it links, so a relink sends only the rest (`liveHeld`). A stream's text is
// kept while the card that shows it is open. A brain from before pieces
// sends every stream's chunks, all of them again after a relink: appended.
const utf8 = new TextEncoder(), text8 = new TextDecoder();
// Takes in a piece; false if it starts past what is held, so text is missing.
// With no card open, none is wanted, and none is held: the face sends
// pieces only for the open card (`Focus`), so those that come with none open
// were sent in the round trip after it closed, and are dropped.
export function liveArrived(l) {
  if (!logState) return true;
  const { pieces, watchers } = logState;
  if (!l.stream) {
    const [kind] = Object.keys(l), key = `${kind}:${l[kind].call}`;
    const text = (pieces.get(key)?.text || "") + l[kind].chunk;
    pieces.set(key, { text });
    watchers.get(key)?.(text);
    return true;
  }
  const { stream, at, chunk } = l, [kind] = Object.keys(stream.running), key = `${kind}:${stream.running[kind]}`;
  let p = pieces.get(key);
  if (p?.stream?.attempt !== stream.attempt) pieces.set(key, p = { stream, bytes: 0, text: "" }); // a new run starts afresh
  if (at > p.bytes) return false;
  const bytes = utf8.encode(chunk);
  if (at + bytes.length <= p.bytes) return true;
  p.text += at === p.bytes ? chunk : text8.decode(bytes.subarray(p.bytes - at));
  p.bytes = at + bytes.length;
  watchers.get(key)?.(p.text);
  return true;
}
// How much of each stream the tab holds: `[stream, bytes]`.
export const liveHeld = () => [...logState?.pieces.values() ?? []].filter((p) => p.stream).map((p) => [p.stream, p.bytes]);
// A whole view on a new link. A brain before pieces sends every chunk again,
// so all the text held goes (`all`, the text of pieces too, after a rollback
// mid-stream); one that sends pieces carries on from what the tab holds.
export function liveReset(all) {
  if (!logState) return;
  const { pieces, watchers } = logState;
  for (const [key, p] of pieces) if (all || !p.stream) { pieces.delete(key); watchers.get(key)?.(""); }
}
function watch(s, key, f) { s.watchers.set(key, f); f(s.pieces.get(key)?.text || ""); }
// The request streaming into log `s`'s live end, drawn at most every 80 ms.
function followModel(s, call) {
  if (s.model?.call === call) return s.model.holder;
  stopModel(s);
  const holder = el("div", "entry live-holder");
  const prose = el("div", "prose");
  holder.append(prose);
  let text = "";
  const m = s.model = { call, holder, timer: null };
  watch(s, `Model:${call}`, (t) => {
    text = t;
    blobSession.packet();
    if (m.timer) return;
    m.timer = setTimeout(() => {
      m.timer = null;
      stick(() => { prose.innerHTML = proseHtml(text); });
    }, 80);
  });
  return holder;
}
function stopModel(s) {
  if (!s.model) return;
  s.watchers.delete(`Model:${s.model.call}`);
  clearTimeout(s.model.timer);
  s.model = null;
}
function followCall(s, c, row) {
  if (s.calls.has(c.id)) return;
  // Shown while it runs, even in a folded block; its result replaces it.
  const out = el("div", "io res");
  $(".detail", row).append(out);
  row.classList.add("expanded", "live");
  s.calls.add(c.id);
  watch(s, `Call:${c.id}`, (raw) => { blobSession.packet(); stick(() => { out.textContent = screen(raw); }); });
}
// A command's output as a terminal would leave it: only the last screenful.
function screen(raw) {
  const lines = raw.replace(/\r\n/g, "\n").split("\n").map((l) => l.slice(l.lastIndexOf("\r") + 1));
  return (lines.length > 12 ? [`[${lines.length - 12} earlier lines]`, ...lines.slice(-12)] : lines).join("\n");
}

