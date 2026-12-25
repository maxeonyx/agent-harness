import { $, capital, el, fail, icon, ICONS, kTokens, panel, parse, report, touch, windowSize } from "./base.js";
import { now, past, waker } from "./clock.js";
import { act, can, dial, digest, tab, UPLINK } from "./tab.js";
import { byId, isDone, shortName, view } from "./map.js";
import { NEW, resume } from "./card.js";
import { hear, renderLog, rootOf, showKeys, unmovable, working } from "./log.js";
import { halt } from "./actions.js";
import { newRole, startFork, startNew } from "./newchat.js";
import { sameOn, saidOn, thumb } from "./looking.js";
import { came, cutAt, cutDictated, nextCut, onNow, rested, revise, uncut } from "./cut.js";

// ─── What Max writes ───────────────────────────────────────────────────────
// One box per open node, and one Send. A press with words in the box
// stages them: they move up to the top of the box, above a divider, and
// the box empties for more. An attachment stages the same way. A press with
// the box empty sends everything staged, read with the task's next request
// even mid-turn; the harness tells the model how far into its work he
// wrote. With a keyboard, Enter is the press and Shift+Enter a new line; on
// a phone Enter is a new line. What is staged and what is typed are the
// draft's, kept by the brain, so they survive a reload and follow Max to
// his phone; while the brain does not yet have every word, a spinner says
// so. A send is a record of this tab like any other: one the brain has not
// taken yet (a relaunch's read-only window) waits in the tab, shown as not
// read yet, and goes once a brain takes it.
// Dictation streams into the box as edits to a live region, which Max can
// edit too: an edit inside it pins the text up to the end of his edit, and
// the words still coming go after it. What fills his window as he writes
// (closeup.js) goes with his words, and shows beside them.
export const compose = $(".compose", panel);
// Whether this tab holds what a reload would lose or cut off: dictation
// under way, or a change not yet saved.
export const holding = () => !!dictation || saving.size > 0;
export let dictation = null;
// Whether a press on the microphone stops dictation, as it shows.
export let micOn = false;
let box = null;
// Until when sending waits, after another device changed the draft.
let lockedUntil = 0;

