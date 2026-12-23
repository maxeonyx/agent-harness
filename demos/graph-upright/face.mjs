// The face at PORT drawing a saved GET /view, read-only, for capture.mjs
// and shots.mjs: its websockets are closed, every request but a GET is
// refused, and its own GET /view too, so the saved view is all it sees.
// Its clock stands at CLOCK (ms since the epoch), when the view was taken,
// so what follows from the time (a finished leaf's place, "ago") is drawn
// as it was then. A saved view holds every row and no fold's summary, so
// every project is drawn unfolded, `folded` or not: folded pictures need
// the rows of a link that folds (docs/fast-page.md, T12's Left).
import fs from "node:fs";

// A page of the face, sized [width, height, pixel ratio, phone?], drawing
// the view in VIEW (its text) with the map's modules as M and the camera's
// as C on window, in a tab of `browser` (dev/chromium.mjs). LAYOUT, if given,
// is served in place of layout.js. It gives `evaluate(f, arg)`, what `f(arg)`
// comes to in the page, `shot(file)` and `close`.
export async function open(browser, { port, view, clock, size: [width, height, dpr, mobile] = [1920, 1080, 1, false], layout, hide = false }) {
  const { browserContextId } = await browser.send("Target.createBrowserContext");
  const { targetId, s, S } = await browser.tab(browserContextId);
  const failed = (d) => new Error(d.exception?.description ?? d.text);
  const evaluate = async (f, arg) => {
    const r = await S("Runtime.evaluate", { expression: `(${f})(${JSON.stringify(arg)})`, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw failed(r.exceptionDetails);
    return r.result.value;
  };
  const loaded = new Promise((ok) => browser.listeners.add((m) => {
    if (m.sessionId !== s) return;
    if (m.method === "Page.loadEventFired") ok();
    if (m.method === "Runtime.exceptionThrown") console.error("page:", failed(m.params.exceptionDetails).message);
    if (m.method !== "Fetch.requestPaused") return;
    const { requestId, request } = m.params, { pathname } = new URL(request.url);
    if (request.method !== "GET" || pathname === "/view") return S("Fetch.failRequest", { requestId, errorReason: "BlockedByClient" });
    if (layout && pathname.endsWith("/layout.js")) return S("Fetch.fulfillRequest", { requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: "text/javascript" }], body: Buffer.from(layout).toString("base64") });
    return S("Fetch.continueRequest", { requestId });
  }));
  await S("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: dpr, mobile });
  if (mobile) await S("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
  await S("Page.enable");
  await S("Runtime.enable");
  await S("Fetch.enable", { patterns: [{ urlPattern: "*" }] });
  await S("Page.addScriptToEvaluateOnNewDocument", { source: `
    window.WebSocket = class extends EventTarget { static OPEN = 1; readyState = 3; constructor() { super(); setTimeout(() => { const e = new CloseEvent("close"); this.dispatchEvent(e); this.onclose?.(e); }); } send() {} close() {} };
    window.Date = class extends Date { constructor(...at) { super(...(at.length ? at : [${clock}])); } static now() { return ${clock}; } };` });
  await S("Page.navigate", { url: `http://127.0.0.1:${port}/` });
  await loaded;
  // Everything but the map: the link's dot, the marks, the bars and tips.
  if (hide) await evaluate(() => { document.head.append(Object.assign(document.createElement("style"), { textContent: "#link, #marks, #gold, #bottom, #corner, #usage, #tip { display: none !important; }" })); });
  await new Promise((ok) => setTimeout(ok, 2500));
  await evaluate(async (v) => {
    const base = [...document.scripts].find((s) => s.src.endsWith("/main.js")).src.replace(/main\.js$/, "");
    window.M = await import(base + "map.js"); window.C = await import(base + "camera.js");
    const w = JSON.parse(v);
    window.M.takeChange({ as_of: w.as_of, set: Object.entries(w.rows), gone: [] });
    await (await import(base + "draw.js")).refresh();
  }, view);
  return {
    evaluate,
    shot: async (file) => fs.writeFileSync(file, Buffer.from((await S("Page.captureScreenshot", { format: "png" })).data, "base64")),
    close: () => browser.send("Target.closeTarget", { targetId }),
  };
}
