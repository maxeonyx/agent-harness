// ─── What the page keeps across opens ───────────────────────────────────────
// On this device, for a warm open to draw the map at once: the tab's rows
// (tab.js) and the layouts laid from them (map.js), each the newest kept
// under its name. Each is kept with the build that wrote it and read only by
// that build, so a layout from older layout code is never shown and the wasm
// never reads rows an older build wrote. Kept when the page is hidden, never
// while Max looks at it. A store that fails (no IndexedDB, a full disk) keeps
// nothing, and the page opens as if nothing were kept.
const build = new URL(".", import.meta.url).pathname.split("/").at(-2);
const db = new Promise((ok, no) => {
  const open = indexedDB.open("harness-kept", 1);
  open.onupgradeneeded = () => open.result.createObjectStore("kept", { keyPath: "name" });
  open.onsuccess = () => ok(open.result);
  open.onerror = () => no(open.error);
});
const asked = (req) => new Promise((ok, no) => { req.onsuccess = () => ok(req.result); req.onerror = () => no(req.error); });

// What this build kept, by name, read once as the page opens.
export const kept = db.then((d) => asked(d.transaction("kept").objectStore("kept").getAll()))
  .then((all) => new Map(all.filter((k) => k.build === build).map((k) => [k.name, k.value])))
  .catch((e) => { console.warn(`reading what this device kept from its last open, so this open starts from nothing: ${e}`); return new Map(); });

export async function keep(name, value) {
  try {
    const tx = (await db).transaction("kept", "readwrite");
    tx.objectStore("kept").put({ name, build, value });
    await new Promise((ok, no) => { tx.oncomplete = ok; tx.onerror = tx.onabort = () => no(tx.error); });
  } catch (e) {
    console.warn(`keeping ${name} for the next open: ${e}`);
  }
}
