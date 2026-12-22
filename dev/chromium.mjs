// One Chromium for a script in `dev/` or `demos/`, which ends with the
// script however the script ends, and leaves no profile behind.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

// CHROME, or the newest of Playwright's: the full browser or its headless
// shell, the one asked for if both are there.
function executable(shell) {
  if (process.env.CHROME) return process.env.CHROME;
  const cache = path.join(os.homedir(), ".cache/ms-playwright");
  const newest = (name, exe) => (fs.existsSync(cache) ? fs.readdirSync(cache) : []).filter((d) => d.startsWith(`${name}-`))
    .sort((a, b) => b.split("-")[1] - a.split("-")[1]).map((d) => path.join(cache, d, exe))[0];
  const full = newest("chromium", "chrome-linux64/chrome");
  const light = newest("chromium_headless_shell", "chrome-headless-shell-linux64/chrome-headless-shell");
  const found = shell ? light ?? full : full ?? light;
  if (!found) throw new Error(`no Chromium in ${cache}: set CHROME to one`);
  return found;
}

// The pids of the processes whose command line names `text`.
function naming(text) {
  return fs.readdirSync("/proc").filter((d) => /^\d+$/.test(d)).filter((d) => {
    try { return fs.readFileSync(`/proc/${d}/cmdline`, "utf8").includes(text); } catch { return false; }
  }).map(Number);
}

// Whether any thread of process `pid` still runs: a killed one has no command
// line from its first thread's end, while another may yet finish a write.
function running(pid) {
  try {
    return fs.readdirSync(`/proc/${pid}/task`).length > 1 || !/\) [ZX] /.test(fs.readFileSync(`/proc/${pid}/stat`, "utf8"));
  } catch { return false; }
}

// Starts it with `flags` and its profile in a new directory of `dir`, and
// waits until it listens. It opens on `page`; `headed` gives it a window;
// `shell` prefers the headless shell; `env` is added to its environment.
// It gives:
//   url    its DevTools address, ws://127.0.0.1:PORT/devtools/browser/…
//   http   the same port's http://127.0.0.1:PORT, for /json/list
//   pid    its main process
//   close  end it, and every process it started, and remove its profile.
//          It returns once that is done, so it works as this process exits,
//          which calls it too.
// Should this process be killed outright, the kernel kills Chromium
// (`setpriv --pdeathsig`): orphaned, it would run on under systemd.
export async function start(dir, flags = [], { page = "about:blank", headed = false, shell = false, env = {} } = {}) {
  const profile = fs.mkdtempSync(path.join(dir, "chrome-profile.ignore-"));
  const proc = spawn("setpriv", ["--pdeathsig", "KILL", "--", executable(shell), ...(headed ? [] : ["--headless=new"]),
    "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--no-default-browser-check", "--hide-scrollbars",
    // Without it Chromium waits on the system keyring, and may never start.
    "--password-store=basic", ...flags, page],
  // With a session bus, it reaches the keyring's daemon, and moves itself out
  // of its scope into one of its own in app.slice.
  { stdio: "ignore", env: { ...process.env, DBUS_SESSION_BUS_ADDRESS: "disabled", ...env } });
  let failed = null;
  proc.on("error", (e) => { failed = e.message; }).on("exit", (code, signal) => { failed = `it ended (${signal ?? code})`; });
  // Each of its processes names the profile, and the profile goes once they
  // have, as one still writing would put it back.
  const close = () => {
    const killed = new Set(), pause = new Int32Array(new SharedArrayBuffer(4));
    for (let i = 0; i < 100; i++) {
      for (const pid of naming(profile)) {
        killed.add(pid);
        try { process.kill(pid, "SIGKILL"); } catch { /* already gone */ }
      }
      if (![...killed].some(running)) break;
      Atomics.wait(pause, 0, 0, 20);
    }
    fs.rmSync(profile, { recursive: true, force: true });
    process.off("exit", close);
  };
  process.on("exit", close);
  // It writes the port, then its own address, once it listens.
  const listening = path.join(profile, "DevToolsActivePort");
  for (let i = 0; i < 600 && !failed; i++) {
    const [port, address] = fs.existsSync(listening) ? fs.readFileSync(listening, "utf8").split("\n") : [];
    if (address) return { url: `ws://127.0.0.1:${port}${address}`, http: `http://127.0.0.1:${port}`, pid: proc.pid, close };
    await new Promise((ok) => setTimeout(ok, 100));
  }
  close();
  throw new Error(`Chromium did not start: ${failed ?? "it opened no DevTools port within a minute"}`);
}
