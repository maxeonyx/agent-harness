// His box: one place on every page to say anything, which the record keeps
// before anything else can fail (crates/core/src/cut.rs).
//
// A stretch he types is his message to the splitter, a standing chat of
// his: a draft opened and sent in one record of this tab, kept in its store
// until the brain includes it, so a reload, a dropped link or a relaunch
// ships it again and the brain skips what it has. The field clears only
// once that record is stored; until then what he typed stays in it, and in
// this browser across a reload. With no splitter running, the stretch
// starts one, as its mandate; the brain runs one at most, so a tab whose
// splitter lost to another tab's says its stretch again beside that one,
// which nothing of the refused record reached. A stretch the brain refuses
// otherwise stays on his box, in this browser, until he sends it again or
// drops it.
//
// The splitter cuts each stretch into pieces; each shows as a row saying
// which of his chats it goes to: the harness has nowhere else yet. A piece for a chat waits here (the hairline), so he can
// put it elsewhere, then this tab sends it, carrying the words its row
// showed: any tab of his may, and the brain takes the first and refuses the
// rest, so a piece is sent once however many tabs are open.
//
// What went nowhere he chose is a failure, and shows as one, in red, until
// he deals with it: a piece the splitter put on nothing, a piece no open
// chat holds, words left uncut, a stretch not kept or not taken. Each row
// is one piece, shown once.
import { el, icon } from "./base.js";
import { act, digest, keep, tab } from "./tab.js";
import { view } from "./map.js";

const HOLD = 60_000; // a piece's wait from when it was cut or last placed
const LINGER = 90_000; // how long a piece that went somewhere stays
const CUTTING = 60_000; // how long uncut words wait on the splitter before they are his to place

const box = el("div"), rows = el("div", "rows"), field = el("textarea"), grip = el("div", "grip");
box.id = "box";
field.rows = 1;
field.placeholder = "Say anything. For now, it goes to your chats.";
field.value = localStorage.getItem("box-field") || "";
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

field.addEventListener("input", () => { localStorage.setItem("box-field", field.value); fit(); });
field.addEventListener("keydown", (e) => {
  if (e.key !== "Enter" || e.shiftKey || e.isComposing) return;
  e.preventDefault();
  submit();
});
function fit() { field.style.height = "auto"; field.style.height = `${field.scrollHeight}px`; }
requestAnimationFrame(fit);

// Why the field's words could not be kept in this tab; they stay in it.
let failed = null;
// Stretches the brain refused, kept in this browser until he deals with them.
const unkept = () => JSON.parse(localStorage.getItem("box-unkept") || "[]");
function setUnkept(list) { localStorage.setItem("box-unkept", JSON.stringify(list)); renderBox(); }
function refused(key, text, why) { if (!unkept().some((u) => u.key === key)) setUnkept([...unkept(), { key, text, why }]); }

// Stretches whose splitter lost to another tab's, said again beside it.
const resaid = new Set();

// Keep a stretch in this tab's store, as a record the brain will take:
// `{ included }` once it is stored, or `{ error }` if it could not be.
async function say(text) {
  const splitter = view.box.splitter, role = view.roles.find((r) => r.name === "splitter");
  if (!splitter && !role) return { error: "no splitter role is defined" };
  const words = digest(text);
  let key = null;
  const facts = (at) => {
    key = at;
    return splitter
      ? [{ Draft: [`${at}.0`, { Opened: { session: splitter } }] }, { Draft: [`${at}.0`, { Send: { text: words } }] }]
      : [{ Task: [`${at}.0`, { Created: {
        name: "Splitter", by: null, scope: "Max", origin: { Fresh: { role: role.id, workdir: null } },
        mode: "Standing", mandate: { text: words, brief: null, quotes: [] }, tuning: {},
      } }] }];
  };
  let kept;
  try { kept = await keep(facts, [text]); } catch (e) { return { error: e?.message ?? String(e) }; }
  if (kept.error) return kept;
  kept.included.then((why) => {
    if (why == null) return;
    if (!splitter && view.box.splitter) {
      resaid.add(key);
      say(text).then((again) => again.error && refused(key, text, again.error));
      return;
    }
    refused(key, text, why);
  });
  return kept;
}

