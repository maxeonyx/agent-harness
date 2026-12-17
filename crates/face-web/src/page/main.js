import { $, fail } from "./base.js";
import { boot, tab } from "./tab.js";
import { byId, forgetRows, takeChange } from "./map.js";
import "./camera.js";
import { refresh } from "./draw.js";
import "./hover.js";
import "./chrome.js";
import "./actions.js";
import { hashed, moving, NEW, openId, openPending, route } from "./card.js";
import { liveReset } from "./log.js";
import { settleLocal } from "./compose.js";
import "./newchat.js";
import "./hints.js";
import { drawnAfter, staged } from "./health.js";

// ─── The page, started ─────────────────────────────────────────────────────
// The replica the page's rows came from: one that replaces it, its storage
// restored, starts from no rows.
let source = null;
// `arrived`: when the message that brought the change did (performance.now).
export async function viewArrived(fresh, arrived = performance.now()) {
  if (fresh) liveReset();
  if (tab !== source) { forgetRows(); source = tab; }
  staged("taking the change", () => takeChange(tab.changed()));
  settleLocal();
  // Taking the rows and drawing the map from them are a task each: on an
  // open each is over 100 ms, which as one task holds back input and frames.
  await new Promise((ok) => setTimeout(ok));
  await refresh();
  drawnAfter(arrived);
  const { task } = hashed();
  if (!openPending() && !openId && task && (byId[task] || task === NEW) && !moving.started) { moving.started = true; route(); }
}
boot().catch((e) => { $("#link").className = "down"; $("#link").title = `this tab could not start: ${e}`; fail("starting this tab", e); });