// Max's drafts, held by the brain: a draft is a message from its first
// pause in typing. Its content is `{staged, text}`: the content blocks
// staged, in order, and the words in the box; and `on`, what he said the
// words in the box on, if anything (looking.js). This tab keeps what it
// changed until the brain has included it; then the draft's row holds it.
// `known` is what the draft's row has said that this tab wrote or changed:
// anything else there is another device's, not to be written over. It is
// null after a reload, which forgets.
const local = new Map();  // draft id -> { staged, text, v, known }
const bound = new Map();  // session -> the draft this tab writes to
const saving = new Map(); // session -> its pending save: { timer, by }, saved by then at the latest
const leaving = new Set(); // drafts being sent or thrown away: no longer the box's
const beside = new Set(); // drafts that lay open as another was sent: the box takes one only when Max does
const parsed = new Map(); // draft id -> its row's text, parsed
const empty = () => ({ staged: [], text: "" });
const rowsOf = (session) => (view?.drafts || []).filter((d) => d.session === session);
const rowOf = (session, id) => rowsOf(session).find((d) => d.id === id);
function draftOf(session) {
  const id = bound.get(session);
  if (id && !leaving.has(id) && (local.has(id) || rowsOf(session).some((d) => d.id === id))) return id;
  const open = rowsOf(session).filter((d) => !d.held && !leaving.has(d.id) && !beside.has(d.id));
  const pick = open.length ? open[open.length - 1].id : null;
  if (pick) bound.set(session, pick); else bound.delete(session);
  return pick;
}
function contentOf(id) {
  if (!id) return empty();
  if (local.has(id)) return local.get(id);
  const raw = (view?.drafts || []).find((d) => d.id === id)?.text || "{}";
  if (parsed.get(id)?.raw === raw) return parsed.get(id).c;
  const said = parse(raw);
  // A held Send's words are the content blocks it sent: staged again.
  const c = Array.isArray(said) ? { staged: said, text: "" } : { ...empty(), ...said };
  parsed.set(id, { raw, c });
  return c;
}
// Whether a session holds words of Max's he has not sent: typed, staged, or
// held when it could not take them. An empty draft is none. The map marks its
// name with a pencil, and says UNSENT where it says more of it.
export const UNSENT = "You have words here you haven't sent";
export const unsent = (session) => rowsOf(session).some((d) => {
  const c = !leaving.has(d.id) && contentOf(d.id);
  return c && (c.staged.length > 0 || c.text.trim() !== "");
});
// A staged list as text, once per list: what the box shows is compared by it.
const texts = new WeakMap();
const asText = (staged) => texts.get(staged) ?? texts.set(staged, JSON.stringify(staged)).get(staged);
const keyOf = (session) => draftOf(session) || `new:${session}`;
// A change to the draft, saved at the next pause in typing, by LONGEST after
// the first change not saved, or at once; and as the page hides or goes, which
// may be the last this tab runs. A save is of the whole draft, so what was
// staged before goes up again with it: one a weak network takes a while over
// (a picture) waits that long for more changes, or for the Send, which
// carries it all anyway.
const PAUSE = 600, LONGEST = 3000, SLOWEST = 30_000;  // ms
document.addEventListener("visibilitychange", () => { if (document.hidden) saveAll(); });
addEventListener("pagehide", () => saveAll());
const saveAll = () => { for (const session of [...saving.keys()]) saveNow(session); };
function edit(session, change, now) {
  const id = keyOf(session), mine = local.get(id);
  const was = contentOf(id.startsWith("new:") ? null : id);
  local.set(id, { known: new Set([rowOf(session, id)?.text]), ...was, ...mine, ...change, v: (mine?.v || 0) + 1 });
  const again = Math.min(asText((mine ?? was).staged).length / UPLINK, SLOWEST), slow = again > LONGEST;
  const { timer, by = performance.now() + (slow ? again : LONGEST) } = saving.get(session) ?? {};
  clearTimeout(timer);
  saving.set(session, { timer: setTimeout(() => save(session), Math.min(slow ? again : now ? 0 : PAUSE, by - performance.now())), by });
}
// One record per pause: the whole content, or the draft's discarding once
// it is empty, unless it is an edit of a message: only Cancel ends that.
// Where another device changed the draft since, these words are a draft of
// their own.
async function save(session) {
  saving.delete(session);
  let id = keyOf(session);
  const c = local.get(id);
  if (!c) return;
  const value = JSON.stringify({ staged: c.staged, text: c.text, ...(c.on ? { on: c.on } : {}) });
  const row = rowOf(session, id);
  if (row && c.known && !c.known.has(row.text)) { local.delete(id); id = `new:${session}`; }
  const none = !c.text && !c.staged.length && !editsMine(session);
  if (id.startsWith("new:") && none) { local.delete(id); return renderSaved(session); }
  c.known?.add(value);
  let raced = null;
  const why = await act((at) => {
    raced = `${at}.0`;
    c.n = Number(at.split(".")[1]);
    c.saved = c.v;
    if (!id.startsWith("new:")) return { Draft: [id, none ? "Discarded" : { Text: digest(value) }] };
    local.delete(id);
    id = `${at}.0`;
    local.set(id, c);
    bound.set(session, id);
    return [{ Draft: [id, { Opened: { session, at: row?.at } }] }, { Draft: [id, { Text: digest(value) }] }];
  }, none ? [] : [value]);
  if (!why && none && !local.has(id) && bound.get(session) === id) bound.delete(session);
  // Another device edited it first: these words are a draft of their own
  // now, and this box goes on with them, and with any typed since.
  if (why && rowOf(session, raced)) {
    const words = local.get(id);
    if (words) { local.delete(id); local.set(raced, words); }
    if (bound.get(session) === id) bound.set(session, raced);
    if (box?.dataset.key === session) syncCompose();
  }
  if (box?.dataset.key === session) renderOthers();
  renderSaved(session);
}
// What waits to be saved, saved now: before the box goes to another of the
// session's drafts, since the save is of whichever draft the box is on.
function saveNow(session) {
  if (saving.has(session)) { clearTimeout(saving.get(session).timer); save(session); }
}
// Forget what this tab changed once the brain holds it, and this tab the
// rows that say so: then the draft's row is the truth, whichever device
// changed it last.
export function settleLocal() {
  if (!tab.current) return;
  for (const [id, c] of local) if (c.n && c.saved === c.v && tab.status(c.n) !== "pending") local.delete(id);
  for (const [id, n] of gone) if (tab.status(n) !== "pending") { gone.delete(id); leaving.delete(id); }
  if (box) renderSaved(box.dataset.key);
}
// Whether the brain has everything this tab put in the session's draft.
const unsaved = (session) => !unborn(session) && (saving.has(session) || local.has(keyOf(session)));
function renderSaved(session) {
  if (box?.dataset.key === session) renderComposeState(byId[session]);
}
// After a reload, what this tab changed that the brain has not yet included
// is in its own records: back into the boxes, but for a draft it sent or
// threw away.
const gone = new Map(); // draft id -> the record that did, until the brain has it
export function restoreLocal() {
  for (const r of tab.records()) {
    const said = r.what.Said;
    if (!said) continue;
    const n = Number(r.at.split(".")[1]);
    for (const f of said.facts) {
      const [id, e] = f.Draft || [];
      if (e?.Opened) bound.set(e.Opened.session, id);
      if (e?.Text) {
        const value = said.values.find((v) => typeof v === "string" && digest(v) === e.Text);
        if (value) local.set(id, { ...empty(), ...parse(value), v: 1, saved: 1, n, known: null });
      }
      if (e?.Send || e === "Discarded") { gone.set(id, n); leaving.add(id); local.delete(id); }
    }
  }
}
// What this tab sent to the session that the brain has not yet included,
// as the log shows what the agent has not read: `{at, content}`.
export function sending(session) {
  if (!tab) return [];
  const records = tab.records(), saids = records.flatMap((r) => r.what.Said ? [[r, r.what.Said]] : []);
  const sessionOf = new Map((view?.drafts || []).map((d) => [d.id, d.session]));
  for (const [, said] of saids) for (const [id, e] of said.facts.map((f) => f.Draft || [])) if (e?.Opened) sessionOf.set(id, e.Opened.session);
  return saids.filter(([r]) => tab.status(Number(r.at.split(".")[1])) === "pending").flatMap(([r, said]) => said.facts
    .map((f) => f.Draft || [])
    .filter(([id, e]) => e?.Send && sessionOf.get(id) === session)
    .map(([, e]) => ({ at: r.clock, content: said.values.find((v) => typeof v === "string" && digest(v) === e.Send.text) })));
}
// A chat not started yet, and its fields, have no session: theirs are kept
// in this tab, and its words on this device too, for the next tab that has
// written none of its own: a tab closed on a new chat loses nothing.
const unborn = (key) => key === NEW || key.startsWith("new:");
const keptHere = (key) => ({ ...empty(), ...parse(sessionStorage.getItem(`draft:${key}`) ?? (key === NEW ? localStorage.getItem("draft:new") : null) ?? "{}") });
const keepHere = (key, change) => {
  const c = JSON.stringify({ ...keptHere(key), ...change });
  try { sessionStorage.setItem(`draft:${key}`, c); if (key === NEW) localStorage.setItem("draft:new", c); return null; }
  catch (e) { fail(`keeping the draft ${key} in this tab`, e); return "too big to keep in this tab"; }
};
const draftContent = (key) => unborn(key) ? keptHere(key) : contentOf(keyOf(key));
// The whole draft changed at once (staging, unstaging), saved now.
function change(key, c) {
  if (unborn(key)) return keepHere(key, c);
  edit(key, c, true);
  return null;
}
export const drafts = {
  get: (session) => draftContent(session).text,
  set: (session, text) => unborn(session) ? keepHere(session, { text }) : edit(session, { text }),
};
// The words in the box, by typing or, if `spoke`, dictation: the first of
// them says what they are on.
function write(key, text, was, spoke = false) {
  const on = !text.trim() ? undefined : was.trim() ? draftContent(key).on : onNow(spoke) ?? undefined;
  if (unborn(key)) keepHere(key, { text, on }); else edit(key, { text, on });
}
const words = (blocks) => blocks.filter((b) => b.type === "text").map((b) => b.text).join("\n\n");
// What a message carries: staged words next to each other are paragraphs
// of one text, a blank line apart, as a mandate's are: the separation is
// in the words, not left to how a model joins adjacent text blocks. Those
// he said on different things stay apart.
const message = (blocks) => blocks.reduce((m, b) => {
  const last = m.at(-1);
  if (b.type === "text" && last?.type === "text" && sameOn(b.on, last.on)) m[m.length - 1] = saidOn(`${last.text}\n\n${b.text}`, b.on);
  else m.push(b);
  return m;
}, []);
// What a send carries, as a new chat's mandate and attachments take it: the
// staged words joined, or as a message's parts if he said any on something;
// and the rest.
const split = (blocks) => {
  const said = blocks.filter((b) => b.type === "text");
  return { text: said.some((b) => b.on) ? JSON.stringify(message(said)) : words(said), files: blocks.filter((b) => b.type !== "text").map((block) => ({ block })) };
};
// The brain's draft in the box, if this tab has nothing of its own unsaved:
// what another device changed.
const unlock = waker(() => { if (box) renderComposeState(byId[box.dataset.key]); });
export function syncCompose() {
  if (!box || unborn(box.dataset.key)) return;
  const key = box.dataset.key;
  if (local.has(keyOf(key))) return;
  const c = draftContent(key), parts = $(".parts", compose);
  if (box.value === c.text && parts?.shown === asText(c.staged) && sameOn($(".now", compose).on, c.on)) return;
  // Another device changed the draft: sending waits a moment for Max to
  // see it.
  lockedUntil = now() + 2000;
  unlock.set(lockedUntil);
  redraw(key, c.text);
}
// The session's other drafts, all of them once it is an agent that has
// finished and so has no box: words held when the session could not take
// them, and drafts opened beside this one (a concurrent Send or edit).
export function renderOthers() {
  const others = $(".others", compose);
  const session = compose.dataset.key, t = byId[session], over = !!t && readOnly(t);
  if (!others || !(box || over)) return;
  const mine = over ? null : draftOf(session), all = rowsOf(session), heir = over ? heirOf(t) : null;
  const shown = all.filter((d) => d.id !== mine && !leaving.has(d.id)).map((d) => {
    const c = contentOf(d.id);
    return {
      d,
      gist: (c.text || words(c.staged)).split("\n")[0].slice(0, 160) || `${c.staged.length} staged`,
      why: over ? "Not heard: it had finished" : d.held ? `Not heard: ${d.held}` : !d.from ? "Another draft" : all.some((o) => o.id === d.from) ? "Typed at the same time as another" : "Typed after another was sent",
    };
  });
  // The box holds an edit of one of his messages: say so, and offer to drop it.
  const editingMine = !over && editsMine(session);
  // Built again only when what it shows changed: a click reads the draft's
  // words as they are then.
  const key = JSON.stringify([session, editingMine && mine, over, heir?.name, shown.map(({ d, gist, why }) => [d.id, !!d.held, gist, why])]);
  if (others.dataset.key === key) return;
  others.dataset.key = key;
  others.replaceChildren(...shown.map(({ d, gist, why }) => {
    const card = el("div", `other${d.held ? " held" : ""}`);
    card.append(el("span", "said", gist), el("span", "why", why));
    if (over) {
      if (heir) card.append(useIn(d, heir.id, `Take to ${shortName(heir)}`, () => { location.hash = heir.id; }));
    } else if (!d.held) { const use = el("button", "btn", "Edit this"); use.onclick = () => { saveNow(session); bound.set(session, d.id); redraw(session, contentOf(d.id).text); }; card.append(use); }
    else card.append(useIn(d, session, "Use these words"));
    return card;
  }));
  if (editingMine) {
    const bar = el("div", "other editing");
    bar.append(el("span", "said", "Editing your message: sending it replaces that message and what followed, which stays as another version"));
    const cancel = el("button", "btn", "Cancel edit");
    cancel.onclick = async () => {
      leaving.add(mine); editing.delete(mine); local.delete(mine);
      redraw(session, "");
      await act({ Draft: [mine, "Discarded"] });
      renderOthers(); syncCompose();
    };
    bar.append(cancel);
    others.prepend(bar);
  }
}
// Whether the session's draft in the box is an edit of one of his messages.
const editsMine = (session) => {
  const mine = draftOf(session);
  return !!mine && (editing.has(mine) || !!(view?.drafts || []).find((d) => d.id === mine)?.at);
};
// The button that moves draft `d`'s words into the draft of `session`.
function useIn(d, session, label, then = () => {}) {
  const use = el("button", "btn", label);
  use.onclick = async () => {
    const c = contentOf(d.id);
    giveBlocks(session, [...c.staged, ...(c.text ? [saidOn(c.text, c.on)] : [])]);
    leaving.add(d.id); renderOthers(); then();
    await act({ Draft: [d.id, "Discarded"] });
    renderOthers();
  };
  return use;
}
// Who continues a finished agent's work: the nearest above it that Max can
// still write to.
function heirOf(t) {
  let up = t;
  while (up && readOnly(up)) up = byId[up.owner];
  return up;
}
// Edit one of Max's messages: a draft at the entry before it, holding his
// words, which becomes the box's. Its Send moves the chat back there and
// says them, as one fact; what he was typing stays a draft beside it.
const editing = new Map(); // edit drafts this tab opened, and the entry each is at, until their rows arrive
// Take back his words no request has read: they go into his draft, staged
// ahead of what is staged there, and leave the task. In that order: a page
// that ends between the two leaves them in both, never in neither.
export async function takeBack(session, delivery, content) {
  const words = parse(content);
  const blocks = Array.isArray(words) ? words : [{ type: "text", text: content }];
  giveBlocks(session, blocks);
  const why = await act({ Task: [session, { Unsent: delivery }] });
  if (!why) return box?.dataset.key === session && box.focus();
  // Read meanwhile, so they are the task's: out of his draft again.
  const back = blocks.map((b) => JSON.stringify(b));
  const staged = draftContent(session).staged.filter((b) => { const i = back.indexOf(JSON.stringify(b)); return i < 0 || !back.splice(i, 1).length; });
  change(session, { staged });
  redraw(session);
  say(`Take back: ${why}`, true);
}
export async function editMessage(session, at, said) {
  if (box?.dataset.key !== session || !at) return;
  const blocked = unmovable(byId[session]);
  if (blocked) return say(`Edit: ${blocked}`, true);
  // The log holds a picture by where it is served; the draft holds it whole.
  const whole = async (b) => {
    if (!b.source?.url) return b;
    const r = await fetch(b.source.url);
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    return blockOf(await r.blob());
  };
  // His words go in the box, and what he attached is staged; where he said
  // parts on different things, each is staged, and the last is in the box.
  const joined = message(said.filter((b) => b.type === "text")), apart = joined.length > 1;
  const last = apart ? said.findLast((b) => b.type === "text") : joined[0], { text = "", on } = last ?? {};
  const staged = await Promise.all(said.filter((b) => b !== last && (apart || b.type !== "text")).map(whole)).catch((e) => fail("reading the pictures of a message to edit", e));
  if (!staged) return say("Edit: its pictures did not load", true);
  const value = JSON.stringify({ staged, text, ...(on ? { on } : {}) });
  saveNow(session);
  const before = { text: box.value, bound: bound.get(session) };
  let id = null;
  // The box holds the words as the draft is written, so when its row comes
  // the box already matches it, and it is not taken as another device's.
  const why = await act((now) => {
    id = `${now}.0`;
    local.set(id, { staged, text, on, v: 1, saved: 1, n: Number(now.split(".")[1]), known: new Set([value]) });
    editing.set(id, at);
    bound.set(session, id);
    redraw(session, text); box.focus();
    const open = [{ Draft: [id, { Opened: { session, at } }] }, { Draft: [id, { Text: digest(value) }] }];
    return working(byId[session]) ? [...open, halt(byId[session])] : open;
  }, [value]);
  if (why) {
    local.delete(id); editing.delete(id);
    if (before.bound !== undefined) bound.set(session, before.bound); else bound.delete(session);
    redraw(session, before.text); box.focus();
    return say(`Edit: ${why}`, true);
  }
}

