// The painter's worker (painter.js asks it): a theme's program painted at a size for an identity,
// off the page's thread. A job is { theme, who, w, h, dpr, column, derive }; the answer is the
// picture as a PNG, and what `derive` names read from its pixels while they are here. Every
// painting is kept (IndexedDB, KEEP of them, the least recently used going first) under the build
// the page's files were served as, so a reload, or a return to a chat, paints nothing; a deploy
// changes the build, and paintings kept for another build are deleted when this worker starts.
import { load, paintInto, settle, veilFacts } from "./theme.js";

// What a job may read from its painting, by name.
const DERIVE = {
  // The veils' facts (theme.js veilFacts), for a window with a text column.
  veil: (canvas, theme, job) => veilFacts(canvas, theme.palette, job.column, job.dpr),
};

// Paintings kept. One is a window's worth of PNG: 0.05 to 1.5 MB for a phone's window at 2x or a
// desktop chat card at 1x (theme-check's sizes, all 15 themes), so at most about 36 MB; a card at 2x
// is four times the pixels.
const KEEP = 24;

// The build the page's files were served as: /page/<build>/paint-worker.js. Files served without
// one (theme-check serves them from disk at /page/) keep nothing, since nothing would say when a
// kept painting had gone stale.
const BUILD = /^\/page\/([^/]+)\/[^/]+$/.exec(new URL(import.meta.url).pathname)?.[1] ?? null;

// A ground letters only in its display face, the one face loaded here: a font that doesn't name it
// fails the painting, rather than letter in whatever this browser falls back to.
const font = Object.getOwnPropertyDescriptor(OffscreenCanvasRenderingContext2D.prototype, "font");
let lettering = [];
Object.defineProperty(OffscreenCanvasRenderingContext2D.prototype, "font", { ...font, set(v) { lettering.push(v); font.set.call(this, v); } });

// Every 2D canvas a painting makes draws on this thread, on the CPU. Drawn on the GPU, its commands
// would queue in the GPU process ahead of the page's own frames, which then wait behind the painting,
// and every pixel is read back here anyway, to derive from and to keep.
const context = OffscreenCanvas.prototype.getContext;
OffscreenCanvas.prototype.getContext = function (type, options) {
  return context.call(this, type, type === "2d" ? { willReadFrequently: true, ...options } : options);
};

self.onmessage = async ({ data: { id, job } }) => {
  try {
    if (job.derive && !DERIVE[job.derive]) throw new Error(`no way to derive "${job.derive}" from a painting`);
    const key = JSON.stringify([BUILD, job.theme, job.who, job.w, job.h, job.dpr, job.column, job.derive]);
    const was = await kept(key);
    if (was) return self.postMessage({ id, ...was, painted: false });
    const theme = await load(job.theme), lettered = await face(theme);
    const canvas = new OffscreenCanvas(1, 1);
    lettering = [];
    const script = paintInto(canvas, theme, job.who, job, job.column), ms = script + settle(canvas);
    const stray = lettering.find((f) => !f.includes(theme.display.family));
    if (stray) throw new Error(`${job.theme} letters in "${stray}": a ground letters only in its display face, ${theme.display.family}`);
    const derived = job.derive ? DERIVE[job.derive](canvas, theme, job) : null;
    const blob = await canvas.convertToBlob({ type: "image/png" });
    self.postMessage({ id, blob, derived, painted: true, script, ms });
    // A painting lettered in a fallback face is shown, but not kept: the next one may have the face.
    if (lettered) await keep(key, { blob, derived });
  } catch (e) {
    self.postMessage({ id, error: e?.stack || String(e) });
  }
};

// A ground that letters (Harbour's soundings, Blueprint's title block) letters in its display face,
// loaded here as the page's `wear` loads it there. Resolves to whether the face is here.
const faces = new Map();
function face(theme) {
  const d = theme.display;
  if (!self.fonts || typeof FontFace !== "function") {
    warn("fonts", "This browser's workers can't load fonts: a ground that letters sets its lettering in a fallback face.");
    return false;
  }
  if (!faces.has(d.family)) {
    const url = (file) => `url(${new URL(`./${file}`, import.meta.url)})`;
    faces.set(d.family, Promise.all(d.files.map((file) => new FontFace(d.family, url(file), { weight: d.weights }).load()))
      .then((loaded) => { for (const f of loaded) self.fonts.add(f); return true; })
      .catch((e) => { faces.delete(d.family); warn(d.family, `${d.family} didn't load, so a ground lettering in it falls back: ${e}`); return false; }));
  }
  return faces.get(d.family);
}

// ─── Kept paintings ───
// Two stores keyed alike: "pictures" ({ blob, derived }) and "used" ({ build, at }), the small one,
// read whole to find what to delete. A store that fails (no IndexedDB, a full disk) keeps nothing:
// every job paints, said once on the console.
const db = BUILD ? open().catch((e) => { warn("db", `Paintings can't be kept, so each is painted every time: ${e}`); return null; }) : null;

function open() {
  return new Promise((ok, no) => {
    const r = indexedDB.open("paintings", 1);
    r.onupgradeneeded = () => { r.result.createObjectStore("pictures"); r.result.createObjectStore("used"); };
    r.onsuccess = () => ok(r.result);
    r.onerror = () => no(r.error);
  }).then(async (d) => { await stored(d, "readwrite", prune); return d; });
}

// A transaction over both stores, done once `fn(t)`'s requests are; resolves to what fn returns, as
// the requests have filled it in.
async function stored(d, mode, fn) {
  const t = d.transaction(["pictures", "used"], mode), out = fn(t);
  await new Promise((ok, no) => { t.oncomplete = ok; t.onerror = t.onabort = () => no(t.error); });
  return out;
}

async function kept(key) {
  const d = await db;
  if (!d) return null;
  return stored(d, "readwrite", (t) => {
    const out = {};
    t.objectStore("pictures").get(key).onsuccess = (e) => {
      out.picture = e.target.result;
      if (out.picture) t.objectStore("used").put({ build: BUILD, at: Date.now() }, key);
    };
    return out;
  }).then((out) => out.picture ?? null, (e) => { warn("get", `A kept painting couldn't be read, so it is painted again: ${e}`); return null; });
}

async function keep(key, picture) {
  const d = await db;
  if (!d) return;
  await stored(d, "readwrite", (t) => {
    t.objectStore("pictures").put(picture, key);
    t.objectStore("used").put({ build: BUILD, at: Date.now() }, key).onsuccess = () => prune(t);
  }).catch((e) => warn("put", `A painting couldn't be kept: ${e}`));
}

// Delete what another build kept, and all but the KEEP most recently used of this build's.
function prune(t) {
  const used = t.objectStore("used"), keys = used.getAllKeys(), all = used.getAll();
  all.onsuccess = () => {
    const mine = keys.result.map((k, i) => [k, all.result[i]]).filter(([, u]) => u.build === BUILD).sort((a, b) => b[1].at - a[1].at);
    const live = new Set(mine.slice(0, KEEP).map(([k]) => k));
    for (const k of keys.result) if (!live.has(k)) { used.delete(k); t.objectStore("pictures").delete(k); }
  };
}

const warned = new Set();
function warn(what, why) {
  if (!warned.has(what)) console.warn(why);
  warned.add(what);
}
