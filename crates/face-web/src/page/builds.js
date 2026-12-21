import { $, el } from "./base.js";
import { view } from "./map.js";
import { can } from "./tab.js";

// ─── Which build runs ──────────────────────────────────────────────────────
// A quiet line beside the usage: the commit the brain runs, and while a
// relaunch is in play, how it stands: a build checking its gate, with
// the face read-only, then under way, or how it ended: opened, held, refused
// at rehearsal, not checked, failed its gate, or went back, and why. Limbs still on the
// build before say so until they move. Hovering it shows all of that as a
// table. A build that waits for Max's pause before it switches shows as a
// button beside it: a click switches to it now.
const badge = el("span", "build"), commitEl = el("span"), nowEl = el("span", "now"), card = el("div", "pop");
badge.tabIndex = 0;
badge.append(commitEl, nowEl, card);
const switchEl = el("button", "switch");
switchEl.hidden = true;
switchEl.title = "It switches once you have paused; switch now";
switchEl.onclick = async () => {
  switchEl.disabled = true;
  const r = await fetch("/switch", { method: "POST" }).catch((e) => e);
  if (!r.ok) { switchEl.disabled = false; switchEl.title = `Couldn't switch: ${r.status ? await r.text() : r.message}`; }
};
$("#corner").append(badge, switchEl);
export function renderBuilds() {
  const r = view.relaunch;
  const waiting = view.waiting;
  switchEl.hidden = !waiting;
  if (waiting) {
    switchEl.disabled = waiting.switching;
    switchEl.textContent = waiting.switching ? "Switching…" : `Switch to ${waiting.commit.slice(0, 7)}`;
  }
  const old = view.superseded || [];
  const rows = [["Build", view.source || "Unknown"]];
  let now = "";
  if (can.checking) { now = `Checking build ${can.checking.slice(0, 7)}`; rows.push(["Checking", `${can.checking}: what you send waits here until a build opens`]); }
  else if (r?.stage === "under way") now = "Relaunching…";
  else if (r) { now = r.stage[0].toUpperCase() + r.stage.slice(1); rows.push([now, r.why || ""]); }
  if (old.length) rows.push(["On the old build", old.join(", ")]);
  commitEl.textContent = (view.source || "").replace(/^(\w{7})\w*/, "$1");
  nowEl.textContent = old.length && !now ? `${old.length} limb${old.length > 1 ? "s" : ""} behind` : now;
  badge.classList.toggle("back", !can.checking && !!r && r.stage !== "under way" && r.stage !== "opened");
  const key = JSON.stringify(rows);
  if (card.dataset.key === key) return;
  card.dataset.key = key;
  const table = el("table");
  for (const [k, x] of rows) { const tr = el("tr"); tr.append(el("td", null, k), el("td", null, x)); table.append(tr); }
  card.replaceChildren(table);
}
