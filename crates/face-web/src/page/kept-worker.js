// ─── A worker that keeps the tab's rows on the device ─────────────────────
// Each message is the rows' bytes (tab.js `keepRows`), handed over rather
// than copied, kept for the next open (kept.js); a failure is answered
// with why. The store opens as the worker starts, not at the first rows.
import { keepRows, rows } from "./kept.js";

const fail = (why) => postMessage(String(why));
rows().catch(fail);
onmessage = (e) => keepRows(e.data).catch(fail);
