// His box: one place on every page to say anything, which the record keeps
// before anything else can fail (crates/core/src/cut.rs). It is the
// harness's own box, and for now it writes to his chats, which its line
// says: the harness has nowhere else to put a thought yet.
//
// A stretch he types starts a splitter of its own, the stretch its mandate
// and his open chats its brief, in one record of this tab. The field turns
// read-only while that record is stored in this browser and clears only
// once it is, so a second Enter says nothing twice. The record is shipped
// until the brain includes it: a reload, a dropped link or a relaunch ships
// it again and the brain skips what it has; a tab closed before it shipped
// is adopted by the next tab opened. Until the brain has it, it shows here
// as kept. A record the brain refuses is handed to this box before this
// browser lets go of it (`onRefused`) and stays in every tab, as not taken,
// until he sends it again or drops it. A tab that cannot store what he
// typed ships nothing more, says so, and keeps his words in the field.
//
// The splitter cuts the stretch into pieces; each shows as a row saying
// which chat it goes to. A piece for a chat waits here (the hairline), so he
// can put it elsewhere, then this tab sends it to the chat its row showed,
// carrying the words its row showed: any tab of his may, and the brain takes
// the first and refuses the rest, and refuses a send to a chat the piece was
// moved from. What went nowhere he chose is a failure, and the first thing
// on the box, in red, until he deals with it.
import { el, icon } from "./base.js";
import { openId } from "./card.js";
import { act, digest, keep, onRefused, replicas, tab } from "./tab.js";
import { view } from "./map.js";

const HOLD = 60_000; // a piece's wait from when it was cut or last placed
const LINGER = 90_000; // how long a piece that went somewhere stays

const box = el("div"), rows = el("div", "rows"), line = el("div", "line"), field = el("textarea"), grip = el("div", "grip");
box.id = "box";
field.rows = 1;
field.value = sessionStorage.getItem("box-field") || "";
grip.title = "Move";
line.append(el("span", "for", "To your chats, for now"), field);
box.append(rows, line, grip);
document.body.append(box);

// Where he left it.
const at = JSON.parse(localStorage.getItem("box-at") || "null");
if (at) Object.assign(box.style, { left: `${at.x}px`, bottom: `${at.y}px`, transform: "none" });
grip.addEventListener("pointerdown", (e) => {
  const r = box.getBoundingClientRect(), dx = e.clientX - r.left, dy = r.bottom - e.clientY;
  grip.setPointerCapture(e.pointerId);
  const move = (m) => {
    const x = Math.max(0, Math.min(innerWidth - r.width, m.clientX - dx));
    const y = Math.max(0, Math.min(innerHeight - 40, innerHeight - m.clientY - dy));
    Object.assign(box.style, { left: `${x}px`, bottom: `${y}px`, transform: "none" });
    localStorage.setItem("box-at", JSON.stringify({ x, y }));
  };
  grip.addEventListener("pointermove", move);
  grip.addEventListener("pointerup", () => grip.removeEventListener("pointermove", move), { once: true });
});

field.addEventListener("input", () => { sessionStorage.setItem("box-field", field.value); fit(); });
field.addEventListener("keydown", (e) => {
  if (e.key !== "Enter" || e.shiftKey || e.isComposing) return;
  e.preventDefault();
  submit();
});
function fit() { field.style.height = "auto"; field.style.height = `${field.scrollHeight}px`; }
requestAnimationFrame(fit);

// Stretches the brain refused, kept in this browser, shown in every tab of
// it, until he sends one again or drops it.
const refused = () => JSON.parse(localStorage.getItem("box-refused") || "[]");
function setRefused(list) { localStorage.setItem("box-refused", JSON.stringify(list)); renderBox(); }
addEventListener("storage", (e) => e.key === "box-refused" && renderBox());

// The stretches this browser's tabs have said and the brain has not yet
// taken, by record, with their words: what a tab, or one that adopts a
// closed tab's records, shows as kept, and keeps if the brain refuses it.
const said = () => JSON.parse(localStorage.getItem("box-said") || "{}");
function setSaid(f) { const all = said(); f(all); localStorage.setItem("box-said", JSON.stringify(all)); }
onRefused((record, why) => {
  const text = said()[record.at];
  if (text == null) return;
  if (!refused().some((u) => u.key === record.at)) setRefused([...refused(), { key: record.at, text, why }]);
  setSaid((all) => delete all[record.at]);
});

