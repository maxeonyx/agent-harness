// node capture.mjs VIEW CLOCK OUT PORT
// Every area's nodes, as the map hands them to `layOut`, from a saved GET
// /view (VIEW) taken at CLOCK (ms), written to OUT as [{ name, ns }]. The
// nodes' sizes come from text measured in a browser, so the face at PORT
// draws them, read-only and with every area unfolded (face.mjs).
import fs from "node:fs";
import os from "node:os";
import { start } from "../../dev/chromium.mjs";
import { open } from "./face.mjs";

const [VIEW, CLOCK, OUT, PORT] = process.argv.slice(2);
const b = await start(os.tmpdir());
try {
  const page = await open(b, { port: PORT, view: fs.readFileSync(VIEW, "utf8"), clock: +CLOCK });
  const areas = await page.evaluate(() => window.M.graph.comps.map((c) => ({ name: window.M.shortName(c.root), ns: window.M.nodesOf(c) })));
  fs.writeFileSync(OUT, JSON.stringify(areas));
  console.log(`${areas.length} areas, ${areas.reduce((s, a) => s + a.ns.length, 0)} nodes -> ${OUT}`);
} finally {
  b.close();
}
