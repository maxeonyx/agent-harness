// The page's build: `src/page` in, the files the face serves out, flat in
// one directory (run by `page.mjs`, which says how).
//
// Every module in `src/page/*.js` is an entry, built alone: its imports of
// the other page modules stay imports of those files, so each is served as
// the file it is, at `/page/<build>/<name>`, its stack frames name it, and
// what names one at run time (a worker's URL, a theme's dynamic import,
// `/page/sw.js`) still finds it. What the modules import that is not a page
// module (Svelte's components and runtime, the npm packages) is bundled into
// chunks beside them, shared, named for their first module and never
// hashed: the face hashes the whole build, and a watch build that rewrites
// the same names leaves nothing stale behind. Every other file (styles, the
// document's pieces, fonts) is copied.
//
// What a phone fetches is kept small and asked for early. A font keeps one URL
// from build to build, named for its bytes. No comment is served, but a
// licence's; each line keeps its number, so a stack frame reads as the module
// rollup wrote. And the document names every module `main.js` imports, near or
// far (`<!-- modules -->`), so the browser asks for all of them at once, not
// for each as the one before it arrives.
//
// Svelte compiles `.svelte` components and `.svelte.js` modules, and any
// warning it gives fails the build: a reactivity mistake it can see
// (a state read once, so it never updates) stops the agent at the build
// rather than shipping silently. `PAGE_DEV=1` builds Svelte's development
// mode, with its runtime checks in the console, which `dev/drive.mjs`
// serves; release builds are production. Every file is in runes mode, so
// Svelte 4's implicit reactivity can't come back in one. A warning is
// ignored (`svelte-ignore`) only where its rule is wrong for that markup,
// with the reason on the line above.
//
// Rollup by hand rather than Vite: the page is served by the brain, not a
// dev server, its modules must stay one file each under their own names,
// and a full reload is all the edit loop needs, so Vite would add a dev
// server and hot reload to switch off and still need this configuration.
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import resolve from "@rollup/plugin-node-resolve";
import { parse } from "acorn";
import { compile, compileModule } from "svelte/compiler";

const src = fileURLToPath(new URL("src/page/", import.meta.url));
const dev = process.env.PAGE_DEV === "1";
const files = readdirSync(src).filter((f) => !f.startsWith(".")).sort();
const entries = files.filter((f) => f.endsWith(".js") && !f.endsWith(".svelte.js"));

// Compiles Svelte's files, refusing any it warns about.
function svelte() {
  return {
    name: "svelte",
    transform(code, id) {
      const options = { filename: id, dev, generate: "client", runes: true };
      let out;
      if (id.endsWith(".svelte")) out = compile(code, { ...options, css: "injected" });
      else if (id.endsWith(".svelte.js")) out = compileModule(code, options);
      else return null;
      if (out.warnings.length > 0) this.error(out.warnings.map((w) => `${w.filename}:${w.start?.line}:${w.start?.column}: ${w.code}: ${w.message}`).join("\n"));
      return out.js;
    },
  };
}

// Keeps a page module's import of another page module as it is.
function pageModules() {
  return {
    name: "page-modules",
    resolveId(source, importer) {
      const sibling = source.startsWith("./") && !source.slice(2).includes("/") && entries.includes(source.slice(2));
      if (importer?.startsWith(src) && sibling) return { id: source, external: true };
      return null;
    },
  };
}

// Code without its comments, but a licence's; the lines stay.
function uncommented(code) {
  const comments = [];
  parse(code, { ecmaVersion: "latest", sourceType: "module", onComment: comments });
  let out = "", at = 0;
  for (const { start, end, value } of comments) {
    if (/^!|@license|@preserve/.test(value)) continue;
    const before = code.slice(at, start);
    out += code[end] === "\n" ? before.replace(/[ \t]+$/, "") : `${before} `;
    out += value.replace(/[^\n]/g, "");
    at = end;
  }
  return out + code.slice(at);
}

// Copies every file of the page that is not a module, watched in watch mode,
// each font under the name the face serves from build to build
// (`/page/files/`), which what names it is given.
function served() {
  const others = files.filter((f) => !f.endsWith(".js") && !f.endsWith(".svelte"));
  const read = (f) => readFileSync(join(src, f));
  let fonts = new Map();
  const named = (text) => text.replace(/font-[\w-]+\.woff2/g, (f) => {
    if (!fonts.has(f)) throw new Error(`no font ${f} in src/page`);
    return `../files/${fonts.get(f)}`;
  });
  return {
    name: "served",
    buildStart() {
      for (const f of others) this.addWatchFile(join(src, f));
      fonts = new Map(others.filter((f) => f.endsWith(".woff2")).map((f) => [f, f.replace(/\.woff2$/, `.${createHash("sha256").update(read(f)).digest("hex").slice(0, 16)}$&`)]));
    },
    renderChunk: (code) => ({ code: named(uncommented(code)), map: null }),
    generateBundle(_, bundle) {
      const modules = new Set(["main.js"]);
      for (const m of modules) for (const i of bundle[m].imports) modules.add(i.replace(/^\.\//, ""));
      const links = [...modules].map((m) => `<link rel="modulepreload" href="/page/{build}/${m}">`).join("\n");
      for (const f of others) {
        const source = f.endsWith(".woff2") ? read(f) : named(read(f).toString()).replace("<!-- modules -->", links);
        this.emitFile({ type: "asset", fileName: fonts.get(f) ?? f, source });
      }
    },
  };
}

// Anything rollup warns of fails the build, but a package's own import
// cycles (Svelte's runtime has several), which its authors chose.
const onwarn = (warning) => { if (warning.code !== "CIRCULAR_DEPENDENCY") throw new Error(warning.message); };

const page = {
  input: Object.fromEntries(entries.map((f) => [f.slice(0, -3), join(src, f)])),
  preserveEntrySignatures: "strict",
  makeAbsoluteExternalsRelative: false,
  plugins: [pageModules(), svelte(), resolve({ exportConditions: ["svelte", "browser", dev ? "development" : "production"] }), served()],
  output: {
    format: "es",
    // Each package in one chunk, named for it, so a page module's file
    // holds only its own code.
    manualChunks: (id) => /node_modules\/((?:@[^/]+\/)?[^/]+)/.exec(id)?.[1].replace(/^@/, "").replace("/", "-"),
    entryFileNames: "[name].js",
    chunkFileNames: "[name].js",
  },
  watch: { clearScreen: false },
  onwarn,
};

// Mermaid, which a page module loads by name the first time a chat draws
// a diagram (`diagram` in base.js), rather than imports: its own prebuilt
// ES module, whole, as `mermaid.js`. Most of a build's time, so it is
// built alone (`PAGE_PART=mermaid`), once per install of the packages, and
// page.mjs copies it into each build.
const mermaid = {
  input: { mermaid: "mermaid/dist/mermaid.esm.min.mjs" },
  plugins: [resolve()],
  output: { format: "es", inlineDynamicImports: true, entryFileNames: "[name].js" },
  onwarn,
};

export default process.env.PAGE_PART === "mermaid" ? mermaid : page;