// The field's words, cleared only once this tab has stored them.
async function submit() {
  const text = field.value.trim();
  if (!text || !view) return;
  const kept = await say(text);
  failed = kept.error ?? null;
  if (!failed && field.value.trim() === text) {
    field.value = "";
    localStorage.removeItem("box-field");
    fit();
  }
  renderBox();
}

// This tab's records the brain has not included yet, with their times.
function pending() {
  if (!tab) return [];
  return tab.records().flatMap((r) => r.what.Said && tab.status(Number(r.at.split(".")[1])) === "pending" ? [{ at: r.at, ...r.what.Said }] : []);
}

// Its stretches not yet in the brain: what it typed, kept here.
function pendingStretches(said) {
  const out = [];
  for (const { at, facts, values } of said) {
    const text = (id) => values.find((v) => typeof v === "string" && digest(v) === id);
    for (const f of facts) {
      const created = f.Task?.[1]?.Created, sent = f.Draft?.[1]?.Send;
      const beside = facts.some((o) => view.box.splitters.includes(o.Draft?.[1]?.Opened?.session));
      const splitter = view.roles.find((r) => r.id === created?.origin?.Fresh?.role)?.name === "splitter";
      const words = splitter ? text(created.mandate.text) : sent && beside ? text(sent.text) : null;
      if (words) out.push({ key: at, text: words, n: Number(at.split(".")[1]) });
    }
  }
  return out;
}

// Stretches seen pending: one that leaves pending refused, even after a
// reload took the promise of what became of it, is kept as refused.
const watching = new Map();
function watch(stretches) {
  const now = new Set(stretches.map((s) => s.key));
  for (const [key, s] of watching) {
    if (now.has(key)) continue;
    watching.delete(key);
    if (resaid.has(key)) continue;
    const status = tab.status(s.n);
    if (status?.refused) refused(key, s.text, status.refused);
  }
  for (const s of stretches) watching.set(s.key, s);
}

const toValue = (to) => to === "nothing" ? "nothing" : to.chat;
const toFact = (v) => v === "nothing" ? "Nothing" : { Chat: v };

// Where a piece goes, as a menu: his open chats, or nothing. With a
// `label`, the menu shows that instead of a place: why it is lost, or
// where it was sent (and then it is shut).
function place(value, onPick, label, sent) {
  const s = el("select", "to");
  if (label) s.append(new Option(label, ""));
  if (sent) { s.disabled = true; return s; }
  for (const c of view.box.chats) s.append(new Option(c.name, c.id));
  s.append(new Option("nothing", "nothing"));
  s.value = label ? "" : value;
  s.title = "Where it goes";
  s.addEventListener("change", () => s.value && onPick(s.value));
  return s;
}

// Send pieces, each in a record of its own carrying the words its row
// shows. Another tab may have sent one first: the brain refuses it then.
const inFlight = new Set();
function sendPieces(pieces) {
  for (const p of pieces) {
    if (inFlight.has(p.id)) continue;
    inFlight.add(p.id);
    act([{ Sent: { cut: p.id } }], [p.text]).then(() => inFlight.delete(p.id));
  }
}

function row(cls, text, to, ...end) {
  const r = el("div", `row ${cls}`);
  const acts = el("span", "acts");
  acts.append(...end);
  r.append(el("span", "words", text), typeof to === "string" ? el("span", "to", to) : to, acts);
  return r;
}

