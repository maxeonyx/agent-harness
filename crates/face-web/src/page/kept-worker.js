// ─── A worker that keeps the tab's rows on the device ─────────────────────
// Each message is the rows' bytes (tab.js `keepRows`), handed over rather
// than copied, kept for the next open (kept.js); a failure is answered
// with why.
import { keepRows } from "./kept.js";

onmessage = (e) => keepRows(e.data).catch((why) => postMessage(String(why)));