// ─── Staging ───────────────────────────────────────────────────────────────
// What the model reads: images and PDFs as themselves, any other file as
// its text, named. A camera's photo is made as small as the model sees it:
// it scales down what is over LONG on a side, and its API refuses the
// largest, while every byte goes up from his phone and back to each device.
const IMAGES = ["image/png", "image/jpeg", "image/gif", "image/webp"], LONG = 2576;
async function seen(f) {
  if (f.type === "image/gif") return f; // it may move
  const whole = await createImageBitmap(f), by = LONG / Math.max(whole.width, whole.height);
  if (by >= 1) return f;
  const small = new OffscreenCanvas(Math.round(whole.width * by), Math.round(whole.height * by)), draw = small.getContext("2d");
  draw.imageSmoothingQuality = "high";
  draw.drawImage(whole, 0, 0, small.width, small.height);
  return small.convertToBlob({ type: f.type, quality: 0.85 });
}
const base64 = (f) => new Promise((ok, no) => {
  const r = new FileReader();
  r.onload = () => ok(String(r.result).split(",")[1]);
  r.onerror = () => no(r.error);
  r.readAsDataURL(f);
});
async function blockOf(f) {
  const name = f.name || "pasted";
  if (IMAGES.includes(f.type)) {
    // One this browser can't read goes as it is: the model may.
    const image = await seen(f).catch(() => f);
    return { type: "image", source: { type: "base64", media_type: image.type, data: await base64(image) } };
  }
  if (f.type === "application/pdf") return { type: "document", title: name, source: { type: "base64", media_type: f.type, data: await base64(f) } };
  const text = await f.text();
  if (text.includes("\0")) throw new Error(`${name}: the model reads images, PDFs and text, not ${f.type || "this kind of file"}`);
  return { type: "text", text: `[${name}]\n\n${text}` };
}
// The most of a draft its attachments may take: it is one value, of which the
// brain holds none over 32 MiB, and his words need room beside them.
const DRAFT_BYTES = 30 << 20;
// How many of its attachments are still being read, by draft: a large photo
// takes a while to be made small, and a Send meanwhile would go without it.
const attaching = new Map();
async function attach(key, files) {
  const blocks = [], wrong = [], more = (n) => { attaching.set(key, (attaching.get(key) ?? 0) + n); renderSaved(key); };
  more(files.length);
  for (const f of files) {
    try { blocks.push(await blockOf(f)); } catch (e) { wrong.push(e.message); }
  }
  more(-files.length);
  const staged = [...draftContent(key).staged, ...blocks];
  const over = new Blob([JSON.stringify(staged)]).size > DRAFT_BYTES;
  const failed = blocks.length && !over ? change(key, { staged }) : null;
  const why = over ? "a message holds up to 22 MB of attachments" : failed;
  const words = [...wrong, ...(why ? [`Not attached: ${why}`] : [])].join("; ");
  if (words && !failed) inform(words); else say(words, !!failed);
  if (box?.dataset.key === key) { renderParts(); renderComposeState(byId[key]); }
}
// What is in `key`'s box, staged: a part of its own, and the box empties.
function stage(key) {
  const { staged, text, on } = draftContent(key);
  if (!text.trim()) return;
  const why = change(key, { staged: [...staged, saidOn(text, on)], text: "", on: undefined });
  if (why) return say(`Not staged: ${why}`, true);
  redraw(key, "");
}
// A staged part out again: words go back into the box, ahead of what is
// there, or in its place if he said that on something else, which is staged
// where they were; anything else is removed.
function unstage(i) {
  const key = box.dataset.key, c = draftContent(key), out = c.staged[i], has = box.value.trim() !== "";
  const apart = has && out.type === "text" && !sameOn(out.on, c.on);
  const text = out.type !== "text" ? box.value : has && !apart ? `${out.text}\n\n${box.value}` : out.text;
  const why = change(key, { staged: c.staged.flatMap((b, j) => j !== i ? [b] : apart ? [saidOn(box.value, c.on)] : []), text, on: out.type === "text" ? out.on : c.on });
  if (why) return say(`Not changed: ${why}`, true);
  redraw(key, text);
  box.focus();
}
function renderParts() {
  const parts = $(".parts", compose);
  if (!parts || !box) return;
  const staged = draftContent(box.dataset.key).staged;
  parts.shown = asText(staged);
  parts.replaceChildren(...staged.map((b, i) => {
    const part = el("div", `part ${b.type}`);
    if (b.on) part.append(thumb(b.on));
    if (b.type === "image") { const img = el("img"); img.src = `data:${b.source.media_type};base64,${b.source.data}`; part.append(img); }
    else part.append(el("div", "words", b.type === "text" ? b.text : b.title || b.type));
    const x = el("button", "x"); x.type = "button";
    x.title = b.type === "text" ? "Back into the box" : "Remove";
    x.setAttribute("aria-label", x.title);
    x.onclick = () => unstage(i);
    part.append(x);
    return part;
  }));
}
// What the words in the box are on, small, beside them.
function renderNow() {
  const now = $(".now", compose), on = box.value.trim() ? draftContent(box.dataset.key).on : undefined;
  if (sameOn(now.on, on)) return;
  now.on = on;
  $(".on", now)?.remove();
  if (on) now.prepend(thumb(on));
}

