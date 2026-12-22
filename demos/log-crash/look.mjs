// Opens one chat of a test brain's face in headless Chromium at WIDTH px,
// and prints what its log draws against what its context holds: how many
// entries the context has and how many the log drew, which of the WORDS
// show, the lines saying something could not be drawn, and the page's
// errors. Screenshots the log to SHOT. With BREAK, drawing words or a
// compaction's carry that hold BREAK throws, injected through DevTools
// before the page loads, as a bug in one entry would. Exits 1 if the log drew fewer entries than the
// context holds, if any of the WORDS is not drawn, or, with BREAK, if no
// line says something could not be drawn.
//
//   node demos/log-crash/look.mjs PORT CHAT WIDTH SHOT [--break BREAK] WORDS...
import fs from "node:fs";
import path from "node:path";
import { evaluate, launch, tabIn, wait } from "../app-perf/chromium.mjs";

const args = process.argv.slice(2);
const at = args.indexOf("--break");
const sabotage = at === -1 ? null : args.splice(at, 2)[1];
const [port, chat, width, shot, ...words] = args;
const base = `http://127.0.0.1:${port}`;
const phone = +width < 600;
// Drawing words or a carry that hold BREAK throws.
const init = sabotage ? `{
  for (const how of ["append", "before"]) {
    const real = Element.prototype[how];
    Element.prototype[how] = function (...nodes) {
      if (nodes.some((n) => (n?.classList?.contains("bubble") || n?.matches?.(".fold.one")) && n.textContent.includes(${JSON.stringify(sabotage)}))) throw new Error("injected: drawing these words fails");
      return real.apply(this, nodes);
    };
  }
}` : "";

const browser = await launch(path.dirname(shot));
const { S, errors } = await tabIn(browser, undefined, { w: +width, h: phone ? 844 : 1000, dpr: 2, touch: phone, cpu: 1 }, init);
const ev = (expression) => evaluate(S, expression);
await S("Page.navigate", { url: `${base}/#${chat}` });
for (let i = 0; i < 60; i++) {
  await wait(500);
  if (await ev(`document.querySelectorAll("#panel .log .chunk").length > 0 && !document.querySelector("#panel .pane.loading")`)) break;
}
await wait(1500);

const view = await (await fetch(`${base}/view`)).json();
const task = Object.values(view.rows).map((r) => r.Task).find((t) => t?.id === chat);
const { entries: context } = await (await fetch(`${base}/context/${task.head}?after=`)).json();
const seen = await ev(`(() => {
  const log = document.querySelector("#panel .log"), text = log.innerText;
  return {
    drawn: log.querySelectorAll(":scope > .chunk[data-entry]").length,
    words: ${JSON.stringify(words)}.map((w) => [w, text.includes(w)]),
    broken: [...log.querySelectorAll(".card.ended")].map((c) => c.textContent).filter((t) => t.includes("could not be drawn")),
  };
})()`);
const { data } = await S("Page.captureScreenshot", { format: "png", captureBeyondViewport: false });
fs.writeFileSync(shot, Buffer.from(data, "base64"));
browser.close();

console.log(`${width} px: the context holds ${context.length} entries; the log drew ${seen.drawn}`);
for (const [w, shown] of seen.words) console.log(`  ${shown ? "drawn  " : "MISSING"} ${JSON.stringify(w)}`);
for (const b of seen.broken) console.log(`  line: ${b}`);
for (const e of errors) console.log(`  page error: ${e}`);
console.log(`  screenshot ${shot}`);
process.exit(seen.words.every(([, shown]) => shown) && seen.drawn === context.length && (!sabotage || seen.broken.length > 0) ? 0 : 1);
