// ─── The page's clock ──────────────────────────────────────────────────────
// The one reader of the device's clock on the page's thread, and the one
// timer for everything that changes with time alone (docs/fast-page.md, the
// model's Time). Rows say when what they show flips (a limit lifting, a
// fold falling due), and a label says when its text next changes; the clock
// wakes once, at the earliest of those instants anything shown is waiting
// on, and never while the page is hidden: what fell due then is drawn as it
// is shown again. Nothing polls.
//
//   now()                      the time, in ms since the epoch
//   const w = waker(run);      something that runs again at an instant:
//   w.set(at);                 at `at` (Infinity: never)
//   drawing(w, draw);          `draw()`, then `w` set for the earliest
//                              instant what it read flips at
//   past(at); flips(at);       read in a drawing: whether `at` has passed,
//                              and that what it drew changes at `at`
//
// The time is the device's. The model keeps the brain's (the face stamping
// its clock on each link frame); that is a change to the link, and once it
// is made, `offset` is where the stamp goes. Animation reads its own frame
// times (`performance.now`): those say how far a glide has got, not what
// time it is.
let offset = 0;
export const now = () => Date.now() + offset;

const wakers = new Set();
let timer = 0, timerAt = Infinity, noted = null;
export function waker(run) {
  const w = { at: Infinity, run, set(at) { if (at !== w.at) { w.at = at; arm(); } } };
  wakers.add(w);
  return w;
}
export function drawing(w, draw) {
  const outer = noted;
  noted = { at: Infinity };
  try {
    return draw();
  } finally {
    const at = noted.at;
    noted = outer;
    w.set(at);
  }
}
export function flips(at) { if (noted !== null && at < noted.at && at > now()) noted.at = at; }
export function past(at) { flips(at); return at <= now(); }

// One timer, for the earliest instant: a timer can fire early, so each
// waker runs only once its instant has passed.
function arm() {
  let at = Infinity;
  for (const w of wakers) if (w.at < at) at = w.at;
  if (at === timerAt) return;
  clearTimeout(timer);
  timerAt = at;
  if (at < Infinity && !document.hidden) timer = setTimeout(fire, Math.min(Math.max(0, at - now()), 2 ** 31 - 1));
}
function fire() {
  timerAt = Infinity;
  const t = now();
  for (const w of wakers) if (w.at <= t) { w.at = Infinity; w.run(); }
  arm();
}
document.addEventListener("visibilitychange", () => {
  clearTimeout(timer);
  timerAt = Infinity;
  if (!document.hidden) fire();
});
