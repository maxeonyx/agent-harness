// Helpers the box demos define in the page after each load (box-page.sh,
// box-tabs.sh): `d.rows()`, `d.said(text)`, `d.until(f, what)`, ...
window.d = {
  mod: (n) => import(document.querySelector("script[type=module]").src.replace(/[^/]*$/, n)),
  // The rows the tab has, or none before the first view arrives.
  view: async () => (await d.mod("map.js")).view ?? { box: { stretches: [] }, roles: [] },
  tab: async () => (await d.mod("tab.js")).tab,
  field: () => document.querySelector("#box textarea"),
  set(text) { const f = d.field(); f.value = text; f.dispatchEvent(new Event("input")); },
  // Each row as he reads it: his words, then where they go.
  rows: () => [...document.querySelectorAll("#box .rows .row")].map((r) => {
    const to = r.querySelector("select")?.selectedOptions[0]?.text ?? r.querySelector(".to")?.innerText;
    return (r.querySelector(".words")?.innerText ?? "").replace(/\s+/g, " ").trim() + " -> " + (to ?? r.innerText);
  }),
  // Each piece of the brain shows on one row.
  async once() {
    const texts = d.rows();
    const pieces = (await d.view()).box.stretches.flatMap((s) => s.pieces.map((p) => p.text.replace(/\s+/g, " ")));
    const twice = pieces.filter((p) => texts.filter((r) => r.startsWith(p + " -> ")).length > 1);
    return d.check(twice.length === 0, "each piece shows on one row, twice: " + JSON.stringify(twice));
  },
  // Every button in the box draws its icon.
  drawn() {
    const bare = [...document.querySelectorAll("#box button.icon")].filter((b) => !b.querySelector("svg path, svg circle, svg rect"));
    return d.check(bare.length === 0, "every button in the box draws its icon, bare: " + bare.map((b) => b.title));
  },
  // The colour a token of the harness comes to, as a computed colour.
  token(name) { const p = document.createElement("i"); p.style.color = `var(${name})`; document.body.append(p); const c = getComputedStyle(p).color; p.remove(); return c; },
  fail(what) { throw new Error("FAILED: " + what + "; the rows: " + JSON.stringify(d.rows())); },
  check(ok, what) { if (!ok) d.fail(what); return "ok: " + what; },
  async until(f, what, ms = 90000) {
    const end = Date.now() + ms;
    while (!(await f())) { if (Date.now() > end) d.fail("waited for: " + what); await new Promise((r) => setTimeout(r, 200)); }
    return "ok: " + what;
  },
  // The tab store commits as before, and reports it MS later.
  slow(ms) {
    const was = d.was ??= Object.getOwnPropertyDescriptor(IDBTransaction.prototype, "oncomplete");
    Object.defineProperty(IDBTransaction.prototype, "oncomplete", !ms ? was : {
      configurable: true, get() { return was.get.call(this); },
      set(f) { was.set.call(this, (e) => setTimeout(() => f(e), ms)); },
    });
    return ms ? `the tab store reports each write ${ms} ms late` : "the tab store reports writes at once";
  },
  // Its records stating the piece `cut` sent.
  async sends(cut) {
    const t = await d.tab();
    return t.records().filter((r) => r.what.Said?.facts?.some((f) => f.Sent?.cut === cut)).map((r) => Number(r.at.split(".")[1]));
  },
  // The stretches the brain holds with these words.
  async said(text) { return (await d.view()).box.stretches.filter((s) => s.text === text).length; },
}; "helpers ready"
