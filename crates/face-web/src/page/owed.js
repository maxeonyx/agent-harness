import { $, ago, el, icon } from "./base.js";
import { act } from "./tab.js";
import { byId, view } from "./map.js";
import { go } from "./card.js";

// ─── What Max owes, as pages over the map ──────────────────────────────────
// `#actions`: what he owes, in his order (the view's `attention` row), as
// numbered gold tiles, with the one in front large beside them: what to do,
// a button to where it is done, and who waits. A click on a tile takes it
// (`Took`); Done says he finished a thing (`Finished`); his goals, in his
// order, move up and down (`GoalOrder`); what agents propose of his plan
// shows as theirs, beside his words it cites, and changes nothing until he
// accepts it (stating its plan as his own fact) or declines it. When the
// thing he took leaves underneath him, its card says how and by whom, with
// the next line below it, untaken; what left in the last day, and what
// became of proposals he did not decide, are one step down. A line read
// long enough ago that it may have moved says its age on the line itself;
// one gone from its source says since when, and those nobody waits on
// gather by day, to let go of together. Telling people what won't fit is
// one line (`tell`): its card lists each person the forecast says needs
// telling, with the sentence to send and each date beside the replay that
// allows it, and each telling is his `Told` (the date he gave them, or none
// yet), which takes that person out. `#waiting`: what is someone
// else's move: outside things whose move is not his, what he said is done
// until its source says so too, and what cannot be done before something
// else, each with who it waits on and for how long. Every number is the
// line's place in his whole order, as on the map's gold list.
const PAGES = { actions: "Actions", waiting: "Waiting" };
const page = el("section", "owed");
page.id = "owed";
page.hidden = true;
document.body.append(page);
let said = "";

// An owed line's text as the fact names it: `tell`, `reply:<task id>`, or a
// thing's `<source>/<kind>:<name>`.
function owedJson(text) {
  if (text === "tell") return "Tell";
  if (text.startsWith("reply:")) return { Reply: text.slice(6) };
  const slash = text.indexOf("/"), colon = text.indexOf(":", slash);
  return { Thing: { source: text.slice(0, slash), kind: text.slice(slash + 1, colon), name: text.slice(colon + 1) } };
}
async function state(fact, doing) {
  said = "";
  const why = await act(fact);
  if (why) { said = `Could not ${doing}: ${why}`; renderOwed(); }
}

// Who a party is, in a word, and their initials for a badge.
const partyName = (p) => !p ? "nobody" : p === "Max" ? "you" : p.Task ? byId[p.Task]?.name || "an agent" : (p.Person || p.Outside).name;
const initials = (name) => name.split(/[^A-Za-z0-9]+/).filter(Boolean).slice(0, 2).map((w) => w[0].toUpperCase()).join("");
const sourceName = (source) => source === "github.com" ? "GitHub" : source.startsWith("underview") ? "the old list" : source;
const clock = (ms) => new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
const dayName = (ms) => new Date(ms).toLocaleDateString([], { weekday: "short", day: "numeric", month: "short" });
// Why a line's reading may be out of date, in a few words for the line
// itself: gone from its source since a day, unreadable, or its age.
function aged(l) {
  const k = l.known, st = k?.stale;
  if (!st) return null;
  const source = sourceName(l.from || l.thing.split("/")[0]);
  if (st.Unread) return st.Unread.why === "NotFound" ? `gone from ${source} ${dayName(st.Unread.since)}` : `cannot read since ${dayName(st.Unread.since)}`;
  return `as of ${ago(k.as_of)} ago`;
}
const gone = (l) => l.known?.stale?.Unread?.why === "NotFound" && !l.waits.length;
// A line's chat, or its thing's name ("#61").
const named = (l) => l.task ? byId[l.task]?.name || "a chat" : l.known?.says.name || l.title;
const telling = (l) => l.owed === "tell";
// What doing it is, as a verb on his side of its state.
function verb(l) {
  if (l.task) return l.stopped ? "Look at" : "Reply to";
  if (telling(l)) return "Tell";
  const s = (l.known?.says.state || "").toLowerCase();
  return s.includes("review") ? "Review" : s.includes("approved") ? "Merge" : s.includes("changes") ? "Revise" : "Do";
}
const late = (l) => l.known?.says.due != null && l.known.says.due < Date.now();

