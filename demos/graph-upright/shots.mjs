// node shots.mjs VIEW CLOCK PORT OUT [--with WITH [--now NOW]] [--at top|bottom|CHAT]
//   [--size desktop|phone] [--folded] [AREA...]
// Pictures of each AREA (the start of its name; without one, every area)
// on a desktop (1920x1080) and a phone (390x844, twice the pixels), from a
// saved GET /view (VIEW) taken at CLOCK (ms), drawn by the face at PORT,
// read-only (face.mjs): OUT-<place>-<area>[-<at>]-desktop.png and
// -phone.png, where place is its place in the map, left to right; --size
// draws one size alone. Every area is unfolded; with --folded, each is as
// the page folds it at CLOCK, named OUT-…-folded-<size>.png. A picture
// takes as long as it takes (minutes for a big area on a phone under load):
// there is no time limit to fail it.
// Alone, each is the area as the face lays it out. With WITH (a copy of
// layout.js), each is Now beside With change: on the left labelled Now,
// laid out by the face's layout.js or NOW, on the right by WITH, both at
// one scale, which fits the wider of the two, each centred on its own
// area, since the areas beside it move with their widths (needs
// ImageMagick's magick). Without --at, the whole area fits; with it, for
// an area too tall to read whole, at most life size and as wide as fits,
// at its top (the start of its history), its bottom (the present), or
// round the chat named CHAT (the start of its name).
import fs from "node:fs";
import { execFileSync } from "node:child_process";
import { open, playwright } from "./face.mjs";

const args = process.argv.slice(2);
const opt = (name) => { const i = args.indexOf(name); return i < 0 ? null : args.splice(i, 2)[1]; };
const AT = opt("--at"), NOW = opt("--now"), WITH = opt("--with"), SIZE = opt("--size");
const [LEFT, RIGHT] = (opt("--labels") ?? "Now,With change").split(",");
const FOLDED = args.includes("--folded");
if (FOLDED) args.splice(args.indexOf("--folded"), 1);
const [VIEW, CLOCK, PORT, OUT, ...named] = args;
const { chromium } = await playwright();
const view = fs.readFileSync(VIEW, "utf8");
const layouts = WITH ? [NOW && fs.readFileSync(NOW, "utf8"), fs.readFileSync(WITH, "utf8")] : [null];
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
const b = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
try {
  const sizes = [["desktop", 1920, 1080, 1, false], ["phone", 390, 844, 2, true]];
  for (const [size, w, h, dpr, mobile] of sizes.filter(([s]) => !SIZE || s === SIZE)) {
    const pages = [];
    for (const layout of layouts) pages.push(await open(b, { port: PORT, view, clock: +CLOCK, size: [w, h, dpr, mobile], layout, hide: true, folded: FOLDED }));
    // Areas by their place in the map, since two may share a name.
    const all = await pages[0].page.evaluate(() => window.M.graph.comps.map((c) => window.M.shortName(c.root)));
    const areas = !named.length ? [...all.keys()] : named.flatMap((n) => {
      const i = all.findIndex((a) => a.startsWith(n));
      if (i < 0) console.error(`no area named ${n}…`);
      return i < 0 ? [] : [i];
    });
    for (const area of areas) {
      // Each layout's box round the area: x0, x1, y0, y1, and round the chat AT names: f0, f1.
      const boxes = await Promise.all(pages.map(({ page }) => page.evaluate(({ area, at }) => {
        const c = window.M.graph.comps[area];
        let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity, f0 = Infinity, f1 = -Infinity;
        for (const n of c.nodes) {
          const p = window.M.positions.get(n.id);
          if (!p) continue;
          x0 = Math.min(x0, p.x); x1 = Math.max(x1, p.x + p.w); y0 = Math.min(y0, p.y); y1 = Math.max(y1, p.y + p.h);
          if (at && n.t && window.M.shortName(n.t).startsWith(at)) { f0 = Math.min(f0, p.y); f1 = Math.max(f1, p.y + p.h); }
        }
        return { x0, x1, y0, y1, f0, f1 };
      }, { area, at: AT })));
      const wide = Math.max(...boxes.map((x) => x.x1 - x.x0)), tall = Math.max(...boxes.map((x) => x.y1 - x.y0));
      if (AT && !["top", "bottom"].includes(AT) && boxes.some((x) => x.f0 === Infinity)) { console.error(`no chat named ${AT}… in ${area}`); continue; }
      const k = AT ? Math.min(1, w / (wide + 60)) : Math.min(w / (wide + 160), h / (tall + 120));
      const name = `${OUT}-${String(area).padStart(2, "0")}-${slug(all[area])}${AT ? "-" + slug(AT) : ""}${FOLDED ? "-folded" : ""}`, out = `${name}-${size}.png`;
      const halves = [];
      for (const [i, { page }] of pages.entries()) {
        const { x0, x1, y0, y1, f0, f1 } = boxes[i];
        const y = !AT ? h / 2 - ((y0 + y1) / 2) * k : AT === "top" ? 40 - y0 * k : AT === "bottom" ? h - 40 - y1 * k : h / 2 - ((f0 + f1) / 2) * k;
        await page.evaluate(async (to) => {
          window.C.setFramed(false);
          await window.C.glide(to, { T: 0 });
          await new Promise((r) => setTimeout(r, 2500));
        }, { k, x: w / 2 - ((x0 + x1) / 2) * k, y });
        const path = pages.length > 1 ? `${name}-${size}.half${i}.ignore.png` : out;
        await page.screenshot({ path, timeout: 0 });
        halves.push(path);
      }
      if (pages.length > 1) {
        const pt = size === "phone" ? 40 : 28;
        const label = (half, text, ...more) => ["(", half, "-gravity", "north", "-background", "white", "-splice", `0x${pt * 2}`, "-pointsize", `${pt}`, "-annotate", "+0+10", text, ...more, ")"];
        // A grey bar down the right half's left edge parts the two.
        execFileSync("magick", [...label(halves[0], LEFT), ...label(halves[1], RIGHT, "-gravity", "west", "-background", "#888", "-splice", "8x0"), "+append", out]);
        for (const half of halves) fs.rmSync(half);
      }
      console.log("wrote", out, "at scale", k.toFixed(3));
    }
    for (const { ctx } of pages) await ctx.close();
  }
} finally {
  await b.close();
}
