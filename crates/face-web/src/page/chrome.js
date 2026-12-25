import { mount } from "svelte";
import { $, fail, icon, parse } from "./base.js";
import { holdOf, view } from "./map.js";
import { fit, setNewPoint } from "./camera.js";
import { go, NEW } from "./card.js";
import { startFind } from "./newchat.js";
import { shown } from "./shown.svelte.js";
import Builds from "./Builds.svelte";
import { can } from "./tab.js";
import { now } from "./clock.js";
import Usage from "./Usage.svelte";

// ─── Telling Max when he is not looking ───────────────────────────────────
// When something newly waits on him and this tab is not in front, the
// system says so, through the page's service worker (`sw.js`): a phone's
// browser shows a notification from nowhere else. A click brings the tab
// forward with that chat open. One goes once its chat no longer waits on him,
// wherever he answered it. The browser asks his permission at his first touch
// of the page. Those he has been told of outlast a reload, which a deploy
// makes: what comes to wait on him meanwhile is told after it.
let notified = parse(sessionStorage.getItem("notified"));
const worker = navigator.serviceWorker?.register("/page/sw.js", { scope: "/" }).catch((e) => fail("registering the service worker, so a request that hangs is not asked again and nothing notifies", e));
navigator.serviceWorker?.addEventListener("message", (e) => { if (e.data?.open) go(e.data.open); });
navigator.serviceWorker?.startMessages();
addEventListener("pointerdown", () => { if (window.Notification?.permission === "default") Notification.requestPermission(); }, { once: true });
export async function notify(queue) {
  const before = notified, tasks = queue.map((q) => q.task);
  if (before?.join() === tasks.join()) return;
  notified = tasks;
  sessionStorage.setItem("notified", JSON.stringify(tasks));
  if (!before || window.Notification?.permission !== "granted") return;
  const reg = await worker;
  if (reg && before.some((id) => !notified.includes(id))) for (const n of await reg.getNotifications()) if (!notified.includes(n.tag)) n.close();
  if (!document.hidden) return;
  for (const q of queue) {
    if (before.includes(q.task) || !reg) continue;
    reg.showNotification(q.name, { body: "Your turn", tag: q.task, data: q.task }).catch((e) => fail(`notifying that ${q.name} waits on Max`, e));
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
  // Only of a request sent again since: one he stopped or paused keeps the
  // refusal it ended on, though the login may work again.
  shown.refused = view.tasks.some((t) => t.failures && t.trouble?.text?.startsWith("login: 401:") && t.trouble.retry > now() - 60_000);
  shown.source = view.source ?? null;
  shown.superseded = view.superseded ?? null;
  shown.faults = view.faults ?? null;
  shown.checking = can.checking;
}
const findButton = icon("find", "", "What waits for you, or find a chat (Ctrl+K or /)");
const fitButton = icon("fit", "", "Back to the latest chat (F)"), newButton = icon("plus", "", "New chat (or double-click the map)");
newButton.id = "new";
fitButton.onclick = () => fit(true);
findButton.onclick = startFind;
newButton.onclick = () => { setNewPoint(null); go(NEW); };
$("#bottom").append(findButton, fitButton, newButton);