const PR = '<circle cx="6" cy="5.5" r="2.2"/><circle cx="6" cy="18.5" r="2.2"/><circle cx="18" cy="18.5" r="2.2"/><path d="M6 7.7v8.6M18 16.3V9.5a3 3 0 0 0-3-3h-4"/><path d="M13 4l-2.5 2.5L13 9"/>';
const CHAT = '<circle cx="12" cy="12" r="8.5"/><path d="M10 8.5v7l5.5-3.5z"/>';
// A line read from underview's streams, which agents write, wears its list.
const LIST = '<path d="M9 6h11M9 12h11M9 18h11"/><path d="M3.5 6l1.2 1.2L7 4.8M3.5 12l1.2 1.2L7 10.8M3.5 18l1.2 1.2L7 16.8"/>';
const glyph = (l) => { const s = el("span", "ic"); s.innerHTML = `<svg viewBox="0 0 24 24">${l.task ? CHAT : l.from?.startsWith("underview") ? LIST : PR}</svg>`; return s; };

// A gold tile: its number, what it is, its title, who waits.
function tile(l, n, on) {
  const b = el("button", `n gold${late(l) ? " late" : ""}${on ? " on" : ""}`);
  b.type = "button";
  b.style.setProperty("--delay", `${-n * 1.7}s`);
  const gl = el("span", "gl"), s = el("s");
  s.append(el("i"), el("u"));
  gl.append(s);
  const tx = el("span", "tx");
  tx.append(el("b", "", l.task || telling(l) ? named(l) : `${named(l)} ${l.title}`));
  if (l.known?.says.due != null) tx.append(el("span", "due", new Date(l.known.says.due).toLocaleDateString([], { day: "numeric", month: "short" })));
  const age = aged(l);
  if (age) { tx.append(el("small", "aged", age)); b.classList.add("stale"); }
  b.append(gl, el("span", "num", String(n)), glyph(l), tx);
  const who = l.waits[0];
  if (who) { const av = el("span", "av", initials(who.name)); av.title = `${who.name} waits on you`; b.append(av); }
  b.title = on ? "You are on this" : "Take this one";
  b.onclick = () => { if (!on) state({ Took: { owed: owedJson(l.owed) } }, "take it"); };
  return b;
}

// The line in front: what to do, where, and why.
function front(l, n, goals, untaken) {
  const card = el("article", `ask${untaken ? " next" : ""}`);
  const head = el("div", "head");
  head.append(el("h1", "", `${verb(l)} ${named(l)}?`));
  const who = l.waits[0];
  if (who) { const by = el("span", "by"); by.append(el("span", "av", initials(who.name)), `${who.name} waits`); head.append(by); }
  card.append(head);
  if (l.task) {
    const open = el("button", "big to-chat", `Open ${named(l)}`);
    open.type = "button";
    open.onclick = () => go(l.task);
    card.append(open);
  } else {
    const url = l.known?.says.url;
    const open = el(url ? "a" : "span", "big to-github", url ? `${verb(l)} ${named(l)} on ${sourceName(l.thing.split("/")[0])}` : "Nowhere to open it");
    if (url) { open.href = url; open.target = "_blank"; open.rel = "noopener"; open.append(icon("open").firstChild); }
    card.append(open);
  }
  const why = el("ul", "why");
  if (!l.task) why.append(el("li", "", l.title));
  if (l.stopped) why.append(el("li", "", `It stopped ${ago(l.stopped)} ago, mid-way with you`));
  if (l.waits.length) why.append(el("li", "", `${l.waits.map((w) => w.name).join(", ")} ${l.waits.length > 1 ? "wait" : "waits"} on you`));
  const goal = l.serves && goals.find((g) => g.id === l.serves);
  if (goal) why.append(el("li", "", `For ${goal.name}`));
  why.append(el("li", "quiet", `Yours for ${ago(l.entered)}${aged(l) ? `; ${aged(l)}, so it may have moved` : ""}`));
  card.append(why);
  const acts = el("div", "side");
  if (l.thing) {
    const done = el("button", "btn", "Done");
    done.type = "button";
    done.title = "You finished it: it waits until its source says so too";
    done.onclick = () => state({ Finished: { owed: owedJson(l.owed) } }, "say it is done");
    acts.append(done);
  }
  if (l.stopped) {
    const dismiss = el("button", "btn", "Dismiss");
    dismiss.type = "button";
    dismiss.title = "Nothing is left to do with it";
    dismiss.onclick = () => state({ Finished: { owed: owedJson(l.owed) } }, "dismiss it");
    acts.append(dismiss);
  }
  if (untaken) {
    const take = el("button", "btn", "Take it");
    take.type = "button";
    take.title = "Make this the one you are on";
    take.onclick = () => state({ Took: { owed: owedJson(l.owed) } }, "take it");
    acts.prepend(take);
  }
  acts.append(el("span", "", `Number ${n} of what you owe`));
  card.append(acts);
  return card;
}

