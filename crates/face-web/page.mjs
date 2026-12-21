// The page's build: its npm packages installed, then rollup.config.mjs over
// src/page into a directory of the files the face serves. The one way the
// page is built: by the crate's build.rs, by dev/drive.mjs's watch build,
// and by the scripts that serve the page themselves.
//
//   node crates/face-web/page.mjs build DIR [--dev]
//                       installs, then builds into DIR (emptied first);
//                       --dev in Svelte's development mode
//
//   import { buildPage, install, pageBuild } from ".../crates/face-web/page.mjs";
//   install()           the packages (package.json at the repo's root),
//                       by `npm ci`, whenever package-lock.json differs from
//                       the one node_modules was installed from
//   buildPage(DIR, { dev })   install(), then the build into DIR; DIR back
//   pageBuild(DIR)      the build's command, [program, ...args], to run
//                       with `--watch` added, in WEB
//
// node_modules is the clone's own, shared by every build of it (cargo's
// clippy and build run build.rs side by side), so an install holds a lock
// (flock, on node_modules.ignore.lock). A failure throws with what npm or
// rollup said.
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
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

// Under the lock: another build may have installed them meanwhile.
function installLocked() {
  if (installed()) return;
  run("npm ci", "npm", ["ci", "--prefer-offline", "--no-audit", "--no-fund", "--loglevel=error"], { cwd: ROOT, stdio: ["ignore", "pipe", "pipe"] });
  writeFileSync(STAMP, readFileSync(path.join(ROOT, "package-lock.json")));
}

export function pageBuild(dir) {
  return [process.execPath, path.join(ROOT, "node_modules/rollup/dist/bin/rollup"), "--config", path.join(WEB, "rollup.config.mjs"), "--silent", "--dir", path.resolve(dir)];
}

export function buildPage(dir, { dev = false } = {}) {
  install();
  const [program, ...args] = pageBuild(dir);
  rmSync(dir, { recursive: true, force: true });
  run("building the page (crates/face-web/rollup.config.mjs)", program, args, { cwd: WEB, env: { ...process.env, PAGE_DEV: dev ? "1" : "" } });
  return path.resolve(dir);
}

if (process.argv[1] === self) {
  const [command, dir, ...flags] = process.argv.slice(2);
  try {
    if (command === "install-locked") installLocked();
    else if (command === "build" && dir && flags.every((f) => f === "--dev")) buildPage(dir, { dev: flags.includes("--dev") });
    else throw new Error("usage: node crates/face-web/page.mjs build DIR [--dev]");
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
