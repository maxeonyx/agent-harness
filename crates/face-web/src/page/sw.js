// The page's service worker: what the page reads goes through it, so that a
// connection that hangs is asked again on another, and it hears the clicks on
// the page's notifications (`chrome.js`). It stores nothing.
//
// **A read that gets no answer is asked again beside the first**, after 3 s,
// and once more after 6 s; the first to answer is the page's. One that fails
// is asked again at once. While others are being answered the network is only
// slow, and asking again would take of what it has: it waits until none has
// been for that long, or for four times as long in all, since the page may
// read on a beat. A connection can be taken and never answered (WSL's
// from Windows, a phone between networks), and the browser waits half a
// minute on it, a reload of the page on the same one. No read is given up, so
// a slow answer still comes, and a slow brain is asked for each at most three
// times.
//
// It covers what only reads: the page itself, its files, and whatever its
// scripts and pictures GET. It is in place from the first visit on. Sockets
// don't pass through it, and have deadlines of their own (`dial`, tab.js).
const LATE = [3000, 6000], LATER = Symbol("not answered in time");
let heard = -Infinity; // when a read was last answered

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));
self.addEventListener("fetch", (e) => {
  const { method, mode, destination, url } = e.request, { origin, pathname } = new URL(url), opens = mode === "navigate";
  // Of what opens, only the page in a tab: another address may be a login's,
  // good for one visit, and the face refuses a frame of another site's.
  if (method !== "GET" || origin !== location.origin || (opens && !(pathname === "/" && destination === "document"))) return;
  // The page's own request, whoever's link opened it; a login's redirect is
  // the browser's to follow.
  e.respondWith(answered(opens ? new Request(url, { redirect: "manual" }) : e.request));
});
async function answered(request) {
  // Past the browser's cache, where the second would wait for the first.
  const tries = [fetch(request)], again = new Request(request, { cache: "no-store" });
  for (const ms of LATE) {
    // Until one answers, all have failed, or the time is up.
    let got, waits = 0;
    do got = await Promise.race([Promise.any(tries).catch(() => null), new Promise((late) => setTimeout(late, ms, LATER))]);
    while (got === LATER && performance.now() - heard < ms && ++waits < 4);
    if (got && got !== LATER) { heard = performance.now(); return got; }
    tries.push(fetch(again));
  }
  return Promise.any(tries).catch(() => tries[0]);
}

self.addEventListener("notificationclick", (e) => {
  e.notification.close();
  const id = e.notification.data;
  e.waitUntil((async () => {
    const tabs = await self.clients.matchAll({ type: "window", includeUncontrolled: true });
    // Not a file of its that he opened in a tab: only the page opens chats.
    const pages = tabs.filter((c) => new URL(c.url).pathname === "/"), tab = pages.find((c) => c.focused) || pages[0];
    if (e.action === "later") return tab?.postMessage({ later: id });
    if (!tab) return self.clients.openWindow(`/#${id}`);
    await tab.focus();
    tab.postMessage({ open: id });
  })());
});