// Telling people what won't fit: the people computed to miss their date
// apart from those no date can be given, each promise with why, its date
// and the replay beside it, and his ways to say he told them. Nothing is
// chosen for him: a date he gave is his to type. A telling names the wait
// it was for and keeps the sentence when he sent it as shown.
function tellCard(l, n, t) {
  const card = el("article", "ask tell");
  const head = el("div", "head");
  head.append(el("h1", "", l.title));
  card.append(head);
  if (!t || t.error) {
    const why = el("ul", "why");
    for (const e of t?.error || ["The forecast is not in the view"]) why.append(el("li", "", e));
    card.append(why);
    return card;
  }
  if (t.open_only) card.append(el("p", "side", "Only reviews read while still open are in your history so far, which leaves out the quick ones, so no review can be dated until your closed reviews are read."));
  const told = (pr, date, words, doing) =>
    state({ Told: { thing: owedJson(pr.thing).Thing, person: pr.handle, date, wait: pr.since, words } }, doing);
  for (const [late, heading] of [[true, "Won't get it by when they expect"], [false, "You can't give a date yet"]]) {
    const group = t.people.filter((p) => p.late === late);
    if (!group.length) continue;
    card.append(el("h2", "", heading));
    for (const p of group) {
      const box = el("section", "person");
      box.append(el("h3", "", p.name));
      const list = el("ul", "why");
      for (const pr of p.promises) {
        const li = el("li", "", `${pr.what}: ${pr.why}`);
        li.append(el("small", "", ` ${pr.date}${pr.replay ? ` (${pr.replay})` : ""}; expected ${pr.expected || "when, not known"}${pr.told ? `; ${pr.told}` : ""}`));
        const label = el("label", "", "The date you gave them ");
        const day = el("input");
        day.type = "date";
        label.append(day);
        const gave = el("button", "btn", "Gave this date"), none = el("button", "btn", "Said no date yet");
        gave.type = none.type = "button";
        gave.disabled = true;
        day.oninput = () => { gave.disabled = !day.value; };
        gave.onclick = () => told(pr, day.value, null, "say what you told them");
        none.onclick = () => told(pr, null, null, "say what you told them");
        const row = el("div", "side");
        row.append(label, gave, none);
        li.append(row);
        list.append(li);
      }
      const sent = el("button", "btn", "Sent as written");
      sent.type = "button";
      sent.title = "You sent this sentence: it is kept, and each date in it, or no date yet, is the date you gave them";
      sent.onclick = async () => { for (const pr of p.promises) await told(pr, pr.by, p.sentence, "say what you told them"); };
      box.append(list, el("q", "", p.sentence), sent);
      card.append(box);
    }
  }
  card.append(el("div", "side", `Number ${n} of what you owe`));
  return card;
}

// What he told that nothing can check, what is not late on its own or fits
// with the others (each with what the check with the others says), the
// check's rate and replay, and inputs the forecast set aside:
// shown quietly, so what the tell line leaves out can be seen.
function untold(t) {
  if (!t || t.error || (!t.alone.length && !t.told.length && !t.set_aside.length)) return [];
  const box = el("section", "glazed goals");
  if (t.told.length) {
    box.append(el("h2", "", "Told, but nothing can check it"));
    for (const p of t.told) box.append(el("div", "row", `${p.name}: ${p.what}, ${p.told}; back on your list ${p.back}${p.sent ? `. You sent: "${p.sent}"` : ""}`));
  }
  if (t.alone.length) {
    box.append(el("h2", "", "Not late on its own"));
    for (const p of t.alone) box.append(el("div", "row", `${p.name}: ${p.what}, ${p.date}, expected ${p.expected}; ${p.replay}; with the others: ${p.together}${p.told ? `; ${p.told}` : ""}`));
    box.append(el("div", "row", t.bound));
  }
  if (t.set_aside.length) {
    box.append(el("h2", "", "Set aside by the forecast"));
    for (const why of t.set_aside) box.append(el("div", "row", why));
  }
  return [box];
}

