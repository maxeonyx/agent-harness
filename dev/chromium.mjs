// A browser for a script in `dev/` or `demos/`, which ends with the script
// however the script ends, and leaves nothing behind.
//
// On a machine that keeps a headless browser for the harness, it is a browser
// context of the script's own there. ~/.config/agent-harness/browser.json says
// so, and crates/limb-browser/src/machine.rs what is in it. Nothing is ever
// launched on such a machine. Anywhere else, it is a Chromium launched for the
// script.
//
// The kept browser has other programs' tabs in it, which share its GPU process
// and the machine's CPU: a time measured beside them is no better than the
// machine is quiet. Its GPU may be a real one, so its times don't compare with
// a launched Chromium's, whose GPU is drawn on the CPU.
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const KEPT = path.join(process.env.XDG_CONFIG_HOME || path.join(os.homedir(), ".config"), "agent-harness/browser.json");

// The address of the browser this machine keeps, once it answers, started if
// it didn't; or null on a machine that launches its own.
async function kept() {
  if (!fs.existsSync(KEPT)) return null;
  const { attach, start: command } = JSON.parse(fs.readFileSync(KEPT, "utf8"));
  if (typeof attach !== "string") throw new Error(`${KEPT}: attach is not HOST:PORT`);
  if (process.env.CHROME) throw new Error(`$CHROME names a browser to launch, and this machine launches none (${KEPT}): unset it`);
  const version = () => fetch(`http://${attach}/json/version`).then((r) => r.json()).catch(() => null);
  let found = await version(), why = "";
  if (!found && command?.length) {
    const r = spawnSync(command[0], command.slice(1), { encoding: "utf8" });
    why = `, after ${command[0]}, which starts it: ${r.error?.message ?? (r.stderr.trim() || `exit ${r.status}`)}`;
    found = await version();
  }
  if (!found) throw new Error(`the browser this machine keeps for the harness doesn't answer at ${attach} (${KEPT})${why}`);
  // A tab of the script's would open on its owner's screen.
  if (!found["User-Agent"].includes("Headless")) throw new Error(`the browser at ${attach} is open with windows: once it is closed, it can be started headless again`);
  return `ws://${attach}${new URL(found.webSocketDebuggerUrl).pathname}`;
}

// CHROME, or the newest of Playwright's: the full browser or its headless shell.
function executable() {
  if (process.env.CHROME) return process.env.CHROME;
  const cache = path.join(os.homedir(), ".cache/ms-playwright");
  const newest = (name, exe) => (fs.existsSync(cache) ? fs.readdirSync(cache) : []).filter((d) => d.startsWith(`${name}-`))
    .sort((a, b) => b.split("-")[1] - a.split("-")[1]).map((d) => path.join(cache, d, exe))[0];
  const found = newest("chromium", "chrome-linux64/chrome") ?? newest("chromium_headless_shell", "chrome-headless-shell-linux64/chrome-headless-shell");
  if (!found) throw new Error(`no Chromium in ${cache}: set CHROME to one, or name a browser to attach to in ${KEPT}`);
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

// Launches a Chromium with its profile in a new directory of `dir`, and waits
// until it listens: its `url`, and `end`, which ends every process it started
// and removes its profile. It returns once that is done, so it works as this
// process exits, which calls it too. Should this process be killed outright,
// the kernel kills Chromium (`setpriv --pdeathsig`): orphaned, it would run on
// under systemd.
async function launch(dir, { flags, headed, env }) {
  const profile = fs.mkdtempSync(path.join(dir, "chrome-profile.ignore-"));
  const proc = spawn("setpriv", ["--pdeathsig", "KILL", "--", executable(), ...(headed ? [] : ["--headless=new"]),
    "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--no-default-browser-check", "--hide-scrollbars",
    // Without it Chromium waits on the system keyring, and may never start.
    "--password-store=basic", ...flags, "about:blank"],
  // With a session bus, it reaches the keyring's daemon, and moves itself out
  // of its scope into one of its own in app.slice.
  { stdio: "ignore", env: { ...process.env, DBUS_SESSION_BUS_ADDRESS: "disabled", ...env } });
  let failed = null;
  proc.on("error", (e) => { failed = e.message; }).on("exit", (code, signal) => { failed = `it ended (${signal ?? code})`; });
  // Each of its processes names the profile, and the profile goes once they
  // have, as one still writing would put it back.
  const end = () => {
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
    process.off("exit", end);
  };
  process.on("exit", end);
  // It writes the port, then its own address, once it listens.
  const listening = path.join(profile, "DevToolsActivePort");
  for (let i = 0; i < 600 && !failed; i++) {
    const [port, address] = fs.existsSync(listening) ? fs.readFileSync(listening, "utf8").split("\n") : [];
    if (address) return { url: `ws://127.0.0.1:${port}${address}`, end };
    await new Promise((ok) => setTimeout(ok, 100));
  }
  end();
  throw new Error(`Chromium did not start: ${failed ?? "it opened no DevTools port within a minute"}`);
}

// A DevTools connection to the browser at `url`, its `ws://…/devtools/browser/…`
// address: `send(method, params, sessionId)`, and `listeners` hear every event.
export async function connect(url) {
  const ws = new WebSocket(url);
  await new Promise((ok, no) => {
    ws.addEventListener("open", ok, { once: true });
    ws.addEventListener("error", () => no(new Error(`no DevTools session at ${url}`)), { once: true });
  });
  let nextId = 0;
  const pending = new Map(), listeners = new Set();
  ws.addEventListener("message", (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id !== undefined) { const p = pending.get(msg.id); pending.delete(msg.id); msg.error ? p.no(new Error(`${p.method}: ${msg.error.message}`)) : p.ok(msg.result); }
    else for (const l of listeners) l(msg);
  });
  const send = (method, params = {}, sessionId) => new Promise((ok, no) => {
    const id = ++nextId;
    pending.set(id, { ok, no, method });
    ws.send(JSON.stringify({ id, method, params, sessionId }));
  });
  return { send, listeners, close: () => ws.close() };
}

