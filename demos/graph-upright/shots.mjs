// node shots.mjs VIEW NOW WITH OUT AREA... [--at top|bottom|CHAT] [--port PORT]
// One picture per AREA (the start of its name) and size, from a saved GET
// /view (VIEW): on the left labelled Now, laid out by NOW (a copy of
// layout.js), and on the right labelled With change, laid out by WITH, in
// place of the one the face serves. Both halves are at one scale, which
// fits the wider of the two layouts, and each is centred on its own area,
// since the areas beside it move with their widths. Without --at, the
// whole area fits; with it, for an area too tall to read whole, at most
// life size and as wide as fits, at its top (the start of its history),
// its bottom (the present), or round the chat named CHAT (the start of
// its name). On a desktop (1920x1080) and a phone (390x844, twice the
// pixels): OUT-<area>[-<at>]-desktop.png and -phone.png. Read-only, as
// capture.mjs: the face at PORT (default 4320) draws them, its websockets
// closed and every request but a GET refused. Needs ImageMagick's magick.
import fs from "node:fs";
import { execFileSync } from "node:child_process";

const args = process.argv.slice(2), at = args.indexOf("--port");
const PORT = at < 0 ? "4320" : args.splice(at, 2)[1];
const on = args.indexOf("--at"), AT = on < 0 ? null : args.splice(on, 2)[1];
const [VIEW, NOW, WITH, OUT, ...AREAS] = args;
const pw = process.env.PLAYWRIGHT ?? `${process.env.HOME}/jturn/tests/node_modules/playwright-core/index.mjs`;
const { chromium } = await import(pw);
const view = fs.readFileSync(VIEW, "utf8");
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
const b = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
try {
  for (const [size, w, h, dpr, mobile] of [["desktop", 1920, 1080, 1, false], ["phone", 390, 844, 2, true]]) {
    const pages = [];
    for (const file of [NOW, WITH]) {
      const ctx = await b.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: dpr, isMobile: mobile, hasTouch: mobile, serviceWorkers: "block" });
      const page = await ctx.newPage();
      page.on("pageerror", (e) => console.error("page:", e.message));
      await page.routeWebSocket(/.*/, (ws) => ws.close());
      await page.route(/.*/, (r) => (r.request().method() === "GET" ? r.fallback() : r.abort()));
      await page.route(/\/view(\?|$)/, (r) => r.abort());
      const layout = fs.readFileSync(file, "utf8");
      await page.route(/\/layout\.js$/, (r) => r.fulfill({ contentType: "text/javascript", body: layout }));
      await page.goto(`http://127.0.0.1:${PORT}/`, { waitUntil: "load" });
      await page.addStyleTag({ content: "#link, #marks, #gold, #bottom, #corner, #usage, #tip { display: none !important; }" });
      await page.waitForTimeout(2500);
      await page.evaluate(async (v) => {
        const base = performance.getEntriesByType("resource").map((e) => e.name).find((n) => n.endsWith("/draw.js")).replace(/draw\.js$/, "");
        window.M = await import(base + "map.js"); window.C = await import(base + "camera.js");
        const w = JSON.parse(v);
        window.M.takeChange({ as_of: w.as_of, set: Object.entries(w.rows), gone: [] });
        await (await import(base + "draw.js")).refresh();
        await new Promise((r) => setTimeout(r, 8000));
      }, view);
      pages.push({ ctx, page });
    }
    for (const area of AREAS) {
      // Each layout's box round the area: x0, x1, y0, y1.
      // Each layout's box round the area, and round the chat AT names: f0, f1.
      const boxes = await Promise.all(pages.map(({ page }) => page.evaluate(({ area, at }) => {
        const c = window.M.graph.comps.find((c) => !c.folded && window.M.shortName(c.root).startsWith(area));
        if (!c) return null;
        let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity, f0 = Infinity, f1 = -Infinity;
        for (const n of c.nodes) {
          const p = window.M.positions.get(n.id);
          if (!p) continue;
          x0 = Math.min(x0, p.x); x1 = Math.max(x1, p.x + p.w); y0 = Math.min(y0, p.y); y1 = Math.max(y1, p.y + p.h);
          if (at && n.t && window.M.shortName(n.t).startsWith(at)) { f0 = Math.min(f0, p.y); f1 = Math.max(f1, p.y + p.h); }
        }
        return { x0, x1, y0, y1, f0, f1 };
      }, { area, at: AT })));
      if (boxes.includes(null)) { console.error(`no unfolded area named ${area}…`); continue; }
      const wide = Math.max(...boxes.map((x) => x.x1 - x.x0)), tall = Math.max(...boxes.map((x) => x.y1 - x.y0));
      if (AT && !["top", "bottom"].includes(AT) && boxes.some((x) => x.f0 === Infinity)) { console.error(`no chat named ${AT}… in ${area}`); continue; }
      const k = AT ? Math.min(1, w / (wide + 60)) : Math.min(w / (wide + 160), h / (tall + 120));
      const halves = [], name = `${OUT}-${slug(area)}${AT ? "-" + slug(AT) : ""}`;
      for (const [i, { page }] of pages.entries()) {
        const { x0, x1, y0, y1, f0, f1 } = boxes[i];
        const y = !AT ? h / 2 - ((y0 + y1) / 2) * k : AT === "top" ? 40 - y0 * k : AT === "bottom" ? h - 40 - y1 * k : h / 2 - ((f0 + f1) / 2) * k;
        await page.evaluate(async (to) => {
          window.C.setFramed(false);
          await window.C.glide(to, { T: 0 });
          await new Promise((r) => setTimeout(r, 2500));
        }, { k, x: w / 2 - ((x0 + x1) / 2) * k, y });
        const half = `${name}-${size}.half${i}.ignore.png`;
        await page.screenshot({ path: half, timeout: 600000 });
        halves.push(half);
      }
      const out = `${name}-${size}.png`, pt = size === "phone" ? 40 : 28;
      const label = (half, text, ...more) => ["(", half, "-gravity", "north", "-background", "white", "-splice", `0x${pt * 2}`, "-pointsize", `${pt}`, "-annotate", "+0+10", text, ...more, ")"];
      // A grey bar down the right half's left edge parts the two.
      execFileSync("magick", [...label(halves[0], "Now"), ...label(halves[1], "With change", "-gravity", "west", "-background", "#888", "-splice", "8x0"), "+append", out]);
      for (const half of halves) fs.rmSync(half);
      console.log("wrote", out, "at scale", k.toFixed(3));
    }
    for (const { ctx } of pages) await ctx.close();
  }
} finally {
  await b.close();
}