// His goals, in his order: the order he set, then any he has not placed.
function goalList(a) {
  const live = a.goals.filter((g) => !g.dropped);
  const order = [...(a.ordered || []).filter((id) => live.some((g) => g.id === id)), ...live.map((g) => g.id).filter((id) => !(a.ordered || []).includes(id))];
  const box = el("section", "glazed goals");
  box.append(el("h2", "", order.length ? "Your goals, in order" : "No goals yet"));
  order.forEach((id, i) => {
    const g = live.find((x) => x.id === id), row = el("div", "row");
    const move = (to) => {
      const next = [...order];
      [next[i], next[to]] = [next[to], next[i]];
      state({ GoalOrder: { order: next } }, "order your goals");
    };
    const up = icon("up", "", "Move up"), down = icon("down", "", "Move down");
    up.disabled = i === 0; down.disabled = i === order.length - 1;
    up.onclick = () => move(i - 1); down.onclick = () => move(i + 1);
    row.append(el("span", "num", String(i + 1)), el("span", "name", g.name), up, down);
    if (!a.ordered?.includes(id)) row.title = "Not placed in your order yet";
    box.append(row);
  });
  return box;
}

// An owed thing as a fact holds it, in its text form.
const owedText = (o) => o === "Tell" ? "tell" : o.Reply ? `reply:${o.Reply}` : `${o.Thing.source}/${o.Thing.kind}:${o.Thing.name}`;
// The text of his words, from their content blocks.
function wordsText(words) {
  try { return JSON.parse(words).filter((b) => b.type === "text").map((b) => b.text).join(" "); } catch { return words; }
}

// What agents propose of his plan, oldest first: what each would change,
// whose it is, the words of his it rests on, and his Accept and Decline.
function proposals(a, lines) {
  const open = (a.proposals || []).filter((p) => !p.became), settled = (a.proposals || []).filter((p) => p.became);
  if (!a.proposals?.length) return [];
  const his = (id) => a.goals.find((g) => g.id === id && !g.dropped);
  const goalName = (id) => his(id)?.name || a.proposals.find((p) => p.plan.Goal?.id === id)?.plan.Goal.name || "a goal";
  const owedName = (o) => { const x = lines.find((x) => x.l.owed === owedText(o)); return x ? `${x.n}. ${named(x.l)}` : owedText(o); };
  const box = el("section", "glazed goals proposals");
  box.append(el("h2", "", "Proposed by agents, until you accept"));
  const earlier = el("details", "earlier");
  earlier.append(el("summary", "", `${settled.length} earlier ${settled.length === 1 ? "proposal" : "proposals"}`));
  for (const p of [...open, ...settled]) {
    const { Goal: g, GoalOrder: o, Serves: sv, Needs: nd, Away: aw, Told: td } = p.plan;
    let what, missing = [];
    if (g) {
      const was = a.goals.find((x) => x.id === g.id);
      what = !was ? `New ${g.kind === "Value" ? "value" : "goal"}: ${g.name}` : g.dropped && !was.dropped ? `Drop ${was.name}` : was.name !== g.name ? `Rename ${was.name} to ${g.name}` : `Change ${g.name}`;
    } else if (o) {
      what = `Your goals in this order: ${o.order.map(goalName).join(", ")}`;
      missing = o.order.filter((id) => !his(id));
    } else if (sv) {
      what = `${owedName(sv.owed)} serves ${sv.goal ? goalName(sv.goal) : "no goal"}`;
      missing = sv.goal && !his(sv.goal) ? [sv.goal] : [];
    } else if (aw) {
      what = `${aw.off === "Everyone" ? "Everyone is off" : "You're away"} from ${aw.from}, back ${aw.back}${aw.holds ? "" : ": taken back"}`;
    } else if (td) {
      what = `You told ${td.person.name} when to expect ${owedName({ Thing: td.thing })}: ${td.date || "no date yet"}`;
    } else {
      what = `${owedName(nd.owed)} ${nd.holds ? "waits on" : "no longer waits on"} ${owedName(nd.on)}`;
    }
    const row = el("div", "row proposal"), tx = el("span", "tx");
    tx.append(el("b", "", what), el("small", "", `Proposed by ${byId[p.by]?.name || "an agent"} ${ago(p.at)} ago`));
    if (p.words) tx.append(el("q", "", wordsText(p.words)));
    if (p.became) {
      // One step down: what became of it, and his Clear, which declines it.
      tx.append(el("small", "first", p.became.Replaced ? `Replaced by its agent's newer proposal at ${clock(p.became.Replaced)}` : "About something you no longer owe"));
      const clear = el("button", "btn", "Clear");
      clear.type = "button";
      clear.onclick = () => state({ Declined: p.plan }, "clear it");
      row.append(tx, clear);
      earlier.append(row);
      continue;
    }
    const yes = el("button", "btn", "Accept"), no = el("button", "btn", "Decline");
    yes.type = no.type = "button";
    yes.disabled = missing.length > 0;
    if (missing.length) tx.append(el("small", "first", `Accept ${missing.map(goalName).join(" and ")} first: only proposed so far`));
    yes.onclick = () => state(p.plan, "accept it");
    no.onclick = () => state({ Declined: p.plan }, "decline it");
    row.append(tx, yes, no);
    box.append(row);
  }
  if (!open.length) box.append(el("p", "none", "None open"));
  if (settled.length) box.append(earlier);
  return [box];
}