// What `expression` comes to in the tab `S` sends to, a promise awaited, or
// what it threw.
export async function evaluate(S, expression) {
  const r = await S("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}

// A browser for this script, in which it sees only its own:
//   send       a command, as `connect`'s, but that a tab it opens is in a
//              context of its own, and a context it makes goes with it
//   listeners  hear every event
//   opened     the target id of each tab it opened
//   tab        a new tab: its `targetId`, its session `s`, and `S`, which
//              sends that session a command
//   url        its DevTools address, for a program of the script's to join it:
//              one a machine keeps shows that program others' tabs too
//   close      end it, and all it has open
// A launched one has its profile in `dir`, `flags` and `env` for it, and a
// window if `headed`; the one a machine keeps has flags of its own, and no
// window.
export async function start(dir, flags = [], { headed = false, env = {} } = {}) {
  const at = await kept();
  if (at && headed) throw new Error(`the browser this machine keeps for the harness has no window, which this needs (${KEPT})`);
  const { url, end } = at ? { url: at } : await launch(dir, { flags, headed, env });
  const { send: raw, listeners, close } = await connect(url).catch((e) => { end?.(); throw e; });
  const { browserContextId: own } = await raw("Target.createBrowserContext", { disposeOnDetach: true });
  const opened = new Set();
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const send = async (method, params = {}, sessionId) => {
    if (method === "Target.createBrowserContext") return raw(method, { ...params, disposeOnDetach: true });
    if (method === "Target.createTarget") {
      const made = await raw(method, { browserContextId: own, ...params });
      opened.add(made.targetId);
      return made;
    }
    for (const since = Date.now(); ; await wait(200)) {
      const waited = Date.now() - since;
      try {
        const got = await raw(method, params, sessionId);
        // A port just opened in a Linux VM reaches a browser on its Windows
        // host only some hundreds of milliseconds later.
        const early = got.errorText === "net::ERR_CONNECTION_REFUSED" && /^http:\/\/(127\.0\.0\.1|localhost):/.test(params.url);
        if (!early || waited > 3000) return got;
      } catch (e) {
        // One trace runs at a time in a browser, and another's may be running.
        if (!/Tracing has already been started/.test(e.message) || waited > 120_000) throw e;
      }
    }
  };
  if (at && (await raw("SystemInfo.getInfo")).gpu.featureStatus.webgl.startsWith("disabled")) {
    console.error("the browser this machine keeps has lost its GPU (its GPU process crashed): pages there have no WebGL, and draw on the CPU, until it is restarted");
  }
  const tab = async (browserContextId = own) => {
    const { targetId } = await send("Target.createTarget", { url: "about:blank", browserContextId });
    const { sessionId: s } = await send("Target.attachToTarget", { targetId, flatten: true });
    return { targetId, s, S: (method, params) => send(method, params, s) };
  };
  return { send, listeners, opened, tab, url, close: () => { close(); end?.(); } };
}
