// ─── The link's liveness ─────────────────────────────────────────────────────
// Whether this tab's link to the brain is alive, and when data crosses it.
// The brain ships a keepalive when its side has been quiet for 4 s (face-web's
// KEEPALIVE), so a link that has brought nothing for longer than two of them
// is taken for dead. Subscribe with `liveness.addEventListener`:
//   "pulse": data was sent or received, at most once per PULSE_MS;
//   "alive": `alive` changed.
// Shown as "behind" while a statement of what the tab shows waits unanswered,
// and as unable to save while the brain can't store what the tab said.
import { now, waker } from "./clock.js";
import { count } from "./health.js";

export const liveness = new EventTarget();
export let alive = false;

const KEEPALIVE_MS = 4000, PULSE_MS = 300;
let pulsed = 0;

function setAlive(on) {
  if (on === alive) return;
  alive = on;
  const link = document.getElementById("link");
  link.classList.toggle("down", !alive);
  link.title = alive ? "live" : "reconnecting";
  liveness.dispatchEvent(new Event("alive"));
}
function pulse() {
  const t = now();
  if (t - pulsed < PULSE_MS) return;
  pulsed = t;
  liveness.dispatchEvent(new Event("pulse"));
}

// The tab's link calls these.
// The link is taken for dead at its deadline, moved on by each message, so
// the clock wakes for it only once one is missed.
export function received() { const heard = now(); setAlive(true); pulse(); deadline.set(heard + DEAD_MS); }
export function sent() { pulse(); }
export function dropped() { setAlive(false); deadline.set(Infinity); }
// The view is behind: the brain has not answered what the tab said it shows.
export function behind(on) { document.getElementById("link").classList.toggle("behind", on); }
// What this tab said waits, since the brain can't store it.
export function unstored(on) { document.getElementById("link").classList.toggle("unstored", on); }

const DEAD_MS = 2 * KEEPALIVE_MS + 1000;
const deadline = waker(() => { count("link quiet past its deadline"); setAlive(false); });
