// ─── What the page keeps across opens ───────────────────────────────────────
// On this device, for a warm open to draw the map at once.
//
// The tab's rows (tab.js): each row the brain's bytes, by its key's JSON,
// and the time they are as of with the build that kept them, written in one
// transaction as rows change, at most every few seconds, so the store
// always holds one time's rows and hiding the page writes nothing. Every row but a card's detail,
// which is agent output. Rows from any build make what the tab says it
// holds as it links, since they are the brain's bytes; only the build that
// kept them draws them before the brain answers, so new scripts never read
// rows old ones held. Two tabs keep into one store, so it may hold rows of
// either's time: each says what it holds by digest as it links, and is
// sent every row that differs.
//
// The projects' layouts (map.js): each project's newest, under its build
// and the project's root, with the input it was laid from. Kept by the
// worker that laid it, at most every few seconds while it changes, so the
// page's thread never copies a layout to keep it, and read back by that build alone, since a layout from
// other layout code is never shown. As the map stops showing a project,
// its layout is dropped, and every other build's.
//
// Each call settles, failed or not: an open never waits on a store that does
// not answer, and the caller reports what failed. No page imports here, so
// the page's workers can use it too.
export const build = new URL(".", import.meta.url).pathname.split("/").at(-2);
const asked = (req) => new Promise((ok, no) => { req.onsuccess = () => ok(req.result); req.onerror = () => no(req.error); });
export const done = (tx) => new Promise((ok, no) => { tx.oncomplete = ok; tx.onerror = tx.onabort = () => no(tx.error); });
// The store `name`'s connection, opened on first use, and again on the use
// after it closed or failed to open. `stores` lays it out, over what the
// version it was at held.
export const connection = (name, stores, version = 1) => {
  let db = null;
  const opened = () => new Promise((ok, no) => {
    const open = indexedDB.open(name, version);
    open.onupgradeneeded = (e) => stores(open.result, e.oldVersion);
    // Another tab holds an older version open: this one keeps nothing.
    open.onblocked = () => no(new Error(`another tab holds an older ${name} open`));
    open.onsuccess = () => {
      // A newer build's tab is upgrading the store: let it.
      open.result.onversionchange = () => { open.result.close(); db = null; };
      open.result.onclose = () => { db = null; };
      ok(open.result);
    };
    open.onerror = () => no(open.error);
  });
  return () => (db ??= opened().catch((why) => { db = null; throw why; }));
};
// `rows`: each row's bytes (a Uint8Array) by its key's JSON; `at`: `{ as_of, build }`.
const rows = connection("harness-rows", (d) => { d.createObjectStore("rows"); d.createObjectStore("at"); });
const layouts = connection("harness-layouts", (d) => d.createObjectStore("laid", { keyPath: ["build", "id"] }));

// The rows kept: `{ as_of, keys, rows, ours }`, `keys[i]` the JSON of
// `rows[i]`'s key, `ours` when this build kept them; or null.
export async function keptRows() {
  const tx = (await rows()).transaction(["rows", "at"]);
  const [at, keys, values] = await Promise.all([
    asked(tx.objectStore("at").get("at")), asked(tx.objectStore("rows").getAllKeys()), asked(tx.objectStore("rows").getAll()),
  ]);
  return at ? { as_of: at.as_of, keys, rows: values, ours: at.build === build } : null;
}

// The page's rows kept by its last open, asked for before the rest of its
// modules run, which takes a phone most of a second; a worker needs none.
export const rowsAtOpen = globalThis.document ? keptRows() : Promise.resolve(null);
rowsAtOpen.catch(() => {}); // its reader (tab.js `boot`) says why

// Keep what changed (`ToKeep` in harness-face-tab): `set` as `[key, row]`
// strings, `gone` keys; with `fresh`, in place of everything kept.
export async function keepRows({ as_of, fresh, set, gone }) {
  const tx = (await rows()).transaction(["rows", "at"], "readwrite");
  const store = tx.objectStore("rows"), at = tx.objectStore("at");
  if (fresh) store.clear();
  for (const k of gone) store.delete(k);
  for (const [k, row] of set) store.put(row, k);
  at.put({ as_of, build }, "at");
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
