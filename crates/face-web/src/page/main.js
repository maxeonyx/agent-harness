import { $, fail } from "./base.js";
import { boot, tab } from "./tab.js";
import { byId, forgetRows, takeChange, view } from "./map.js";
import "./camera.js";
import { refresh } from "./draw.js";
import { fillTip, tipFor } from "./hover.js";
import "./chrome.js";
import "./actions.js";
import { hashed, moving, NEW, openId, openPending, renderPanel, route } from "./card.js";
import { liveReset } from "./log.js";
import { settleLocal } from "./compose.js";
import "./newchat.js";
import "./hints.js";

// ─── The page, started ─────────────────────────────────────────────────────
// The replica the page's rows came from: one that replaces it, its storage
// restored, starts from no rows.
let source = null;
export async function viewArrived(fresh) {
  if (fresh) liveReset();
  if (tab !== source) { forgetRows(); source = tab; }
  takeChange(tab.changed());
  settleLocal();
  // Taking the rows and drawing the map from them are a task each: on an
  // open each is over 100 ms, which as one task holds back input and frames.
  await new Promise((ok) => setTimeout(ok));
  await refresh();
  const { task } = hashed();
  if (!openPending() && !openId && task && (byId[task] || task === NEW) && !moving.started) { moving.started = true; route(); }
}
boot().catch((e) => { $("#link").className = "down"; $("#link").title = `this tab could not start: ${e}`; fail("starting this tab", e); });
// Waits grow between events: the hover's words, and the open card's.
setInterval(() => { if (view) { if (tipFor) fillTip(); if (openId) renderPanel(); } }, 1000);
