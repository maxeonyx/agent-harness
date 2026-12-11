// His box: one place on every page to say anything, which the record keeps
// before anything else can fail (crates/core/src/cut.rs).
//
// A stretch he types is his message to the splitter, a standing chat of
// his: a draft opened and sent in one record of this tab, kept in its store
// until the brain includes it, so a reload, a dropped link or a relaunch
// ships it again and the brain skips what it has. With no splitter running,
// the stretch starts one, as its mandate. The splitter cuts each stretch
// into pieces; each shows as a row saying where it goes. A piece for a chat
// waits here (the hairline), so he can put it elsewhere, then this tab
// sends it: any tab of his may, and the brain takes the first and refuses
// the rest, so a piece is sent once however many tabs are open.
import { el, icon } from "./base.js";
import { act, digest, keep, tab } from "./tab.js";
import { isDone, view } from "./map.js";

const HOLD = 60_000; // a piece's wait from when it was cut or last placed
const LINGER = 90_000; // how long a piece that went somewhere stays
const CUTTING = 60_000; // how long uncut words wait on the splitter before they are his to place

const box = el("div"), rows = el("div", "rows"), field = el("textarea"), grip = el("div", "grip");
box.id = "box";
field.rows = 1;
field.placeholder = "Say anything";
grip.title = "Move";
box.append(rows, field, grip);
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

field.addEventListener("input", fit);
field.addEventListener("keydown", (e) => {
  if (e.key !== "Enter" || e.shiftKey || e.isComposing) return;
  e.preventDefault();
  send();
});
function fit() { field.style.height = "auto"; field.style.height = `${field.scrollHeight}px`; }

// Why the newest stretch this tab could not keep, shown on its row.
let unkept = null;

// The stretch, kept in this tab's store before the field clears.
async function send() {
  const text = field.value.trim();
  if (!text || !view) return;
  const splitter = view.box.splitter, role = view.roles.find((r) => r.name === "splitter");
  const words = digest(text);
  const facts = (at) => splitter
    ? [{ Draft: [`${at}.0`, { Opened: { session: splitter } }] }, { Draft: [`${at}.0`, { Send: { text: words } }] }]
    : [{ Task: [`${at}.0`, { Created: {
      name: "Splitter", by: null, scope: "Max", origin: { Fresh: { role: role?.id, workdir: null } },
      mode: "Standing", mandate: { text: words, brief: null, quotes: [] }, tuning: {},
    } }] }];
  if (!splitter && !role) { unkept = { text, why: "no splitter role is defined" }; return renderBox(); }
  const kept = await keep(facts, [text]);
  if (kept.error) { unkept = { text, why: kept.error }; return renderBox(); }
  unkept = null;
  field.value = "";
  fit();
  renderBox();
  const why = await kept.included;
  if (why) { unkept = { text, why }; renderBox(); }
}

// This tab's records the brain has not included yet, as facts.
function pending() {
  if (!tab) return [];
  return tab.records().flatMap((r) => r.what.Said && tab.status(Number(r.at.split(".")[1])) === "pending" ? [r.what.Said] : []);
}

// Its stretches not yet in the brain: what it typed, kept here.
function pendingStretches(said) {
  const out = [];
  for (const { facts, values } of said) {
    const text = (id) => values.find((v) => typeof v === "string" && digest(v) === id);
    for (const f of facts) {
      const created = f.Task?.[1]?.Created, sent = f.Draft?.[1]?.Send;
      if (created?.mode === "Standing") out.push(text(created.mandate.text));
      else if (sent && facts.some((o) => o.Draft?.[1]?.Opened?.session === view.box.splitter)) out.push(text(sent.text));
    }
  }
  return out.filter(Boolean);
}

const chats = () => view.tasks.filter((t) => !t.scope && t.mode === "user-facing" && !isDone(t));
const toValue = (to) => to === "list" ? "list" : to === "nothing" ? "nothing" : to.chat;
const toFact = (v) => v === "list" ? "Kept" : v === "nothing" ? "Nothing" : { Chat: v };

// Where a piece goes, as a menu: his chats, his list, nothing.
function place(value, onPick, sentTo) {
  const s = el("select", "to");
  if (sentTo != null) { s.append(new Option(sentTo, "")); s.disabled = true; return s; }
  if (value == null) s.append(new Option("not placed", ""));
  const named = new Set();
  for (const t of chats()) { s.append(new Option(t.name, t.id)); named.add(t.id); }
  if (value && !["list", "nothing"].includes(value) && !named.has(value)) s.append(new Option("a chat that has ended", value));
  s.append(new Option("your list", "list"), new Option("nothing", "nothing"));
  s.value = value ?? "";
  s.title = "Where it goes";
  s.addEventListener("change", () => s.value && onPick(s.value));
  return s;
}

