// node capture.mjs VIEW OUT [PORT]
// Each unfolded area's nodes, as the map hands them to `layOut`, from a
// saved GET /view (VIEW), written to OUT as [{ name, ns }]. The nodes'
// sizes come from text measured in a browser, so this opens the face at
// PORT (default 4320, the home brain) in a headless Chromium, read-only:
// its websockets are closed, every request but a GET is refused, and its
// own GET /view too, so the saved one is all it sees. Needs playwright-core
// (PLAYWRIGHT, default the one in ~/jturn/tests) and its Chromium.
import fs from "node:fs";

const [VIEW, OUT, PORT = "4320"] = process.argv.slice(2);
const pw = process.env.PLAYWRIGHT ?? `${process.env.HOME}/jturn/tests/node_modules/playwright-core/index.mjs`;
const { chromium } = await import(pw);
const view = fs.readFileSync(VIEW, "utf8");
const b = await chromium.launch();
try {
  const ctx = await b.newContext({ viewport: { width: 1920, height: 1080 }, ignoreHTTPSErrors: true, serviceWorkers: "block" });
  const page = await ctx.newPage();
  page.on("pageerror", (e) => console.error("page:", e.message));
  await page.routeWebSocket(/.*/, (ws) => ws.close());
  await page.route(/.*/, (r) => (r.request().method() === "GET" ? r.fallback() : r.abort()));
  await page.route(/\/view(\?|$)/, (r) => r.abort());
  await page.goto(`https://localhost:${PORT}/`, { waitUntil: "load" });
  await page.waitForTimeout(2500);
  const areas = await page.evaluate(async (v) => {
    const base = performance.getEntriesByType("resource").map((e) => e.name).find((n) => n.endsWith("/map.js")).replace(/map\.js$/, "");
    const M = await import(base + "map.js");
    const w = JSON.parse(v);
    M.takeChange({ as_of: w.as_of, set: Object.entries(w.rows), gone: [] });
    await (await import(base + "draw.js")).refresh();
    return M.graph.comps.filter((c) => !c.folded).map((c) => ({ name: M.shortName(c.root), ns: M.nodesOf(c) }));
  }, view);
  fs.writeFileSync(OUT, JSON.stringify(areas));
  console.log(`${areas.length} areas, ${areas.reduce((s, a) => s + a.ns.length, 0)} nodes -> ${OUT}`);
} finally {
  await b.close();
}
