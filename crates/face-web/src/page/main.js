import { $, fail } from "./base.js";
import { boot, tab } from "./tab.js";
import { forgetRows, takeChange } from "./map.js";
import "./camera.js";
import { refresh } from "./draw.js";
import "./hover.js";
import "./chrome.js";
import "./actions.js";
import { hashed, openId, openPending, route } from "./card.js";
import { settleLocal } from "./compose.js";
import "./newchat.js";
import "./hints.js";
import { drawnAfter, staged } from "./health.js";

// ─── The page, started ─────────────────────────────────────────────────────
// The replica the page's rows came from: one that replaces it, its storage
// restored, starts from no rows.
let source = null;
// Whether the link the page opened with has been gone to.
let followed = false;
// `arrived`: when the message that brought the change did (performance.now).
export async function viewArrived(arrived = performance.now()) {
  if (tab !== source) { forgetRows(); source = tab; }
  staged("taking the change", () => takeChange(tab.changed()));
  settleLocal();
  // Taking the rows and drawing the map from them are a task each: on an
  // open each is over 100 ms, which as one task holds back input and frames.
  await new Promise((ok) => setTimeout(ok));
  // The chat before the map: he came for it, and the map is laid out after it.
  if (!followed) { followed = true; if (!openId && hashed().task) route(); }
  await refresh();
  drawnAfter(arrived);
  openPending();
}
boot().catch((e) => { $("#link").className = "down"; $("#link").title = `this tab could not start: ${e}`; fail("starting this tab", e); });