export function buildCompose(id) {
  compose.replaceChildren();
  box = null;
  const t = byId[id];
  compose.dataset.key = id;
  if (id !== NEW && !t) return;
  if (t && readOnly(t)) { compose.append(el("div", "others"), finishedLine(t)); return renderOthers(); }
  const wrap = el("div", "box");
  box = el("textarea");
  box.dataset.key = id;
  // On a phone, spelling is the keyboard's job: Chromium's own menu for a
  // marked word takes the window's focus, so the keyboard goes away, and
  // each key press sends it away again until a suggestion is picked.
  box.spellcheck = !touch();
  box.value = prev = drafts.get(id);
  // Beside the box, what Max presses most: attach, dictate and send. A
  // chat's dictation is its blob's microphone (`log.js`); only a new chat,
  // with no blob yet, and one whose blob is covered by what he looks at
  // (closeup.js) dictate from here (compose.css).
  const side = el("div", "side");
  const file = el("input"); file.type = "file"; file.multiple = true; file.hidden = true;
  const clip = icon("attach", "clip", "Attach");
  const mic = icon("mic", "mic", "Dictate");
  const send = icon("send", "go send");
  send.append(el("span", "word"));
  side.append(file, clip, mic, send);
  // What is staged and what is typed scroll as one, under the buttons.
  const field = el("div", "field");
  // Its end, which the browser says is in view or not (`following`).
  const end = el("div", "edge"), beside = el("div", "now");
  beside.append(box);
  field.append(el("div", "parts"), beside, end);
  following = true; composing = false;
  uncut();
  new IntersectionObserver(([e]) => { following = e.isIntersecting; }, { root: field, rootMargin: "2px" }).observe(end);
  const line = el("div", "line");
  line.append(field, side);
  // Its end stays in view when it shrinks, as the phone's keyboard opens.
  new ResizeObserver(keepEnd).observe(field);
  const row = el("div", "row2");
  row.append(el("span", "dock"), el("span", "picks"), el("span", "status"), el("span", "tune"));
  wrap.append(el("div", "others"), line, row);
  compose.append(wrap);
  // What is chosen or pasted in is attached.
  clip.onclick = () => file.click();
  file.onchange = () => { attach(id, [...file.files]); file.value = ""; };
  box.addEventListener("paste", (e) => { const fs = [...(e.clipboardData?.files || [])]; if (fs.length) { e.preventDefault(); attach(id, fs); } });
  mic.onclick = () => dictate();
  // Neither takes focus: the box keeps it, so the keyboard stays up and
  // the phone's layout doesn't shift under the finger between taps.
  mic.onpointerdown = send.onpointerdown = (e) => e.preventDefault();
  send.onclick = press;
  box.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || e.shiftKey || e.isComposing || e.keyCode === 229) return;
    if (touch()) return;
    e.preventDefault();
    press();
  });
  box.addEventListener("input", onInput);
  // Words a keyboard is still composing are not cut in the middle.
  box.addEventListener("compositionstart", () => { composing = true; });
  box.addEventListener("compositionend", () => { composing = false; cut(); });
  if (t?.mode === "user-facing") {
    const fork = el("button", "pick fork", "Fork"); fork.type = "button"; fork.hidden = true;
    fork.onpointerdown = (e) => e.preventDefault();
    fork.onclick = () => pressFork(id);
    $(".picks", compose).append(fork);
  }
  redraw(id);
}
// A file dropped anywhere is attached to the open chat's words; with no box to
// take it, it is refused, or the browser would leave the harness for the file.
const dropped = (e) => {
  if (!e.dataTransfer.types.includes("Files")) return;
  e.preventDefault();
  const wrap = panel.hidden ? null : $(".box", compose);
  if (!wrap) e.dataTransfer.dropEffect = "none";
  wrap?.classList.toggle("drop", e.type === "dragover");
  if (wrap && e.type === "drop") attach(compose.dataset.key, [...e.dataTransfer.files]);
};
addEventListener("dragover", dropped);
addEventListener("drop", dropped);
addEventListener("dragleave", (e) => { if (!e.relatedTarget) $(".box", compose)?.classList.remove("drop"); });
// An agent's finished work is its owner's: Max reads it, and the owner
// alone continues it. What faced him, he can always continue.
export const readOnly = (t) => isDone(t) && t.mode === "autonomous";
function finishedLine(t) {
  const line = el("div", "finished", "Finished. Its result went to ");
  const owner = byId[t.owner], a = el("a", null, owner ? shortName(owner) : "its owner");
  if (owner) a.href = `#${owner.id}`;
  line.append(a, t.unread ? ", with the words of yours it hadn't read." : ".");
  return line;
}
// ─── Model and effort ──────────────────────────────────────────────────────
// The bottom edge of the box, at its right: the model and effort the chat's
// next request runs at, each a section of its own. Choosing its role's
// leaves it to the role. While its cache is warm, each other choice says what
// it costs, if anything: the context read again without the cache, for a model,
// and for an effort where the model takes no change of it. A new chat's choice is
// kept with its draft and goes into the fact that starts it.
export const modelName = (id) => view.models?.find((m) => m.id === id)?.name || id;
function tuneOf(t) {
  if (t) return { role: view.roles.find((r) => r.name === t.role), ...t.tuning };
  const role = newRole();
  return { role, model: drafts.get("new:model") || role?.model, effort: drafts.get("new:effort") || role?.effort, warm: null };
}
export function renderTune(t) {
  const pill = $(".tune", compose);
  if (!pill || (t && isDone(t))) return pill?.replaceChildren();
  const now = tuneOf(t);
  if (!now.role || !now.model) return pill.replaceChildren();
  const warm = now.warm && !past(now.warm.until) ? now.warm.tokens : 0;
  const key = `${now.model}|${now.effort}|${warm}|${now.keeps}|${now.role.name}`;
  if (pill.dataset.key === key) return;
  pill.dataset.key = key;
  const rereads = { model: warm, effort: now.keeps ? 0 : warm };
  const pick = (list, chosen, name, field, shows = name(chosen)) => {
    const b = el("button", "pick", shows); b.type = "button";
    const cost = rereads[field] ? `rereads ${kTokens(warm)}` : "";
    b.onclick = () => menu(b, list.map((v) => ({ v, name: name(v), on: v === chosen, cost: v === chosen ? "" : cost })), (v) => retune(t, now, field, v));
    return b;
  };
  const models = view.models.map((m) => m.id);
  if (!models.includes(now.model)) models.push(now.model);
  pill.title = warm ? `Changing ${now.keeps ? "the model" : "either"} reads the context again without the cache: ${kTokens(warm)} tokens` : "The model and effort its next request runs at";
  pill.replaceChildren(
    pick(models, now.model, modelName, "model", modelName(now.model).replace(/^Claude /, "")),
    pick(view.efforts, now.effort, capital, "effort"),
  );
}
// A choice from a short list: a menu over the control that opens it, which
// goes at a choice, Escape, or a press anywhere else; its control again
// closes it.
export let closeMenu = null;
export function menu(opener, items, picked) {
  const again = closeMenu?.opener === opener;
  closeMenu?.();
  if (again) return;
  const list = el("div", "menu");
  list.setAttribute("role", "menu");
  for (const it of items) {
    const b = el("button", it.on ? "on" : null, it.name); b.type = "button";
    if (it.cost) b.append(el("span", "cost", it.cost));
    b.onclick = () => { close(); if (!it.on) picked(it.v); };
    list.append(b);
  }
  const away = (e) => { if (!list.contains(e.target) && e.target !== opener) close(); };
  const keys = (e) => {
    const all = [...list.children], i = all.indexOf(document.activeElement);
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); opener.focus(); }
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); all[(i + (e.key === "ArrowDown" ? 1 : all.length - 1)) % all.length].focus(); }
  };
  function close() {
    closeMenu = null;
    list.remove(); opener.removeAttribute("aria-expanded");
    removeEventListener("pointerdown", away, true); removeEventListener("keydown", keys, true); removeEventListener("resize", close);
  }
  closeMenu = Object.assign(close, { opener });
  opener.setAttribute("aria-expanded", "true");
  document.body.append(list);
  // Above the control, where the composer has room; its left edge on the
  // control's, kept on the screen.
  const r = opener.getBoundingClientRect(), m = list.getBoundingClientRect();
  list.style.left = `${Math.max(6, Math.min(windowSize.w - m.width - 6, r.left))}px`;
  list.style.bottom = `${windowSize.h - r.top + 6}px`;
  addEventListener("pointerdown", away, true); addEventListener("keydown", keys, true); addEventListener("resize", close);
  (list.querySelector(".on") || list.firstChild).focus();
}
// The whole setting at once, with what is its role's left to the role, and
// with what he chose just before that the brain has yet to take (`chosen`).
const chosen = new Map(); // task -> { model?, effort? }
async function retune(t, now, field, value) {
  const mine = { ...chosen.get(t?.id), [field]: value }, next = { model: now.model, effort: now.effort, ...mine };
  if (!t) { drafts.set(`new:${field}`, value === now.role[field] ? "" : value); return renderTune(null); }
  const tuning = {};
  if (next.model !== now.role.model) tuning.model = next.model;
  if (next.effort !== now.role.effort) tuning.effort = next.effort;
  chosen.set(t.id, mine);
  const why = await act({ Task: [t.id, { Tuned: tuning }] });
  if (chosen.get(t.id) === mine) chosen.delete(t.id);
  if (why) say(`Not changed: ${why}`, true);
}
// What a new chat's Created says it runs at.
export function newTuning() {
  const now = tuneOf(null), tuning = {};
  if (now.model && now.model !== now.role?.model) tuning.model = now.model;
  if (now.effort && now.effort !== now.role?.effort) tuning.effort = now.effort;
  return tuning;
}


