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
// document's pieces, fonts) is copied as it is.
//
// Svelte compiles `.svelte` components and `.svelte.js` modules, and any
// warning it gives fails the build: a reactivity mistake it can see
// (a state read once, so it never updates) stops the agent at the build
// rather than shipping silently. `PAGE_DEV=1` builds Svelte's development
// mode, with its runtime checks in the console, which `dev/drive.mjs`
// serves; release builds are production. Every file is in runes mode, so
// Svelte 4's implicit reactivity can't come back in one. A warning is
// ignored (`svelte-ignore`) only where its rule is wrong for that markup,
// with the reason on the line above; dev/check lists each under `weakened`.
//
// Rollup by hand rather than Vite: the page is served by the brain, not a
// dev server, its modules must stay one file each under their own names,
// and a full reload is all the edit loop needs, so Vite would add a dev
// server and hot reload to switch off and still need this configuration.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import resolve from "@rollup/plugin-node-resolve";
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

// Copies every file of the page that is not a module, watched in watch mode.
function copied() {
  const others = files.filter((f) => !f.endsWith(".js") && !f.endsWith(".svelte"));
  return {
    name: "copied",
    buildStart() { for (const f of others) this.addWatchFile(join(src, f)); },
    generateBundle() { for (const f of others) this.emitFile({ type: "asset", fileName: f, source: readFileSync(join(src, f)) }); },
  };
}

// Anything rollup warns of fails the build, but a package's own import
// cycles (Svelte's runtime has several), which its authors chose.
const onwarn = (warning) => { if (warning.code !== "CIRCULAR_DEPENDENCY") throw new Error(warning.message); };

const page = {
  input: Object.fromEntries(entries.map((f) => [f.slice(0, -3), join(src, f)])),
  preserveEntrySignatures: "strict",
  makeAbsoluteExternalsRelative: false,
  plugins: [pageModules(), svelte(), resolve({ exportConditions: ["svelte", "browser", dev ? "development" : "production"] }), copied()],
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