// How a thing left his list, from its reading: "Merged by Ana 14:03", or
// whose move it is now.
function how(x) {
  const s = x.known.says, by = x.by;
  const word = s.state.charAt(0).toUpperCase() + s.state.slice(1);
  if (s.ended != null) return by ? `${word} by ${by.who.name} ${clock(by.since ?? x.at)}` : `${word} ${clock(x.at)}`;
  return `${partyName(s.whose).replace(/^./, (c) => c.toUpperCase())}'s move now: ${s.state}, ${clock(x.at)}`;
}
// The thing he took, which left underneath him: how, and by whom.
function leftCard(x) {
  const card = el("article", "ask gone-card");
  card.append(el("h1", "", how(x)));
  const why = el("ul", "why");
  why.append(el("li", "", `${x.known.says.name} ${x.title}`), el("li", "quiet", "It left your list; the next is below, for you to take"));
  card.append(why);
  return card;
}
// Lines gone from a source that nobody waits on, by the day they went:
// one tile to let them go together, or open.
function goneGroup(rows) {
  const box = el("details", "gone-group");
  const first = rows[0].l, source = sourceName(first.from || first.thing.split("/")[0]);
  const sum = el("summary");
  sum.append(el("b", "", `${rows.length} left ${source} ${dayName(first.known.stale.Unread.since)}`));
  const go = el("button", "btn", "Let them go");
  go.type = "button";
  go.title = "Gone from where they were kept: say each is done";
  go.onclick = (e) => { e.preventDefault(); state(rows.map((x) => ({ Finished: { owed: owedJson(x.l.owed) } })), "let them go"); };
  sum.append(go);
  box.append(sum);
  for (const x of rows) box.append(tile(x.l, x.n, false));
  return box;
}
function actions(a, lines) {
  const doing = lines.filter((x) => x.l.ready && !x.l.said_done);
  const leftTaken = (a.left || []).find((x) => x.owed === a.taken);
  const taken = leftTaken ? null : doing.find((x) => x.l.owed === a.taken);
  const shown = taken || doing[0];
  const left = el("div", "col left"), right = el("div", "col right");
  const list = el("div", "tiles");
  const groups = new Map();
  for (const x of doing) {
    if (gone(x.l)) {
      const key = `${x.l.from || x.l.thing.split("/")[0]} ${dayName(x.l.known.stale.Unread.since)}`;
      if (!groups.has(key)) { groups.set(key, []); list.append(groups.get(key).box = el("div")); }
      groups.get(key).push(x);
    } else list.append(tile(x.l, x.n, x === taken));
  }
  for (const rows of groups.values()) rows.box.replaceWith(goneGroup(rows));
  if (!doing.length) list.append(el("p", "none", "Nothing you owe now"));
  left.append(list);
  if (leftTaken) right.append(leftCard(leftTaken));
  if (shown) {
    right.append(telling(shown.l) ? tellCard(shown.l, shown.n, a.tell) : front(shown.l, shown.n, a.goals, !taken));
    const goal = shown.l.serves && a.goals.find((g) => g.id === shown.l.serves);
    const more = goal && doing.filter((x) => x !== shown && x.l.serves === goal.id);
    if (more?.length) {
      const box = el("section", "more");
      box.append(el("h2", "", `More for ${goal.name}`));
      for (const x of more) box.append(tile(x.l, x.n, false));
      right.append(box);
    }
  }
  right.append(...untold(a.tell), goalList(a), ...proposals(a, lines));
  if (a.left?.length) {
    const box = el("details", "glazed goals earlier");
    box.append(el("summary", "", `${a.left.length} left your list in the last day`));
    for (const x of a.left) {
      const row = el("div", "row");
      row.append(el("span", "name", `${x.known.says.name} ${x.title}`), el("small", "", how(x)));
      box.append(row);
    }
    right.append(box);
  }
  return [left, right];
}