// What the splitter is told besides his words: the chats a piece can go to,
// and the one he had in front of him.
function brief() {
  const chats = view.box.chats.map((c) => `- \`${c.id}\` ${c.name}`).join("\n") || "He has no chats open.";
  const open = view.box.chats.find((c) => c.id === openId);
  return `His open chats:\n${chats}\n\n${open ? `He had \`${open.id}\` (${open.name}) in front of him.` : "He had no chat in front of him."}`;
}

// Keep a stretch in this tab's store, as a record that starts its splitter:
// `{ included }` once it is stored, or `{ error }` if it could not be.
async function say(text) {
  const role = view.roles.find((r) => r.name === "splitter");
  if (!role) return { error: "this harness has no splitter role" };
  const about = brief();
  let key = null;
  const facts = (at) => {
    key = at;
    setSaid((all) => { all[at] = text; });
    return [{ Task: [`${at}.0`, { Created: {
      name: "Splitter", by: null, scope: "Max", origin: { Fresh: { role: role.id, workdir: null } },
      mode: "Autonomous", mandate: { text: digest(text), brief: digest(about), quotes: [] }, tuning: {},
    } }] }];
  };
  // A record that could not be stored was never kept: nothing shows it.
  const unkept = (error) => { if (key) setSaid((all) => delete all[key]); return { error }; };
  try {
    const kept = await keep(facts, [text, about]);
    if (kept.error) return unkept(kept.error);
    kept.included.then((why) => why == null && setSaid((all) => delete all[key]));
    return kept;
  } catch (e) {
    return unkept(e?.message ?? String(e));
  }
}

// The field's words, cleared only once this tab has stored them. While
// they are being stored the field is read-only and Enter does nothing.
let storing = false, failed = null;
async function submit() {
  const text = field.value.trim();
  if (!text || !view || storing) return;
  storing = field.readOnly = true;
  const kept = await say(text);
  storing = field.readOnly = false;
  failed = kept.error ?? null;
  if (!failed) {
    field.value = "";
    sessionStorage.removeItem("box-field");
    fit();
  }
  renderBox();
}

// Send a refused stretch again, once however many tabs or clicks ask.
function again(key) {
  return navigator.locks.request(`box-refused:${key}`, async () => {
    const u = refused().find((o) => o.key === key);
    if (!u) return;
    const kept = await say(u.text);
    if (!kept.error) setRefused(refused().filter((o) => o.key !== key));
  });
}

// The records of this tab, and of closed tabs it adopted, that the brain
// has not included yet.
function pending() {
  return replicas().flatMap((r) => r.records().flatMap((rec) =>
    rec.what.Said && r.status(Number(rec.at.split(".")[1])) === "pending" ? [{ at: rec.at, ...rec.what.Said }] : []));
}

const toValue = (to) => to === "nothing" ? "nothing" : to.chat;
const toFact = (v) => v === "nothing" ? "Nothing" : { Chat: v };

// Where a piece goes, as a menu: his open chats, or nothing. With a
// `label`, the menu shows that instead of a place: why it is lost.
function place(value, onPick, label) {
  const s = el("select", "to");
  if (label) s.append(new Option(label, ""));
  for (const c of view.box.chats) s.append(new Option(c.name, c.id));
  s.append(new Option("nothing", "nothing"));
  s.value = label ? "" : value;
  s.title = "Where it goes";
  s.addEventListener("change", () => s.value && onPick(s.value));
  return s;
}

// Send a piece to the chat its row shows, carrying the words its row shows.
const send = (p) => act([{ Sent: { cut: p.id, to: p.to.chat } }], [p.text]);

function row(cls, text, to, ...end) {
  const r = el("div", `row ${cls}`);
  const acts = el("span", "acts");
  acts.append(...end);
  r.append(el("span", "words", text), typeof to === "string" ? el("span", "to", to) : to, acts);
  return r;
}
const button = (name, title, f) => { const b = icon(name, "", title); b.addEventListener("click", f); return b; };

export function renderBox() {
  if (!view) return;
  const now = Date.now(), held = pending();
  const sending = new Set(held.flatMap(({ facts }) => facts.flatMap((f) => f.Sent ? [f.Sent.cut] : [])));
  // Rows by how much they need him: what is not in the record first, then
  // what went nowhere, then what is on its way, then what has gone.
  const [unsafe, lost, kept, cutting, waiting, gone] = [[], [], [], [], [], []];
  if (tab?.broken) {
    const b = el("button", "row banner", "This tab could not store your words. Reload to keep them.");
    b.title = tab.broken.message;
    b.addEventListener("click", () => location.reload());
    unsafe.push(b);
  } else if (failed) unsafe.push(row("unsafe", field.value.trim(), `not kept: ${failed}`));
  for (const u of refused()) {
    const r = row("unsafe", u.text, "not taken", button("send", "Send again", () => again(u.key)),
      button("cancel", "Drop", () => setRefused(refused().filter((o) => o.key !== u.key))));
    r.children[1].title = u.why;
    unsafe.push(r);
  }
  // A chat's pieces wait together: on the newest change to any of them.
  const due = new Map();
  for (const s of view.box.stretches) for (const p of s.pieces) {
    if (p.to.chat && !p.lost && p.sent == null) due.set(p.to.chat, Math.max(due.get(p.to.chat) || 0, p.changed + HOLD));
  }
  for (const s of view.box.stretches) {
    if (s.text == null) { lost.push(row("lost", "", "its words are missing from the record")); continue; }
    for (const u of s.uncut) {
      if (s.cutting) { cutting.push(row("", u.text, "cutting")); continue; }
      const cut = (to) => act([{ Cut: {
        span: { saying: { at: s.at, words: s.words }, version: s.words, range: { start: u.start, end: u.end } }, to,
      } }], [s.text]);
      lost.push(row("lost", u.text, place(null, (v) => cut(toFact(v)), "not cut"), button("cancel", "Drop", () => cut("Nothing"))));
    }
    for (const p of s.pieces) {
      const chat = p.to.chat, sent = p.sent != null;
      const placed = (v) => act([{ Placed: { cut: p.id, to: toFact(v) } }]);
      if (p.lost) {
        const menu = place(toValue(p.to), placed, chat ? "its chat ended" : "went nowhere");
        lost.push(row("lost", p.text, menu, button("cancel", "Drop", () => placed("nothing"))));
      } else if (sent) {
        if (now - p.sent < LINGER) gone.push(row("gone", p.text, `sent to ${p.to.name}`));
      } else if (chat) {
        const r = row("", p.text, place(chat, placed), button("send", "Send now", () => sending.has(p.id) || send(p)),
          button("cancel", "Drop", () => placed("nothing")));
        r.style.setProperty("--left", (Math.max(0, due.get(chat) - now) / HOLD).toFixed(3));
        waiting.push(r);
      } else if (now - p.changed < LINGER) gone.push(row("dropped", p.text, "dropped"));
    }
  }
  const words = said();
  for (const { at } of held) if (words[at] != null) kept.push(row("", words[at], "kept here"));
  // What the brain took, from a tab before a reload or a closed one.
  for (const r of replicas()) for (const key of Object.keys(words)) {
    const [replica, n] = key.split(".");
    if (replica === r.id && r.status(Number(n)) === "included") setSaid((all) => delete all[key]);
  }
  const out = [...unsafe, ...lost, ...kept, ...cutting, ...waiting, ...gone];
  // Rebuilt only when what they say changes, so a menu he has open stays
  // open while the hairlines shorten.
  const key = JSON.stringify(out.map((r) => [r.className, r.textContent, r.querySelector("select")?.value]));
  if (rows.dataset.key !== key) { rows.dataset.key = key; rows.replaceChildren(...out); }
  else out.forEach((r, i) => rows.children[i].style.setProperty("--left", r.style.getPropertyValue("--left")));
  // Sending what is due, with what any other tab of his sends: the brain
  // keeps one.
  for (const [chat, at] of due) {
    if (at > now) continue;
    for (const s of view.box.stretches) for (const p of s.pieces) {
      if (p.to.chat === chat && !p.lost && p.sent == null && !sending.has(p.id)) send(p);
    }
  }
}
setInterval(renderBox, 1000);