export const focusBox = () => box?.focus({ preventScroll: true });
// A key he pressed with the focus nowhere, over what he looks at: the box's.
export function toBox(e) {
  focusBox();
  if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); press(); }
}
// The one button: with words in the box it stages them; with the box
// empty it sends what is staged, and says so. While the brain does not yet
// have every word, or an attachment is still being read, it spins until there
// is something to send.
export function renderComposeState(t) {
  // One of its agents that finishes while open loses its box.
  if (t && compose.dataset.key === t.id && !box !== readOnly(t)) {
    if (dictation?.key === t.id) stopDictation(); // its button goes with the box
    buildCompose(t.id);
  }
  if (!box) return;
  const key = box.dataset.key, send = $(".send", compose);
  const typed = !!box.value.trim(), staged = draftContent(key).staged.length > 0;
  const mine = t && key === t.id;
  if (key === NEW) box.placeholder = "New chat";
  else if (mine) box.placeholder = isDone(t) ? "Continue this chat" : "Reply";
  const reading = attaching.get(key) > 0, saving = reading || unsaved(key), locked = lockedUntil > now();
  const sends = !typed && staged && !reading;
  send.disabled = !typed && (!sends || locked);
  $(".mic", compose).hidden = !can.dictation;
  send.classList.toggle("armed", sends);
  send.classList.toggle("saving", saving && !sends);
  send.classList.toggle("locked", locked);
  $(".word", send).textContent = sends ? "Send" : "";
  const tip = locked ? "Changed on another device a moment ago" : sends ? "Send what is staged (Enter)" : reading ? "Reading what you attached" : saving ? "Saving the draft" : "Stage (Enter)";
  send.title = tip; send.setAttribute("aria-label", tip);
  renderFork(t, (typed || staged || dictation?.key === key) && !locked && !reading);
  renderTune(t);
}
// Fork, at the far end from Send: what is in the box, sent to a copy of the
// chat. With nothing to send it can't be pressed. Once the chat's cache is
// cold it says what the copy costs to read, which is what a reply would cost,
// and whichever goes first pays for both.
function renderFork(t, has) {
  const fork = $(".fork", compose);
  if (!fork) return;
  // A finished chat is continued, and an edit goes back in this one.
  fork.hidden = isDone(t) || !t.head || editsMine(t.id);
  fork.disabled = !has;
  const { until, tokens } = t.tuning.warm ?? {};
  const cost = until && past(until) ? kTokens(tokens) : "";
  if (fork.dataset.cost !== cost) {
    fork.dataset.cost = cost;
    fork.replaceChildren("Fork", ...(cost ? [el("span", "cost", `rereads ${cost}`)] : []));
  }
  fork.title = `Send this to a copy of the chat: a new chat that knows everything this one does, while this one carries on without it${cost ? `. The copy is no longer cached, so it reads ${cost} tokens again` : ""}`;
}
// A press while dictating ends the dictation, and stages once its last
// words are in.
function press() {
  if (!box) return;
  if (dictation?.key === box.dataset.key) {
    dictation.then = stage;
    return stopDictation();
  }
  if (box.value.trim()) return stage(box.dataset.key);
  if (lockedUntil <= now() && !attaching.get(box.dataset.key)) submit();
}
// Fork is one press: what is typed goes with what is staged. While dictating
// it ends the dictation, and goes once its last words are in, wherever he has
// gone meanwhile.
function pressFork(key) {
  const t = byId[key];
  if (!t || isDone(t) || lockedUntil > now() || attaching.get(key)) return;
  if (dictation?.key === key) {
    dictation.then = pressFork;
    return stopDictation();
  }
  stage(key);
  const { text, staged: blocks } = draftContent(key);
  if (!text.trim() && blocks.length) begin(t, blocks, startFork);
}
// Only what went wrong is said; what went right shows as itself. What went
// wrong clears itself on his next edit, or after a while, and reaches the
// brain's log, so what he saw can be read there whole. A state that `lasts`
// is no error of the page's: it isn't logged, and whoever said it clears it.
export const say = (text, bad, lasts) => {
  if (bad && !lasts) report("showing Max", text);
  show(text, bad, lasts);
};
// Why what he asked for can't be, where nothing went wrong: his words came
// too late, or a link names nothing. Shown the same, and no error, so not
// logged.
export const inform = (text) => show(text, true);
let unsay = 0;
function show(text, bad, lasts) {
  const s = $(".status", compose);
  // Progress, which only a hover shows, doesn't hide what went wrong.
  if (text && !bad && s?.classList.contains("bad")) return;
  clearTimeout(unsay);
  if (bad && (!s || panel.hidden)) return notice(text);
  if (!s) return;
  s.textContent = bad ? text : ""; s.title = text; s.className = `status${bad ? " bad" : ""}`;
  if (bad && !lasts) unsay = setTimeout(() => say(""), 10000);
}
// Words over all of the page, until he taps them, a while has passed or `""`
// takes them away: what went wrong with no card open to say it in, or that a
// link is on its way.
const noticeEl = $("#notice");
let unnotice = 0;
export function notice(text) {
  clearTimeout(unnotice);
  noticeEl.textContent = text;
  noticeEl.hidden = !text;
  unnotice = setTimeout(() => { noticeEl.hidden = true; }, 10000);
}
noticeEl.onclick = () => { noticeEl.hidden = true; };
// Whether the field's end was in view when the browser last looked.
let following = true;
// The box is as tall as its words (compose.css). Words arriving at the end
// Max is watching keep it in view.
function keepEnd() {
  if (box && following && box.selectionEnd === box.value.length) { const field = $(".field", compose); field.scrollTop = field.scrollHeight; }
}

