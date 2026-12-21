import { mount } from "svelte";
import { $, fail, icon } from "./base.js";
import { byId, holdOf, view } from "./map.js";
import { fit, setNewPoint } from "./camera.js";
import { go, NEW } from "./card.js";
import { startFind } from "./newchat.js";
import { shown } from "./shown.svelte.js";
import Builds from "./Builds.svelte";
import { can } from "./tab.js";
import Usage from "./Usage.svelte";

// ─── Telling Max when he is not looking ───────────────────────────────────
// When something newly waits on him and this tab is not in front, the
// system says so, through the page's service worker (`sw.js`): a phone's
// browser shows a notification from nowhere else. A click brings the tab
// forward with that chat open. The browser asks his permission at his first
// touch of the page.
let notified = null;
const worker = navigator.serviceWorker?.register("/page/sw.js").catch((e) => fail("registering the service worker that shows notifications", e));
navigator.serviceWorker?.addEventListener("message", (e) => { if (byId[e.data?.open]) go(e.data.open); });
navigator.serviceWorker?.startMessages();
addEventListener("pointerdown", () => { if (window.Notification?.permission === "default") Notification.requestPermission(); }, { once: true });
export async function notify(queue) {
  const before = notified;
  notified = new Set(queue.map((q) => q.task));
  if (!before || !document.hidden || window.Notification?.permission !== "granted") return;
  const reg = await worker;
  for (const q of queue) {
    const t = byId[q.task];
    if (before.has(q.task) || !t || !reg) continue;
    reg.showNotification(t.name, { body: "Your turn", tag: t.id, data: t.id }).catch((e) => fail(`notifying that ${t.name} waits on Max`, e));
  }
}

// ─── The corner ────────────────────────────────────────────────────────────
// The plan's usage and signing in (`Usage.svelte`), then which build runs
// (`Builds.svelte`).
const corner = $("#corner");
mount(Usage, { target: corner });
mount(Builds, { target: corner });
// What the corner shows, set each time the page draws (`render`, draw.js):
// the hold is read here, in that drawing, so the clock wakes it when the
// limit lifts.
export function renderCorner() {
  const hold = holdOf(view.usage);
  shown.usage = view.usage;
  shown.brain = view.brain;
  shown.holdKind = hold?.kind ?? null;
  shown.holdUntil = hold?.until ?? null;
  shown.source = view.source ?? null;
  shown.relaunch = view.relaunch ?? null;
  shown.superseded = view.superseded ?? null;
  shown.checking = can.checking;
}
const findButton = icon("find", "", "Find a chat (Ctrl+K or /)");
const fitButton = icon("fit", "", "Fit the map (F)"), newButton = icon("plus", "", "New chat (or double-click the map)");
newButton.id = "new";
fitButton.onclick = () => fit(true);
findButton.onclick = startFind;
newButton.onclick = () => { setNewPoint(null); go(NEW); };
$("#bottom").append(findButton, fitButton, newButton);

