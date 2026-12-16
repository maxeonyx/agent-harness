// ─── What the page keeps across opens ───────────────────────────────────────
// On this device, for a warm open to draw the map at once.
//
// The tab's rows (tab.js): the one string of the brain's bytes the wasm
// wrote, the newest only, with the build that kept them. Rows from any build
// make what the tab says it holds as it links, since they are the brain's
// bytes; only the build that kept them draws them before the brain answers,
// so new scripts never read rows old ones held. Kept when the page is
// hidden, never while Max looks at it, by a worker (kept-worker.js) the
// bytes are handed to, so the page's thread does not copy them again.
//
// The projects' layouts (map.js): each project's newest, under its build
// and the project's root, with the input it was laid from. Kept as it is
// laid, by the worker that laid it, so the page's thread never copies a
// layout to keep it, and read back by that build alone, since a layout from
// other layout code is never shown. As the page is hidden, the layouts of
// projects it no longer shows are dropped, and every other build's.
//
// Each call settles, failed or not: an open never waits on a store that does
// not answer, and the caller reports what failed. No page imports here, so
// the layout workers can use it too.
export const build = new URL(".", import.meta.url).pathname.split("/").at(-2);
const asked = (req) => new Promise((ok, no) => { req.onsuccess = () => ok(req.result); req.onerror = () => no(req.error); });
const done = (tx) => new Promise((ok, no) => { tx.oncomplete = ok; tx.onerror = tx.onabort = () => no(tx.error); });
// The store `name`'s connection, opened on first use, and again on the use
// after it closed or failed to open.
const connection = (name, store, key) => {
  let db = null;
  const opened = () => new Promise((ok, no) => {
    const open = indexedDB.open(name, 1);
    open.onupgradeneeded = () => open.result.createObjectStore(store, { keyPath: key });
    // Another tab holds an older version open: this one keeps nothing.
    open.onblocked = () => no(new Error(`another tab holds an older ${name} open`));
    open.onsuccess = () => {
      // A newer build's tab is upgrading the store: let it.
      open.result.onversionchange = () => { open.result.close(); db = null; };
      ok(open.result);
    };
    open.onerror = () => no(open.error);
  });
  return () => (db ??= opened().catch((why) => { db = null; throw why; }));
};
// Opened by the rows' worker as it starts, so a tab hidden and closed at
// once has only the rows' write left to land.
export const rows = connection("harness-kept", "kept", "name");
const layouts = connection("harness-layouts", "laid", ["build", "id"]);

// The rows kept: `{ bytes, ours }`, `ours` when this build kept them, or null.
export const keptRows = () => rows().then((d) => asked(d.transaction("kept").objectStore("kept").get("rows")))
  .then((k) => (k ? { bytes: k.value, ours: k.build === build } : null));

// Keep `bytes` as the rows, and nothing else: the store holds the newest.
export async function keepRows(bytes) {
  const tx = (await rows()).transaction("kept", "readwrite");
  const store = tx.objectStore("kept");
  store.clear();
  store.put({ name: "rows", build, value: bytes });
  tx.commit();
  await done(tx);
}

// This build's layouts.
const ours = IDBKeyRange.bound([build], [build, []]);

// This build's layouts kept: `[sig, layout]` each.
export const keptLayouts = () => layouts().then((d) => asked(d.transaction("laid").objectStore("laid").getAll(ours)))
  .then((all) => all.map((k) => [k.sig, k.layout]));

// Keep `layout`, laid from `sig`, as the project `id`'s.
export async function keepLayout(id, sig, layout) {
  const tx = (await layouts()).transaction("laid", "readwrite");
  tx.objectStore("laid").put({ build, id, sig, layout });
  await done(tx);
}

// Drop every layout kept but this build's of the projects `ids`.
export async function keepOnlyLayouts(ids) {
  const tx = (await layouts()).transaction("laid", "readwrite");
  const store = tx.objectStore("laid");
  store.delete(IDBKeyRange.upperBound([build], true));
  store.delete(IDBKeyRange.lowerBound([build, []], true));
  for (const [, id] of await asked(store.getAllKeys(ours))) if (!ids.has(id)) store.delete([build, id]);
  await done(tx);
}