// Sending what is staged: to a task working or between turns, the draft's
// Send, which reaches a task waiting on its calls by moving them to the
// background; to a finished chat, the chat continued.
async function submit() {
  if (!box) return;
  const key = box.dataset.key, t = byId[key];
  const blocks = draftContent(key).staged;
  if (!blocks.length) return;
  const { text, files } = split(blocks);
  if (!t) return startNew(text, files);
  if (isDone(t)) return begin(t, blocks, resume);
  say("");
  // An edit of the first message gives the chat a new mandate, which is text.
  const at = view.drafts.find((d) => d.id === draftOf(key))?.at ?? editing.get(draftOf(key));
  let draft = takeWords(key);
  const root = at && t.head ? await rootOf(t.head) : null;
  const mandate = !!root && root.id === at;
  const wrong = root === undefined ? "the brain did not say which message this is. Send it again"
    : mandate && files.length ? "the first message takes words, not attachments" : null;
  if (wrong) { returnWords(key, draft, blocks); return say(`Not sent: ${wrong}`, true); }
  // Words to a task Max paused carry it on.
  const release = t.pause?.by === t.id ? [{ Task: [t.id, { Pause: "Off" }] }] : [];
  // Words sent while his Stop is still landing are what it stops for.
  if (t.halting && !at) release.push({ Task: [t.id, { Drain: "Interrupt" }] });
  const sent = mandate ? text : JSON.stringify(message(blocks)), id = digest(sent);
  let as = null;
  const sending = act((at) => {
    as = `${at}.0`;
    const facts = [];
    if (!draft) { draft = as; facts.push({ Draft: [draft, { Opened: { session: t.id } }] }); }
    facts.push({ Draft: [draft, { Send: { text: id } }] }, ...release);
    return facts;
  }, [sent]);
  // Said, it is in the log until the brain takes it, however long that is.
  renderLog(t);
  const why = await sending;
  if (why) { returnWords(key, draft === as ? null : draft, blocks); return say(`Not sent: ${why}`, true); }
  local.delete(draft);
  const rows = view.drafts;
  const successor = rows.find((d) => d.id === as && d.from === draft);
  const held = rows.find((d) => d.id === draft && d.held);
  if (successor) {
    returnWords(key, successor.id, blocks);
    return inform("Another device sent this draft first: your words are a new draft, beside it");
  }
  if (held) leaving.delete(draft);
  renderOthers();
  if (held) return inform(`Not heard: ${held.held}`);
  renderComposeState(t);
}
// A task of its own from chat `t`, which `starts` (`resume`, `startFork`), its
// mandate the words staged in `t`'s box: the draft goes with them.
async function begin(t, blocks, starts) {
  const { text, files } = split(blocks);
  say("");
  if (!text.trim()) return inform("Write something to go with what is attached");
  const draft = takeWords(t.id);
  const why = await starts(t, text, files, draft ? [{ Draft: [draft, "Discarded"] }] : []);
  if (why) { returnWords(t.id, draft, blocks); return say(`Not sent: ${why}`, true); }
  local.delete(draft);
}
// What is staged leaves the box as it is sent: what Max types while it
// goes is a draft of its own. The draft it was in is the send's.
export function takeWords(key) {
  clearTimeout(saving.get(key)?.timer);
  saving.delete(key);
  const draft = unborn(key) ? null : draftOf(key);
  if (draft) leaving.add(draft);
  for (const d of rowsOf(key)) beside.add(d.id);
  bound.delete(key);
  local.delete(`new:${key}`);
  if (unborn(key)) keepHere(key, empty());
  redraw(key, "");
  return draft;
}
// Refused, what was staged comes back: its draft still holds it, or, with
// none, it goes before anything staged since.
function returnWords(key, draft, blocks) {
  if (!draft) return giveBlocks(key, blocks);
  saveNow(key); leaving.delete(draft); bound.set(key, draft);
  // What the brain had no save of was to go with the Send.
  if (local.has(draft)) edit(key, {}, true);
  redraw(key, contentOf(draft).text);
}
// The box drawn again, if it is `key`'s, on its draft as it is now, with
// `text`, if given, in place of the words in it.
function redraw(key, text) {
  if (box?.dataset.key !== key) return;
  if (text !== undefined) fill(text);
  renderParts(); renderNow(); keepEnd(); renderOthers(); renderComposeState(byId[key]);
}
export const giveBack = (key, text, files) => giveBlocks(key, [...files.map((a) => a.block), ...(text.trim() ? [{ type: "text", text }] : [])]);
function giveBlocks(key, blocks) {
  const c = draftContent(key);
  change(key, { staged: [...blocks, ...c.staged], text: c.text });
  redraw(key, c.text);
}