const inFlight = new Set();
async function sendPieces(ids) {
  ids = ids.filter((id) => !inFlight.has(id));
  if (!ids.length) return;
  ids.forEach((id) => inFlight.add(id));
  // Another tab may have sent them first: the brain refuses this record then.
  await act(ids.map((cut) => ({ Sent: { cut } })));
  ids.forEach((id) => inFlight.delete(id));
}

export function renderBox() {
  if (!view) return;
  const now = Date.now(), said = pending();
  const sending = new Set(said.flatMap(({ facts }) => facts.flatMap((f) => f.Sent ? [f.Sent.cut] : [])));
  const out = [];
  // A chat's pieces wait together: on the newest change to any of them.
  const due = new Map();
  for (const s of view.box.stretches) for (const p of s.pieces) {
    if (p.to.chat && p.placed && p.sent == null) due.set(p.to.chat, Math.max(due.get(p.to.chat) || 0, p.changed + HOLD));
  }
  for (const s of view.box.stretches) {
    const runs = [...s.pieces.map((p) => ({ start: p.start, p })), ...s.uncut.map((u) => ({ start: u.start, u }))].sort((a, b) => a.start - b.start);
    for (const { p, u } of runs) {
      if (u) {
        const cutting = view.box.splitter && now - s.at < CUTTING;
        const row = el("div", cutting ? "row waiting" : "row unplaced");
        row.append(el("span", "words", u.text));
        if (cutting) { const t = el("span", "to", "cutting"); row.append(t); }
        else row.append(place(null, (v) => act([{ Cut: {
          span: { saying: { at: s.at, words: s.words }, version: s.words, range: { start: u.start, end: u.end } },
          words: digest(u.text), to: toFact(v), about: "",
        } }], [u.text])));
        row.append(el("span", "room"));
        out.push(row);
        continue;
      }
      const chat = p.to.chat, sent = p.sent != null, settled = !chat || sent;
      if (settled && now - (sent ? p.sent : p.changed) > LINGER) continue;
      const row = el("div", "row");
      row.classList.toggle("gone", sent);
      row.classList.toggle("nothing", p.to === "nothing");
      row.classList.toggle("unplaced", !p.placed);
      const words = el("span", "words", p.text);
      if (p.about) words.title = p.about;
      row.append(words, place(toValue(p.to), (v) => act([{ Placed: { cut: p.id, to: toFact(v) } }]), sent ? `sent to ${p.to.name}` : null));
      if (chat && !sent && p.placed) {
        const left = Math.max(0, due.get(chat) - now);
        row.style.setProperty("--left", (left / HOLD).toFixed(3));
        const now_ = icon("up", "", "Send now"), drop = icon("cancel", "", "Drop");
        now_.addEventListener("click", () => sendPieces([p.id]));
        drop.addEventListener("click", () => act([{ Placed: { cut: p.id, to: "Nothing" } }]));
        row.append(now_, drop);
      } else row.append(el("span", "room"));
      out.push(row);
    }
  }
  for (const text of pendingStretches(said)) {
    const row = el("div", "row waiting");
    row.append(el("span", "words", text), el("span", "to", "kept here"), el("span", "room"));
    out.push(row);
  }
  if (unkept) {
    const row = el("div", "row unplaced");
    row.append(el("span", "words", unkept.text), el("span", "to", `not kept: ${unkept.why}`), el("span", "room"));
    out.push(row);
  }
  // Rebuilt only when what they say changes, so a menu he has open stays
  // open while the hairlines shorten.
  const key = JSON.stringify(out.map((r) => [r.className, r.textContent, r.querySelector("select")?.value]));
  if (rows.dataset.key !== key) { rows.dataset.key = key; rows.replaceChildren(...out); }
  else out.forEach((r, i) => rows.children[i].style.setProperty("--left", r.style.getPropertyValue("--left")));
  // Sending what is due, with what any other tab of his sends: the brain
  // keeps one.
  for (const [chat, at] of due) {
    if (at > now) continue;
    const ids = view.box.stretches.flatMap((s) => s.pieces).filter((p) => p.to.chat === chat && p.placed && p.sent == null && !sending.has(p.id)).map((p) => p.id);
    sendPieces(ids);
  }
}
setInterval(renderBox, 1000);
