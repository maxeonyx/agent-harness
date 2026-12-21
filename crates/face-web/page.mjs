// The page's build: its npm packages installed, then rollup.config.mjs over
// src/page into a directory of the files the face serves. The one way the
// page is built: by the crate's build.rs, by dev/drive.mjs's watch build,
// and by the scripts that serve the page themselves.
//
//   node crates/face-web/page.mjs build DIR [--dev]
//                       installs, then builds into DIR (emptied first);
//                       --dev in Svelte's development mode
//   node crates/face-web/page.mjs watch DIR
//                       rebuilds DIR, in development mode, on each edit
//                       until it is ended; rollup's entries are the files
//                       in src/page when it starts, so a file added or
//                       removed starts rollup again
//
//   import { buildPage, install } from ".../crates/face-web/page.mjs";
//   install()           the packages (package.json at the repo's root),
//                       by `npm ci`, whenever package-lock.json differs from
//                       the one node_modules was installed from
//   buildPage(DIR, { dev })   install(), then the build into DIR; DIR back
//
// node_modules is the clone's own, shared by every build of it (cargo's
// clippy and build run build.rs side by side), so an install holds a lock
// (flock, on node_modules.ignore.lock). A failure throws with what npm or
// rollup said; an install that takes over 10 minutes is stopped and fails.
import { spawn, spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, watch, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const self = fileURLToPath(import.meta.url);
export const WEB = path.dirname(self);
const ROOT = path.resolve(WEB, "../..");
const STAMP = path.join(ROOT, "node_modules/.installed-from.json");

function run(doing, program, args, options = {}) {
  const r = spawnSync(program, args, { encoding: "utf8", ...options });
  if (r.status !== 0) throw new Error(`${doing} failed (${r.error?.message ?? `exit ${r.status}`}):\n${r.stdout ?? ""}${r.stderr ?? ""}`);
}

const installed = () => existsSync(STAMP) && readFileSync(STAMP).equals(readFileSync(path.join(ROOT, "package-lock.json")));

export function install() {
  if (installed()) return;
  run("installing the page's packages", "flock", [path.join(ROOT, "node_modules.ignore.lock"), process.execPath, self, "install-locked"]);
}

// Under the lock: another build may have installed them meanwhile. npm
// reaches the registry for what its cache lacks, so it has a deadline: a
// stalled connection fails the build rather than holding the machine's
// build lock (dev/build).
function installLocked() {
  if (installed()) return;
  run("npm ci", "npm", ["ci", "--prefer-offline", "--no-audit", "--no-fund", "--loglevel=error", "--fetch-timeout=60000", "--fetch-retries=2"], {
    cwd: ROOT,
    stdio: ["ignore", "pipe", "pipe"],
    timeout: 600_000,
  });
  writeFileSync(STAMP, readFileSync(path.join(ROOT, "package-lock.json")));
}

function pageBuild(dir) {
  return [process.execPath, path.join(ROOT, "node_modules/rollup/dist/bin/rollup"), "--config", path.join(WEB, "rollup.config.mjs"), "--silent", "--dir", path.resolve(dir)];
}

// Mermaid's build, made once per install: inside node_modules, so a new
// install deletes it. Two builds at once may both make it; the first moved
// into place stands.
const MERMAID = path.join(ROOT, "node_modules/.page-mermaid");
function mermaid(dir) {
  if (!existsSync(MERMAID)) {
    const staging = `${MERMAID}.${process.pid}`;
    const [program, ...args] = pageBuild(staging);
    run("building mermaid (crates/face-web/rollup.config.mjs)", program, args, { cwd: WEB, env: { ...process.env, PAGE_PART: "mermaid" } });
    try { renameSync(staging, MERMAID); } catch { rmSync(staging, { recursive: true, force: true }); }
  }
  mkdirSync(dir, { recursive: true });
  copyFileSync(path.join(MERMAID, "mermaid.js"), path.join(dir, "mermaid.js"));
}

export function buildPage(dir, { dev = false } = {}) {
  install();
  const [program, ...args] = pageBuild(dir);
  rmSync(dir, { recursive: true, force: true });
  run("building the page (crates/face-web/rollup.config.mjs)", program, args, { cwd: WEB, env: { ...process.env, PAGE_DEV: dev ? "1" : "" } });
  mermaid(dir);
  return path.resolve(dir);
}

function watchPage(dir) {
  install();
  mermaid(dir);
  const src = path.join(WEB, "src/page"), list = () => readdirSync(src).sort().join("\n");
  const [program, ...args] = pageBuild(dir);
  let files = list(), rollup = start();
  function start() {
    const child = spawn(program, [...args, "--watch"], { cwd: WEB, stdio: "inherit", env: { ...process.env, PAGE_DEV: "1" } });
    child.on("exit", (code) => process.exit(code ?? 1));
    return child;
  }
  watch(src, () => {
    if (list() === files) return;
    files = list();
    rollup.removeAllListeners("exit");
    rollup.kill();
    rollup = start();
  });
  process.on("SIGTERM", () => { rollup.kill(); process.exit(0); });
}

if (process.argv[1] === self) {
  const [command, dir, ...flags] = process.argv.slice(2);
  try {
    if (command === "install-locked") installLocked();
    else if (command === "build" && dir && flags.every((f) => f === "--dev")) buildPage(dir, { dev: flags.includes("--dev") });
    else if (command === "watch" && dir && flags.length === 0) watchPage(dir);
    else throw new Error("usage: node crates/face-web/page.mjs build DIR [--dev] | watch DIR");
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