let prev = "", composing = false;
// Typed at the end of the box, for him.
export function put(text) {
  box.setRangeText(text, box.value.length, box.value.length, "end");
  onInput();
}
// Other words in the box than Max typed or said. What dictation has put
// there is his now, and the words still coming go after the last.
function fill(text) {
  const l = dictation;
  if (text !== box.value) {
    uncut();
    if (l && box.dataset.key === l.key) { l.P = l.T.length; l.start = text.length; l.pieces = []; }
  }
  box.value = prev = text;
}
// The words before a sentence he began on something else, staged as said on
// what they are on; the rest stay in the box, with his caret.
function cut() {
  if (composing || !box) return;
  const key = box.dataset.key, l = dictation?.key === key ? dictation : null;
  for (;;) {
    const text = box.value, { staged, on } = draftContent(key), next = nextCut(text, on);
    if (!next) break;
    const rest = text.slice(next.at);
    if (change(key, { staged: [...staged, saidOn(text.slice(0, next.at).trim(), on)], text: rest, on: next.on ?? undefined })) break;
    if (l) cutDictated(l, text, next.at, on);
    cutAt(next.at);
    box.setRangeText("", 0, next.at, "preserve");
    prev = rest;
  }
  renderParts(); renderNow(); keepEnd(); renderComposeState(byId[key]);
}
function onInput() {
  if ($(".status.bad", compose)) say("");
  const now = box.value, key = box.dataset.key;
  let x = 0;
  while (x < prev.length && x < now.length && prev[x] === now[x]) x++;
  let tail = 0;
  while (tail < prev.length - x && tail < now.length - x && prev[prev.length - 1 - tail] === now[now.length - 1 - tail]) tail++;
  const removed = prev.length - x - tail, inserted = now.length - x - tail;
  if (dictation?.key === key) {
    const l = dictation;
    const end = l.start + l.T.length - l.P;
    if (x + removed <= l.start && !(x === l.start && removed === 0 && l.T.length === l.P)) l.start += inserted - removed;
    else if (x <= end) { l.P = Math.min(l.T.length, l.P + Math.max(0, x + removed - l.start)); l.start = x + inserted; }
  }
  came(prev, draftContent(key).on, x, removed, now.slice(x, x + inserted));
  write(key, now, prev);
  prev = now;
  cut();
}


// The endpoint's edits, in the transcript's own offsets, last first so the
// earlier offsets still hold. If Max has gone to another node meanwhile,
// they land in the draft of the node he was dictating to.
function applyEdits(edits) {
  const l = dictation;
  const shown = box && box.dataset.key === l.key;
  const target = shown ? box : Object.assign(document.createElement("textarea"), { value: drafts.get(l.key) });
  const end = () => l.start + l.T.length - l.P;
  const following = shown && target.selectionStart === target.selectionEnd && target.selectionEnd === end();
  const was = target.value, before = l.pieces.map((p) => p.text), rest = rested(), { on } = draftContent(l.key);
  for (const e of [...edits].reverse()) revise(l, e, (from, cut, put) => {
    if (shown) came(target.value, on, from, cut, put, { spoke: true, rest });
    target.setRangeText(put, from, from + cut, "preserve");
  });
  if (following) target.setSelectionRange(end(), end());
  restage(l, before);
  write(l.key, target.value, was, true);
  if (shown) { prev = box.value; cut(); }
}
// The pieces cut from the box as they now read, where their words are still
// staged as they were `before`.
function restage(l, before) {
  let { staged } = draftContent(l.key);
  l.pieces.forEach((p, i) => {
    if (p.text === before[i]) return;
    const at = staged.findLastIndex((b) => b.type === "text" && b.text.trim() === before[i].trim() && sameOn(b.on, p.on));
    if (at >= 0) staged = staged.toSpliced(at, 1, ...(p.text.trim() ? [saidOn(p.text.trim(), p.on)] : []));
  });
  if (staged !== draftContent(l.key).staged) change(l.key, { staged });
}

// The microphone as 16-bit PCM, in chunks of a tenth of a second. Sent any
// message, it gives what it holds of the next chunk, then null.
const WORKLET = URL.createObjectURL(new Blob([`
registerProcessor("pcm", class extends AudioWorkletProcessor {
  constructor() {
    super(); this.buf = new Int16Array(sampleRate / 10); this.n = 0;
    this.port.onmessage = () => { this.port.postMessage(this.buf.slice(0, this.n).buffer); this.n = 0; this.port.postMessage(null); };
  }
  process([input]) {
    const ch = input[0];
    if (!ch) return true;
    for (let i = 0; i < ch.length; i++) {
      const s = Math.max(-1, Math.min(1, ch[i]));
      this.buf[this.n++] = s < 0 ? s * 0x8000 : s * 0x7fff;
      if (this.n === this.buf.length) {
        this.port.postMessage(this.buf.buffer, [this.buf.buffer]);
        this.buf = new Int16Array(sampleRate / 10); this.n = 0;
      }
    }
    return true;
  }
});`], { type: "application/javascript" }));