// One row of the Waiting page: what, who it waits on, since when.
function waitRow(title, on, since, note) {
  const r = el("div", "wait");
  const tx = el("span", "tx");
  tx.append(el("b", "", title));
  if (note) tx.append(el("small", "", note));
  r.append(el("span", "av", initials(on)), tx, el("span", "age", since ? ago(since) : ""));
  r.title = `Waits on ${on}`;
  return r;
}
function waiting(a, lines) {
  const groups = new Map();
  const put = (on, row) => { if (!groups.has(on)) groups.set(on, []); groups.get(on).push(row); };
  for (const { thing, known } of view.outside?.known || []) {
    const s = known.says;
    if (s.ended != null || s.whose === "Max") continue;
    put(partyName(s.whose), waitRow(`${s.name} ${s.title}`, partyName(s.whose), s.since ?? known.changed_at, s.state));
  }
  for (const { l, n } of lines) {
    if (l.said_done) {
      const on = l.thing ? sourceName(l.thing.split("/")[0]) : "the chat";
      put(on, waitRow(`${n}. ${l.task ? named(l) : `${named(l)} ${l.title}`}`, on, l.said_done, `You said it is done; ${on} has not said so yet`));
    } else if (!l.ready) {
      const first = l.needs.map((o) => lines.find((x) => x.l.owed === o)).filter(Boolean);
      put("You, first", waitRow(`${n}. ${l.task ? named(l) : `${named(l)} ${l.title}`}`, "You, first", l.entered, `After ${first.map((x) => `${x.n}. ${named(x.l)}`).join(", ") || "what it needs"}`));
    }
  }
  const col = el("div", "col wide");
  if (!groups.size) col.append(el("p", "none", "Nothing waits on anyone else"));
  for (const [on, rows] of groups) {
    const g = el("section", "group");
    const h = el("h2");
    h.append(el("span", "av", initials(on)), el("b", "", on), el("span", "", `· ${rows.length} waiting`));
    const box = el("div", "glazed");
    box.append(...rows);
    g.append(h, box);
    col.append(g);
  }
  return [col];
}

// The page the hash names, drawn again from the view.
const shown = () => PAGES[location.hash.slice(1)] ? location.hash.slice(1) : null;
export function renderOwed() {
  const which = shown();
  page.hidden = !which;
  document.body.classList.toggle("owed-open", !!which);
  const a = view?.attention;
  counts(a);
  if (!which || !a) return;
  const lines = a.lines.map((l, i) => ({ l, n: i + 1 }));
  const nav = el("nav", "tabs");
  for (const [k, name] of Object.entries(PAGES)) {
    const t = el("a", k === which ? "on" : "", name);
    t.href = `#${k}`;
    nav.append(t);
  }
  const back = el("a", "map", "Map");
  back.href = "#";
  nav.append(back);
  const body = el("div", "cols");
  body.append(...(which === "actions" ? actions(a, lines) : waiting(a, lines)));
  page.replaceChildren(nav, ...(said ? [el("p", "said", said)] : []), body);
}

// Reach: a button for each page in the chrome, Actions with how many he owes now.
const reach = Object.fromEntries(Object.entries(PAGES).map(([k, name]) => {
  const b = el("a", "icon owed-go");
  b.href = `#${k}`;
  b.title = name;
  b.setAttribute("aria-label", name);
  b.innerHTML = `<svg viewBox="0 0 24 24">${k === "actions" ? CHAT : '<path d="M7 4h10M7 20h10M8 4c0 5 8 5 8 8s-8 3-8 8M16 4c0 5-8 5-8 8"/>'}</svg><span class="count"></span>`;
  return [k, b];
}));
$("#bottom").prepend(reach.actions, reach.waiting);
function counts(a) {
  const n = a ? a.lines.filter((l) => l.ready && !l.said_done).length : 0;
  $(".count", reach.actions).textContent = n ? String(n) : "";
}
addEventListener("hashchange", () => { said = ""; renderOwed(); });
addEventListener("keydown", (e) => { if (e.key === "Escape" && shown()) location.hash = ""; });
// Ages grow as the minutes pass.
setInterval(() => { if (shown()) renderOwed(); }, 30_000);
renderOwed();