export function renderBox() {
  if (!view) return;
  const now = Date.now(), said = pending();
  const sending = new Set(said.flatMap(({ facts }) => facts.flatMap((f) => f.Sent ? [f.Sent.cut] : [])));
  const out = [];
  const drop = (title, f) => { const b = icon("cancel", "", title); b.addEventListener("click", f); return b; };
  // A chat's pieces wait together: on the newest change to any of them.
  const due = new Map();
  for (const s of view.box.stretches) for (const p of s.pieces) {
    if (p.to.chat && !p.lost && p.sent == null) due.set(p.to.chat, Math.max(due.get(p.to.chat) || 0, p.changed + HOLD));
  }
  for (const s of view.box.stretches) {
    const runs = [...s.pieces.map((p) => ({ start: p.start, p })), ...s.uncut.map((u) => ({ start: u.start, u }))].sort((a, b) => a.start - b.start);
    for (const { p, u } of runs) {
      if (u) {
        if (view.box.splitter && now - s.at < CUTTING) { out.push(row("waiting", u.text, "cutting")); continue; }
        const cut = (to) => act([{ Cut: {
          span: { saying: { at: s.at, words: s.words }, version: s.words, range: { start: u.start, end: u.end } },
          to, about: "",
        } }], [s.text]);
        out.push(row("lost", u.text, place(null, (v) => cut(toFact(v)), "not placed"), drop("Drop", () => cut("Nothing"))));
        continue;
      }
      const chat = p.to.chat, sent = p.sent != null, settled = !p.lost && (!chat || sent);
      if (settled && now - (sent ? p.sent : p.changed) > LINGER) continue;
      const placed = (v) => act([{ Placed: { cut: p.id, to: toFact(v) } }]);
      const label = sent ? `sent to ${p.to.name}` : !p.lost ? null : p.to === "nothing" ? "went nowhere" : "not placed";
      const menu = place(toValue(p.to), placed, label, sent);
      let r;
      if (p.lost) r = row("lost", p.text, menu, drop("Drop", () => placed("nothing")));
      else if (chat && !sent) {
        const go = icon("send", "", "Send now");
        go.addEventListener("click", () => sendPieces([p]));
        r = row("", p.text, menu, go, drop("Drop", () => placed("nothing")));
        r.style.setProperty("--left", (Math.max(0, due.get(chat) - now) / HOLD).toFixed(3));
      } else r = row([sent && "gone", p.to === "nothing" && "nothing"].filter(Boolean).join(" "), p.text, menu);
      r.dataset.piece = p.id;
      if (p.about) r.firstChild.title = p.about;
      out.push(r);
    }
  }
  const stretches = pendingStretches(said);
  watch(stretches);
  for (const s of stretches) out.push(row("waiting", s.text, "kept here"));
  for (const u of unkept()) {
    const again = icon("send", "", "Send again");
    again.addEventListener("click", async () => {
      const kept = await say(u.text);
      if (!kept.error) setUnkept(unkept().filter((o) => o.key !== u.key));
    });
    const forget = drop("Drop", () => setUnkept(unkept().filter((o) => o.key !== u.key)));
    const r = row("lost refused", u.text, "not taken", again, forget);
    r.children[1].title = u.why;
    out.push(r);
  }
  if (failed) out.push(row("lost", field.value.trim(), `not kept: ${failed}`));
  // Rebuilt only when what they say changes, so a menu he has open stays
  // open while the hairlines shorten.
  const key = JSON.stringify(out.map((r) => [r.className, r.textContent, r.querySelector("select")?.value]));
  if (rows.dataset.key !== key) { rows.dataset.key = key; rows.replaceChildren(...out); }
  else out.forEach((r, i) => rows.children[i].style.setProperty("--left", r.style.getPropertyValue("--left")));
  // Sending what is due, with what any other tab of his sends: the brain
  // keeps one.
  for (const [chat, at] of due) {
    if (at > now) continue;
    sendPieces(view.box.stretches.flatMap((s) => s.pieces).filter((p) => p.to.chat === chat && !p.lost && p.sent == null && !sending.has(p.id)));
  }
}
setInterval(renderBox, 1000);