// A new chat's mic and a chat's blob share it: each starts it, and each
// stops it. One is live from the press that starts it, while the
// microphone opens, so a second press stops it; and a press while one
// finishes starts the next once its last words are in.
export async function dictate() {
  if (dictation?.stopping) {
    dictation.again = !dictation.again;
    return micShows(dictation.again);
  }
  if (dictation) return stopDictation();
  if (!box) return;
  // Dictation goes in at the caret, a space from the word before it.
  let at = box.selectionEnd;
  if (at > 0 && !/\s/.test(box.value[at - 1])) { box.setRangeText(" ", at, at, "end"); onInput(); at = box.selectionEnd; }
  const l = dictation = { ws: null, mic: null, key: box.dataset.key, T: "", P: 0, start: at, pieces: [], deaf: null };
  micShows(true);
  say("Connecting");
  let stream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true } });
    // It plays nothing: asked for the speakers, it holds the page's thread
    // until the machine has opened them (0.7 s of Max's).
    const ctx = new AudioContext({ sinkId: { type: "none" } });
    await ctx.audioWorklet.addModule(WORKLET);
    const node = new AudioWorkletNode(ctx, "pcm");
    ctx.createMediaStreamSource(stream).connect(node);
    const [track] = stream.getAudioTracks();
    l.mic = { stream, ctx, node, track };
    track.onmute = track.onunmute = () => heeds(l);
    track.onended = () => { stopDictation(); say("Dictation: The microphone was taken away, so it stopped.", true); };
    ctx.onstatechange = () => { if (ctx.state === "suspended") ctx.resume(); heeds(l); };
  } catch (e) {
    for (const track of stream?.getTracks() ?? []) track.stop();
    if (dictation !== l) return;
    finishDictation(l);
    return say(`No microphone: ${e}`, true);
  }
  if (dictation !== l) return releaseMic(l); // stopped while it opened
  // What the microphone hears while the socket opens is held, and goes
  // first once it is open: Max talks from the press, and on his phone the
  // socket takes a moment to open.
  const held = [];
  let waiting = 0; // its bytes
  l.unsent = () => waiting + l.ws.bufferedAmount;
  l.mic.node.port.onmessage = (m) => {
    if (!m.data) return endSound(l);
    if (l.ws.readyState === WebSocket.CONNECTING) { held.push(m.data); waiting += m.data.byteLength; }
    else if (l.ws.readyState === WebSocket.OPEN) l.ws.send(m.data);
    if (!l.stopping) hear(level(new Int16Array(m.data)));
    heeds(l);
  };
  dial(`/dictation?rate=${l.mic.ctx.sampleRate}`, (ws) => {
    l.ws = ws;
    ws.onopen = () => {
      for (const pcm of held.splice(0)) ws.send(pcm);
      waiting = 0;
      if (!l.mic) ws.send(STOP);
      heeds(l);
    };
    ws.onmessage = (m) => {
      const d = JSON.parse(m.data);
      if (l.stopping) awaitWords(l);
      if (d.listening) say("Listening");
      if (d.edits && dictation === l) applyEdits(d.edits);
      if (d.error) say(`Dictation: ${d.error}`, true);
      if (d.whole === false) say(`Dictation: ${d.why}`, true);
      if (d.final) finishDictation(l);
    };
    ws.onclose = () => {
      undeaf(l);
      if (dictation === l && !$(".status", compose)?.classList.contains("bad")) say("Dictation: The connection to the harness dropped, so some words may be missing.", true);
      finishDictation(l);
    };
  });
  hear(0);
  // The box takes the words without the focus, which on a phone would put
  // its keyboard up over them.
  if (!touch()) box.focus();
}
// Why the page isn't hearing Max though its microphone shows on, or null.
const STALLED = 4;  // seconds of sound not sent
function deafTo({ mic, unsent }) {
  if (mic.track.muted) return "Dictation: The microphone is silent. A call or another app may have it.";
  if (mic.ctx.state !== "running") return "Dictation: The browser paused the microphone.";
  if (unsent() > STALLED * 2 * mic.ctx.sampleRate) return "Dictation: The connection has stalled, so what you say now may be lost.";
  return null;
}
// Says so for as long as it is so: he would talk on to nothing.
function heeds(l) {
  if (dictation !== l || l.stopping || !l.unsent) return;
  const why = deafTo(l);
  if (why === l.deaf) return;
  undeaf(l);
  if (why) say(l.deaf = why, true, true); else say("Listening");
}
// Clears only its own words, not an error said since.
function undeaf(l) {
  if (l.deaf && $(".status", compose)?.textContent === l.deaf) say("");
  l.deaf = null;
}
function micShows(on) {
  micOn = on;
  showKeys();
  const b = $(".mic", compose);
  if (!b) return;
  b.classList.toggle("on", on);
  b.title = on ? "Stop dictating" : "Dictate";
  b.setAttribute("aria-label", b.title);
  b.firstChild.innerHTML = ICONS[on ? "stop" : "mic"];
}
// A chunk's loudness, 0 to 1: its RMS, square-rooted so speech moves it.
function level(pcm) {
  let sum = 0;
  for (const v of pcm) sum += v * v;
  return Math.min(1, 1.5 * Math.sqrt(Math.sqrt(sum / (pcm.length || 1)) / 0x8000));
}
function releaseMic(l) {
  if (!l.mic) return;
  l.mic.node.port.onmessage = l.mic.ctx.onstatechange = l.mic.track.onmute = l.mic.track.onunmute = l.mic.track.onended = null;
  l.mic.stream.getTracks().forEach((t) => t.stop());
  l.mic.ctx.close();
  l.mic = null;
}
const STOP = JSON.stringify({ type: "stop" });
// How long a stop waits for the last of the microphone's sound, in ms: it
// comes in about 15, unless the browser has stopped running the worklet.
const FLUSH = 200;
// The sound is all sent, or as much as will come: no more goes after the
// stop. A socket still opening sends the stop itself, once open.
function endSound(l) {
  if (!l.mic) return;
  releaseMic(l);
  if (l.ws.readyState === WebSocket.OPEN) l.ws.send(STOP);
}
// A stop also drops a press that queued the next: leaving the card or
// sending ends dictation.
export function stopDictation() {
  const l = dictation;
  if (!l) return;
  l.again = false;
  micShows(false);
  if (l.stopping) return;
  if (!l.mic) return finishDictation(l); // still opening: it heard nothing
  l.stopping = true;
  undeaf(l);
  hear(null);
  l.mic.node.port.postMessage(null);
  setTimeout(() => endSound(l), FLUSH);
  awaitWords(l);
  say("Finishing");
}
// A socket can die with no close, as when a phone changes networks, and
// Send waits on the last words. The harness is quiet for about half a minute
// at most, while it catches up on what it was sent: it says each time it
// tries the speech service again.
const LATE = 60_000;
function awaitWords(l) {
  clearTimeout(l.late);
  l.late = setTimeout(() => {
    if (dictation !== l) return;
    say("Dictation: The harness stopped answering, so some words may be missing.", true);
    finishDictation(l);
  }, LATE);
}
function finishDictation(l) {
  if (dictation !== l) return;
  clearTimeout(l.late);
  releaseMic(l);
  hear(null);
  dictation = null;
  l.ws?.close();
  micShows(false);
  if (!$(".status", compose)?.classList.contains("bad")) say("");
  l.then?.(l.key);
  if (l.again) dictate();
}

