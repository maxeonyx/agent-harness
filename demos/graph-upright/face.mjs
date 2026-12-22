// The face at PORT drawing a saved GET /view, read-only, for capture.mjs
// and shots.mjs: its websockets are closed, every request but a GET is
// refused, and its own GET /view too, so the saved view is all it sees.
// Its clock stands at CLOCK (ms since the epoch), when the view was taken,
// so what follows from the time (a finished leaf's place, "ago") is drawn
// as it was then. A saved view holds every row and no fold's summary, so
// every project is drawn unfolded, `folded` or not: folded pictures need
// the rows of a link that folds (docs/fast-page.md, T12's Left). Needs playwright-core (PLAYWRIGHT, its index.mjs;
// default the newest under ~/.npm/_npx whose Chromium is installed).
import fs from "node:fs";

export async function playwright() {
  // With a session bus, Chromium reaches the keyring's daemon and leaves its
  // scope. Playwright itself keeps its passwords out of the keyring.
  process.env.DBUS_SESSION_BUS_ADDRESS = "disabled";
  if (process.env.PLAYWRIGHT) return import(process.env.PLAYWRIGHT);
  const npx = `${process.env.HOME}/.npm/_npx`, browsers = `${process.env.HOME}/.cache/ms-playwright`;
  const found = (fs.existsSync(npx) ? fs.readdirSync(npx) : []).map((d) => `${npx}/${d}/node_modules/playwright-core`).filter((pw) => {
    if (!fs.existsSync(`${pw}/browsers.json`)) return false;
    const shell = JSON.parse(fs.readFileSync(`${pw}/browsers.json`, "utf8")).browsers.find((b) => b.name === "chromium-headless-shell");
    return shell && fs.existsSync(`${browsers}/chromium_headless_shell-${shell.revision}`);
  });
  const version = (pw) => JSON.parse(fs.readFileSync(`${pw}/package.json`, "utf8")).version;
  const newest = found.sort((a, b) => version(b).localeCompare(version(a), undefined, { numeric: true }))[0];
  if (!newest) throw new Error(`no playwright-core under ${npx} with its Chromium in ${browsers}: set PLAYWRIGHT to one's index.mjs`);
  return import(`${newest}/index.mjs`);
}

// A page of the face, sized [width, height, pixel ratio, phone?], drawing
// the view in VIEW (its text) with the map's modules as M and the camera's
// as C on window. LAYOUT, if given, is served in place of layout.js.
export async function open(browser, { port, view, clock, size: [width, height, dpr, mobile] = [1920, 1080, 1, false], layout, hide = false }) {
  const ctx = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: dpr, isMobile: mobile, hasTouch: mobile, serviceWorkers: "block" });
  const page = await ctx.newPage();
  page.on("pageerror", (e) => console.error("page:", e.message));
  await page.clock.setFixedTime(clock);
  await page.routeWebSocket(/.*/, (ws) => ws.close());
  await page.route(/.*/, (r) => (r.request().method() === "GET" ? r.fallback() : r.abort()));
  await page.route(/\/view(\?|$)/, (r) => r.abort());
  if (layout) await page.route(/\/layout\.js$/, (r) => r.fulfill({ contentType: "text/javascript", body: layout }));
  await page.goto(`http://127.0.0.1:${port}/`, { waitUntil: "load" });
  // Everything but the map: the link's dot, the marks, the bars and tips.
  if (hide) await page.addStyleTag({ content: "#link, #marks, #gold, #bottom, #corner, #usage, #tip { display: none !important; }" });
  await page.waitForTimeout(2500);
  await page.evaluate(async ([v]) => {
    const base = [...document.scripts].find((s) => s.src.endsWith("/main.js")).src.replace(/main\.js$/, "");
    window.M = await import(base + "map.js"); window.C = await import(base + "camera.js");
    const w = JSON.parse(v);
    window.M.takeChange({ as_of: w.as_of, set: Object.entries(w.rows), gone: [] });
    await (await import(base + "draw.js")).refresh();
  }, [view]);
  return { ctx, page };
}
