// The page in a directory (crates/face-web/page.mjs builds one), drawn in a
// tab from a saved view, read-only: for the demos that measure how the map
// moves.
import fs from "node:fs";
import path from "node:path";

export const HOME = process.env.BRAIN ?? "http://127.0.0.1:4320";
export const BUILD = "0000000000000000"; // The build `serve` gives the page.
const named = (await (await fetch(`${HOME}/`)).text());
// An older build's document names no wasm: its page fetches it by its build.
const running = named.match(/\/page\/([0-9a-f]{16})\//)[1], wasm = named.match(/tab\.[0-9a-f]{16}\.wasm/)?.[0];

// The document as the face joins it (crates/face-web/src/lib.rs, DOCUMENT).
const DOCUMENT = ["head.html", "base.css", "chrome.css", "map.css", "overlays.css", "card.css", "sheet.css", "compose.css", "phone.css", "body.html", "tail.html"];
export const documentOf = (dir, build) => DOCUMENT.map((f) => fs.readFileSync(path.join(dir, f), "utf8")).join("").replaceAll("{build}", build).replace("{wasm}", wasm ?? "");

// HOME's /view as text, fetched once and kept in `file`.
export async function savedView(file) {
  if (!fs.existsSync(file)) {
    const r = await fetch(`${HOME}/view`);
    if (!r.ok) throw new Error(`GET ${HOME}/view: ${r.status}`);
    fs.writeFileSync(file, await r.text());
  }
  return fs.readFileSync(file, "utf8");
}

// Have a tab of `browser` load `dir`'s page at HOME: its document (`html`)
// and modules from `dir`, the tab's wasm and the chats' contexts from HOME's
// brain. It has no link (a websocket that never opens), and every request
// but a GET is refused, and its GET /view.
export async function serve({ listeners }, { S, s }, dir, html = documentOf(dir, BUILD)) {
  const prefix = `/page/${BUILD}/`;
  const answer = ({ requestId, request }) => {
    const url = new URL(request.url), rel = url.pathname.startsWith(prefix) && url.pathname.slice(prefix.length), file = rel && path.join(dir, rel);
    const body = (bytes, type) => S("Fetch.fulfillRequest", { requestId, responseCode: 200, responseHeaders: [{ name: "Content-Type", value: type }], body: Buffer.from(bytes).toString("base64") });
    if (request.method !== "GET" || url.pathname === "/view") return S("Fetch.failRequest", { requestId, errorReason: "BlockedByClient" });
    if (url.pathname === "/") return body(html, "text/html");
    if (file && fs.existsSync(file)) return body(fs.readFileSync(file), file.endsWith(".js") ? "text/javascript" : "application/octet-stream");
    return S("Fetch.continueRequest", { requestId, ...(rel && { url: `${HOME}/page/${running}/${rel}` }) });
  };
  listeners.add((m) => {
    if (m.sessionId !== s || m.method !== "Fetch.requestPaused") return;
    // A read the page gave up on is gone before it is answered.
    answer(m.params).catch((e) => { if (!/Invalid InterceptionId|Session with given id/.test(e.message)) throw e; });
  });
  await S("Fetch.enable", { patterns: [{ urlPattern: "*" }] });
  await S("Page.addScriptToEvaluateOnNewDocument", { source: "window.WebSocket = class extends EventTarget { static OPEN = 1; readyState = 0; send() {} close() {} };" });
}
