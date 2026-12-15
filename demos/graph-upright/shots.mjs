// node shots.mjs VIEW LAYOUT OUT AREA... [--top] [--port PORT]
// Pictures of each AREA (the start of its name) from a saved GET /view
// (VIEW), laid out by LAYOUT (a copy of layout.js) in place of the one the
// face serves, framed to fit, on a desktop (1920x1080) and a phone
// (390x844, twice the pixels): OUT-<area>-desktop.png and -phone.png. With
// --top, at most life size and as wide as fits, from the area's top: the
// start of its history, for an area too tall to read whole. Read-
// only, as capture.mjs: the face at PORT (default 4320) draws them, its
// websockets closed and every request but a GET refused.
import fs from "node:fs";

const args = process.argv.slice(2), at = args.indexOf("--port");
const PORT = at < 0 ? "4320" : args.splice(at, 2)[1];
const top = args.includes("--top") && !!args.splice(args.indexOf("--top"), 1);
const [VIEW, LAYOUT, OUT, ...AREAS] = args;
const pw = process.env.PLAYWRIGHT ?? `${process.env.HOME}/jturn/tests/node_modules/playwright-core/index.mjs`;
const { chromium } = await import(pw);
const view = fs.readFileSync(VIEW, "utf8"), layout = fs.readFileSync(LAYOUT, "utf8");
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
const b = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
try {
  for (const [size, w, h, dpr, mobile] of [["desktop", 1920, 1080, 1, false], ["phone", 390, 844, 2, true]]) {
    const ctx = await b.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: dpr, isMobile: mobile, hasTouch: mobile, ignoreHTTPSErrors: true, serviceWorkers: "block" });
    const page = await ctx.newPage();
    page.on("pageerror", (e) => console.error("page:", e.message));
    await page.routeWebSocket(/.*/, (ws) => ws.close());
    await page.route(/.*/, (r) => (r.request().method() === "GET" ? r.fallback() : r.abort()));
    await page.route(/\/view(\?|$)/, (r) => r.abort());
    await page.route(/\/layout\.js$/, (r) => r.fulfill({ contentType: "text/javascript", body: layout }));
    await page.goto(`https://localhost:${PORT}/`, { waitUntil: "load" });
    await page.addStyleTag({ content: "#link, #marks, #gold, #bottom, #corner, #usage, #tip { display: none !important; }" });
    await page.waitForTimeout(2500);
    await page.evaluate(async (v) => {
      const base = performance.getEntriesByType("resource").map((e) => e.name).find((n) => n.endsWith("/draw.js")).replace(/draw\.js$/, "");
      window.M = await import(base + "map.js"); window.C = await import(base + "camera.js");
      M.takeView(JSON.parse(v));
      await (await import(base + "draw.js")).refresh();
      await new Promise((r) => setTimeout(r, 8000));
    }, view);
    for (const area of AREAS) {
      const found = await page.evaluate(async ({ area, top }) => {
        const c = M.graph.comps.find((c) => !c.folded && M.shortName(c.root).startsWith(area));
        if (!c) return false;
        let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
        for (const n of c.nodes) { const p = M.positions.get(n.id); if (p) { x0 = Math.min(x0, p.x); x1 = Math.max(x1, p.x + p.w); y0 = Math.min(y0, p.y); y1 = Math.max(y1, p.y + p.h); } }
        const k = top ? Math.min(1, innerWidth / (x1 - x0 + 60)) : Math.min(innerWidth / (x1 - x0 + 160), innerHeight / (y1 - y0 + 120));
        C.setFramed(false);
        await C.glide({ k, x: innerWidth / 2 - ((x0 + x1) / 2) * k, y: top ? 40 - y0 * k : innerHeight / 2 - ((y0 + y1) / 2) * k }, { T: 0 });
        await new Promise((r) => setTimeout(r, 2500));
        return true;
      }, { area, top });
      if (!found) { console.error(`no unfolded area named ${area}…`); continue; }
      const file = `${OUT}-${slug(area)}-${size}.png`;
      await page.screenshot({ path: file, timeout: 180000 });
      console.log("wrote", file);
    }
    await ctx.close();
  }
} finally {
  await b.close();
}
