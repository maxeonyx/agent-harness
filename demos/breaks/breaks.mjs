#!/usr/bin/env node
// A test brain broken at random, from a seed, until nothing done to it loses
// work, repeats work or leaves an agent stuck.
//
//   demos/breaks/breaks.mjs [SEED [COUNT]] [--build DIR] [--only 0,3,5]
//     [--for SECONDS] [--brain NAME] [-v]
//
// Each seed decides what a small tree of scripted agents does (spawns, waits,
// messages, commands, programs, compactions, resumes, moves of directory),
// what Max does (writes, interrupts, stops, pauses, forks), and what the world does
// meanwhile, over the first `--for` seconds (20): the brain, its limb or both
// killed, asked to stop, frozen or moved onto another build; the link cut or
// hung; a power cut; an hour's sleep, or nearly; the clock turned back; the disk full,
// failing or slow; the model refusing, slow, rate limited or cut off mid-reply.
// Then it waits until all has come to rest and checks:
//
// - every agent has finished or waits for Max, and every call has settled;
// - each command ran at most once, and did run if its call says so;
// - every message was heard once, and all Max wrote is there;
// - one press of Fork made one fork, and its source was told of it once;
// - a context was read again to keep it cached only while it was;
// - the records fold to the state the brain had, and the database is sound;
// - no process, scope or mark is left, and nothing panicked.
//
// A run that fails keeps its directory as `.drive.ignore/NAME-SEED`, with what
// happened in `run.txt`. `--only` replays a seed with those events alone, by
// the numbers `-v` shows: how to find the ones that matter. It runs this
// clone's build, or `--build`'s (or HARNESS_BUILD's), a stored one, and moves
// onto the same with a byte more, so another build. A fault reaches only this
// brain's processes, found by the mark in their environment, and faults.c
// fakes the disk and the clock for them alone. About a minute a seed; one not
// finished five minutes after its `--for` fails, saying where it was.
import { execFile, execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";

import { classify } from "../../dev/log-lines.mjs";

const repo = path.resolve(import.meta.dirname, "../..");
const args = process.argv.slice(2);
const option = (flag, or) => { const at = args.indexOf(flag); return at < 0 ? or : args.splice(at, 2)[1]; };
const verbose = args.includes("-v") && args.splice(args.indexOf("-v"), 1);
const only = option("--only")?.split(",").filter(Boolean).map(Number);
const length = Number(option("--for", "20"));
const name = option("--brain", "breaks");
const stored = option("--build", process.env.HARNESS_BUILD);
const [first, count = "1"] = args;

const dir = path.join(repo, ".drive.ignore", name);
const file = (f) => path.join(dir, f);
// How long a seed may take. Every loop here sleeps, so each ends there.
const LIMIT = 300 + length;
let deadline = Infinity;
const sleep = async (ms) => {
  if (Date.now() > deadline) throw new Error(`out of time: not finished in ${LIMIT} s`);
  await new Promise((r) => setTimeout(r, ms));
};

// The build it runs, and the same with a byte more, so another.
const [build, other] = ["a", "b"].map((which) => `${dir}.${which}`);
function builds() {
  const from = stored ? path.join(stored, "bin") : execFileSync("dev/build", ["--here"], { cwd: repo, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] }).trim();
  for (const at of [build, other]) {
    fs.rmSync(at, { recursive: true, force: true });
    fs.mkdirSync(path.join(at, "bin"), { recursive: true });
    fs.cpSync(path.join(stored ?? repo, "roles"), path.join(at, "roles"), { recursive: true });
    for (const bin of ["harness-brain", "harness-limb", stored ? "act" : "examples/act"]) fs.copyFileSync(path.join(from, bin), path.join(at, "bin", path.basename(bin)));
  }
  for (const bin of ["harness-brain", "harness-limb"]) fs.chmodSync(path.join(other, "bin", bin), 0o755), fs.appendFileSync(path.join(other, "bin", bin), "\0");
}

// ─── What a seed decides ──────────────────────────────────────────────────

function random(seed) {
  let a = seed >>> 0;
  const next = () => { a = (a + 0x6d2b79f5) | 0; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const r = {
    chance: (p) => next() < p,
    int: (lo, hi) => lo + Math.floor(next() * (hi - lo + 1)),
    pick: (from) => from[Math.floor(next() * from.length)],
    // One of `[weight, value]...`.
    of: (weighted) => { let at = next() * weighted.reduce((n, [w]) => n + w, 0); for (const [w, v] of weighted) if ((at -= w) < 0) return v; return weighted.at(-1)[1]; },
  };
  return r;
}

const tool = (tool, input) => `tool ${tool} ${JSON.stringify(input)}`;

// The scripts of a tree of agents: what each does, a line a response.
function scripts(r, ledger, dirs) {
  let n = 0;
  const token = (kind) => `${kind}${++n}`;
  // A command that says in the ledger when it starts and ends.
  const command = () => {
    const t = token("C");
    const say = (what) => `echo ${what} ${t} >> ${ledger}`;
    const long = r.of([[6, r.int(0, 3)], [2, r.int(4, 9)]]);
    return r.of([
      [8, `${say("start")}; sleep ${long}; ${say("end")}`],
      [2, `${say("start")}; seq ${r.int(1, 60000)}; ${say("end")}`],
      [2, `${say("start")}; sleep 1; exit 3`],
      [2, `trap '' TERM INT HUP; ${say("start")}; for i in $(seq 6); do sleep 1; done; ${say("end")}`],
      [2, `${say("start")}; (setsid sleep 400 &) ; sleep 400 & sleep ${r.int(0, 2)}; ${say("end")}`],
    ]);
  };
  const bash = (more = {}) => tool("bash", { command: command(), ...more });
  const mishap = () => r.of([
    [12, ""], [1, "flaky 529 "], [1, "flaky 500x2 "], [1, "flaky drop "], [1, "flaky fail "], [1, "flaky limit:3 "],
    [2, `slow ${r.int(50, 400)} `], [1, `flaky 503 slow ${r.int(50, 300)} `], [1, "think \"Hm. Let me see. \" "],
  ]);
  const quick = () => `say noted ${token("S")}\nover`;
  function program(depth) {
    const c = () => `bash({command: ${JSON.stringify(command())}})`;
    const kid = depth < 2 ? `await spawn({fork: [{name: "${token("p")}", mandate: ${JSON.stringify(script(depth + 1, r.int(1, 2)))}}]});` : "";
    return tool("run", { program: `const out = await Promise.allSettled([${c()}, ${c()}]);\n${r.chance(0.5) ? kid : ""}${r.chance(0.3) ? 'await wait({after: "2s"});' : ""}\nawait bash({command: ${JSON.stringify(command())}}).catch(() => {});\nreturn out.map((o) => o.status);`, ...(r.chance(0.3) ? { background: token("prog") } : {}) });
  }
  // Replies that end a context or the agent, with nothing run that starting
  // again would run twice.
  const ends = () => r.pick([
    "full", "error 400 scripted: no", "garble", tool("compact_and_continue", { carry: "error 400 scripted: no" }), tool("compact_and_continue", { carry: "full" }),
    "refuse cyber say a\nafter a stop\nsay b\nover", "refuse cyber say a\nafter a stop\nrefuse cyber say b\nover", `flaky 503 cut bash {"comm\n${quick()}`,
  ]);
  function member(depth) {
    if (r.chance(0.2)) return { name: token("a"), mandate: ends() };
    return { name: token("a"), mandate: script(depth + 1, r.int(1, 4)) };
  }
  function spawn(depth, background) {
    const more = background ? { background } : {};
    if (r.chance(0.2)) return tool("spawn", { start: { engineer: [{ ...member(depth), dir: r.pick(dirs) }] }, ...more });
    return tool("spawn", { fork: Array.from({ length: r.int(1, 2) }, () => member(depth)), ...more });
  }
  // `steps` lines, then the end of its turn.
  function script(depth, steps) {
    const lines = [], running = [], finished = [];
    for (let i = 0; i < steps; i++) {
      const kind = r.of([
        [6, "bash"], [3, "bashes"], [3, "background"], [2, "program"], [depth < 2 ? 5 : 0, "spawn"], [depth < 2 ? 2 : 0, "kids"],
        [running.length ? 3 : 0, "wait"], [running.length ? 1 : 0, "stop"], [running.length && depth ? 1 : 0, "pass"], [1, "after"], [depth ? 2 : 0, "up"],
        [i < steps - 1 ? 2 : 0, "compact"], [1, "effort"], [finished.length ? 2 : 0, "resume"], [1, "write"], [1, "timeout"],
      ]);
      const say = (line) => lines.push(mishap() + line);
      if (kind === "bash") say(bash());
      else if (kind === "bashes") say(Array.from({ length: r.int(2, 4) }, () => bash()).join(" "));
      else if (kind === "timeout") say(bash({ timeout_ms: 1000 }));
      else if (kind === "background") { const b = token("b"); running.push(b); say(bash({ background: b })); }
      else if (kind === "program") say(program(depth));
      else if (kind === "spawn") { const line = spawn(depth); say(line); const m = /"name":"(a\d+)"/.exec(line); if (m) finished.push(m[1]); }
      else if (kind === "kids") {
        const b = token("b");
        running.push(b);
        const line = spawn(depth, b);
        say(line);
        const m = /"name":"(a\d+)"/.exec(line);
        if (m && r.chance(0.5)) lines.push(tool("message", { to: m[1], words: r.chance(0.5) ? `Word ${token("M")}.\n${quick()}` : `Word ${token("M")}.\n${bash()}\n${quick()}` }));
      } else if (kind === "wait") say(tool("wait", r.chance(0.5) ? { on: [running.pop()] } : { all: true, after: "8s" }));
      else if (kind === "stop") say(tool("stop", { call: running.pop() }));
      else if (kind === "pass") say(tool("pass", { call: running.pop(), why: "It is yours now." }));
      else if (kind === "after") say(tool("wait", { after: `${r.int(1, 4)}s` }));
      else if (kind === "up") say(tool("message", { to: "owner", words: `Word ${token("M")}.\n${r.chance(0.5) ? bash() + "\n" : ""}${quick()}` }));
      else if (kind === "effort") say(tool("settings", { effort: r.pick(["low", "medium", "high"]) }));
      else if (kind === "write") say(tool("write", { path: `f${r.int(1, 3)}-${token("w")}.txt`, content: "x".repeat(r.int(1, 3000)) }));
      else if (kind === "resume") say(tool("spawn", { resume: [{ agent: finished.pop(), mandate: script(2, r.int(1, 2)) }] }));
      else if (kind === "compact") {
        // It goes on from its note: the rest of its script.
        say(bash());
        const rest = script(depth, steps - 1 - i);
        lines.push(tool("compact_and_continue", { carry: rest, ...(r.chance(0.3) ? { dir: r.pick(dirs) } : {}) }), "over");
        return lines.join("\n");
      }
    }
    if (depth && r.chance(0.2)) { lines.push(bash()); lines.push(tool("compact_and_report", { carry: "Done.", report: `Report ${token("S")}.` })); lines.push("over"); }
    else lines.push(mishap() + quick());
    return lines.join("\n");
  }
  return { script, quick, bash, token, ends };
}

// Everything a run does to a brain, and when, in order.
function plan(seed, ledger, dirs) {
  const r = random(seed);
  const s = scripts(r, ledger, dirs);
  const events = [];
  const at = () => r.int(0, length * 1000);
  const chats = r.int(1, 2);
  for (let i = 0; i < chats; i++) events.push({ at: i ? at() : 0, what: "chat", words: `Max ${s.token("X")}.\n${s.script(0, r.int(2, 5))}`, dir: r.pick(dirs) });
  for (let i = r.int(1, 5); i > 0; i--) events.push({ at: at(), what: "say", chat: r.int(0, chats - 1), words: r.chance(0.2) ? `Max ${s.token("X")}.\n${s.ends()}` : `Max ${s.token("X")}.\n${r.chance(0.6) ? s.bash() + "\n" : ""}${s.script(0, r.int(0, 2))}` });
  for (let i = r.int(0, 2); i > 0; i--) events.push({ at: at(), what: "fork", chat: r.int(0, chats - 1), words: `Max ${s.token("X")}.\n${s.script(1, r.int(0, 2))}` });
  for (let i = r.int(0, 3); i > 0; i--) events.push({ at: at(), what: r.pick(["interrupt", "halt", "pause", "stopcall", "stopcall", "unsend", "abandon"]), chat: r.int(0, chats - 1), for: r.int(500, 5000), of: r.int(0, 9) });
  for (let i = r.int(2, 9); i > 0; i--) events.push({
    // At a moment, or as something happens in the brain: so many lines into its log.
    at: at(), ...(r.chance(0.6) ? { line: r.int(30, 300) } : {}), for: r.int(200, 6000), hard: r.chance(0.3), n: r.int(0, 9),
    what: r.of([[4, "kill brain"], [4, "kill limb"], [2, "kill both"], [1, "power cut"], [2, "stop brain"], [1, "stop limb"], [2, "other build"], [1, "candidate"], [3, "cut link"], [2, "hang link"], [3, "lose limb"],
      [1, "freeze brain"], [1, "freeze limb"], [2, "sleep"], [2, "nap"], [1, "clock back"], [2, "full disk"], [2, "slow disk"]]),
  });
  events.sort((a, b) => a.at - b.at);
  return events.map((e, i) => ({ i, ...e }));
}

// ─── A brain, and what happens to it ──────────────────────────────────────

const MARK = `HARNESS_OWNER_drive_${name}_`.replace(/\W/g, "_"); // As dev/drive.mjs names it.
// The processes of the brain's: `{pid, args}` each, commands included.
function processes() {
  return fs.readdirSync("/proc").filter((d) => /^\d+$/.test(d)).flatMap((pid) => {
    try {
      if (!fs.readFileSync(`/proc/${pid}/environ`, "utf8").includes(MARK)) return [];
      return [{ pid: Number(pid), args: fs.readFileSync(`/proc/${pid}/cmdline`, "utf8").replaceAll("\0", " ").trim() }];
    } catch { return []; }
  }).filter((p) => !p.args.includes("dev/drive.mjs"));
}
const brains = () => processes().filter((p) => /harness-brain .*--db /.test(p.args));
const limbs = () => processes().filter((p) => / serve [0-9a-f]+\.\d+\.\d+/.test(p.args));
const links = () => processes().filter((p) => /harness-limb attach /.test(p.args));
const signal = (ps, s) => ps.forEach((p) => { try { process.kill(p.pid, s); } catch { /* gone */ } });

function faults(set) {
  const fd = fs.openSync(file("faults"), "r+");
  for (const [i, v] of Object.entries(set)) { const b = Buffer.alloc(8); b.writeBigInt64LE(BigInt(v)); fs.writeSync(fd, b, 0, 8, Number(i) * 8); }
  fs.closeSync(fd);
}

const env = () => ({ ...process.env, LD_PRELOAD: file("faults.so"), FAULTS: file("faults"), FAULTS_DISK: dir, FAULTS_SYNCED: `${dir}.synced`, HARNESS_BUILD: undefined });
const drive = (command, ...more) => new Promise((resolve) => {
  execFile("node", ["dev/drive.mjs", command, "--brain", name, "--allow", ".", ...more], { cwd: repo, env: env(), encoding: "utf8", timeout: 120_000 }, (e, out, err) => resolve({ ok: !e, out: out.trim(), err: err.trim() }));
});

const port = () => Number(fs.readFileSync(file("port"), "utf8"));
const act = (...what) => new Promise((resolve) => {
  execFile(path.join(build, "bin/act"), [String(port()), ...what], { encoding: "utf8", timeout: 15_000 }, (e, out, err) => resolve(e ? `failed: ${out.trim() || err.trim().split("\n").pop()}` : out.trim().split("\n").pop()));
});
function get(route) {
  return new Promise((resolve, reject) => {
    const req = http.get({ host: "127.0.0.1", port: port(), path: route, timeout: 10_000 }, (res) => {
      let body = "";
      res.setEncoding("utf8");
      res.on("data", (d) => { body += d; });
      res.on("end", () => res.statusCode === 200 ? resolve(JSON.parse(body)) : reject(new Error(`${route}: ${res.statusCode} ${body.slice(0, 200)}`)));
    });
    req.on("timeout", () => req.destroy(new Error(`${route}: no answer in 10 s`)));
    req.on("error", reject);
  });
}
const tasks = async () => Object.values((await get("/view")).rows).filter((r) => r.Task).map((r) => r.Task);

// What a power cut leaves: each file as it was last synced.
function lose() {
  const from = `${dir}.synced`;
  const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => e.isDirectory() ? walk(path.join(d, e.name)) : e.isFile() ? [path.join(d, e.name)] : []);
  for (const f of [...walk(dir)]) {
    const under = path.relative(dir, f);
    if (/(^|\/)(log|brain\.log|port|pid|bin|checked|faults|faults\.so|lock)$|\.synced|\.breaks/.test(under) || /^d\d\//.test(under)) continue;
    const copy = path.join(from, under.replaceAll("/", "%"));
    if (fs.existsSync(copy)) fs.copyFileSync(copy, f);
    else if (/-shm$/.test(f)) fs.rmSync(f);
    else fs.truncateSync(f, 0);
  }
}

async function run(seed, said) {
  await drive("down", "--wipe");
  fs.rmSync(`${dir}.synced`, { recursive: true, force: true });
  fs.mkdirSync(`${dir}.synced`, { recursive: true });
  fs.mkdirSync(dir, { recursive: true });
  const dirs = ["d1", "d2"].map(file);
  dirs.forEach((d) => fs.mkdirSync(d));
  fs.writeFileSync(file("faults"), Buffer.alloc(24));
  execFileSync("cc", ["-shared", "-fPIC", "-o", file("faults.so"), "demos/breaks/faults.c", "-ldl"], { cwd: repo });
  const ledger = file("ran.breaks");
  fs.writeFileSync(ledger, "");

  const began = Date.now();
  deadline = began + LIMIT * 1000;
  const note = (line) => { const l = `${((Date.now() - began) / 1000).toFixed(1).padStart(6)}  ${line}`; said.push(l); if (verbose) console.log(l); };
  let events = plan(seed, ledger, dirs);
  if (only) events = events.filter((e) => only.includes(e.i) || e.i === events.find((e) => e.what === "chat").i);

  let running = build;
  let life = Promise.resolve(); // One start of the brain at a time.
  const up = (...more) => { life = life.then(async () => {
    if (brains().length > 0 && !more.includes("--again")) return;
    for (let i = 0; i < 90; i++) { // As systemd does.
      const r = await drive("up", "scripted", "--build", running, "--seed-every", "20", ...more.filter((m) => m !== "--again"));
      if (r.ok) return note("the brain is up");
      note(`up failed: ${r.err.split("\n").slice(0, 3).join(" | ")}`);
      signal(brains(), "SIGKILL");
      await sleep(1000);
    }
  }); return life; };
  await up();

  const chats = [], sent = [], paused = new Set();
  const does = {
    async chat(e) {
      const title = e.words.split(".")[0];
      let id;
      // The brain may die as he sends it, before or after it has it.
      while (!(id ??= (await tasks().catch(() => [])).find((t) => t.name === title)?.id)) {
        const got = await act("chat", "chat", e.dir, e.words);
        note(`${e.i} chat: ${got}`);
        id = /^chat (\S+)/.exec(got)?.[1];
        if (!id) { await sleep(500); await up(); }
      }
      if (id) { chats.push(id); sent.push({ chat: id, words: e.words }); }
    },
    async say(e) {
      const chat = chats[e.chat % chats.length];
      if (!chat) return;
      const got = await act("say", chat, e.words);
      note(`${e.i} say to ${chat}: ${got}`);
      if (got === "included") sent.push({ chat, words: e.words });
    },
    async fork(e) {
      const chat = chats[e.chat % chats.length];
      if (!chat) return;
      const got = await act("fork", chat, e.words);
      note(`${e.i} fork ${chat}: ${got}`);
      const id = /^chat (\S+)/.exec(got)?.[1];
      if (id) { chats.push(id); sent.push({ chat: id, words: e.words, fork: true }); }
    },
    async interrupt(e) { const c = chats[e.chat % chats.length]; if (c) note(`${e.i} interrupt ${c}: ${await act("interrupt", c)}`); },
    async halt(e) {
      const c = chats[e.chat % chats.length];
      if (c) note(`${e.i} halt ${c}: ${await act("halt", c)}`);
    },
    async pause(e) {
      const c = chats[e.chat % chats.length];
      if (!c) return;
      paused.add(c);
      note(`${e.i} pause ${c}: ${await act("pause", c)}`);
      await sleep(e.for);
      note(`${e.i} resume ${c}: ${await act("resume", c)}`);
    },
    async stopcall(e) {
      const calls = (await tasks().catch(() => [])).flatMap((t) => [...t.background, ...(t.waiting?.calls ?? [])]);
      if (calls.length) { const c = calls[e.of % calls.length]; note(`${e.i} stop ${c.tool} ${c.id}: ${await act("stop", c.id)}`); }
    },
    async abandon(e) {
      const kids = (await tasks().catch(() => [])).filter((t) => t.owner && t.waiting?.kind !== "done");
      if (kids.length) { const k = kids[e.of % kids.length]; note(`${e.i} abandon ${k.name} ${k.id} in ${e.for} ms: ${await act("abandon", k.id, String(e.for))}`); }
    },
    async unsend(e) {
      const all = await tasks().catch(() => []);
      const pending = all.flatMap((t) => (t.pending ?? []).map((p) => [t.id, p.id]));
      if (pending.length) { const [t, p] = pending[e.of % pending.length]; const got = await act("unsend", t, p); note(`${e.i} unsend ${p}: ${got}`); if (got === "included") unsent.add(p); }
    },
    async "kill brain"(e) { signal(brains(), "SIGKILL"); note(`${e.i} killed the brain, up in ${e.for} ms`); await sleep(e.for); await up(); },
    async "kill limb"(e) { const l = limbs(); signal(e.hard ? l : l.slice(-1), "SIGKILL"); note(`${e.i} killed the limb${e.hard ? " and its reaper" : ""}: ${l.length}`); },
    async "kill both"(e) { signal([...brains(), ...limbs()], "SIGKILL"); note(`${e.i} killed both, up in ${e.for} ms`); await sleep(e.for); await up(); },
    async "power cut"(e) {
      life = life.then(async () => {
        for (let p; (p = processes()).length > 0;) { signal(p, "SIGKILL"); await sleep(20); }
        lose();
        note(`${e.i} power cut`);
      });
      await life; await up();
    },
    async "stop brain"(e) { signal(brains(), "SIGTERM"); note(`${e.i} asked the brain to stop`); if (e.hard) { await sleep(100); signal(brains(), "SIGTERM"); } while (brains().length) await sleep(50); await sleep(e.for / 4); await up(); },
    async "stop limb"(e) { signal(limbs(), "SIGTERM"); note(`${e.i} asked the limb to stop`); },
    async "other build"(e) { running = running === build ? other : build; note(`${e.i} onto ${path.basename(running)}`); await up("--again"); },
    async candidate(e) { running = running === build ? other : build; note(`${e.i} onto ${path.basename(running)}, as a candidate`); await up("--again", "--candidate"); },
    async "cut link"(e) { for (let i = 0; i <= (e.hard ? 3 : 0); i++) { signal(links(), "SIGKILL"); await sleep(300); } note(`${e.i} cut the link`); },
    async "hang link"(e) { const l = links(); signal(l, "SIGSTOP"); note(`${e.i} hung the link for ${e.for} ms`); await sleep(e.for); signal(l, e.hard ? "SIGKILL" : "SIGCONT"); },
    // Unreached, not dead: what is stopped meanwhile settles as unknown, and
    // then for real once the limb is back.
    async "lose limb"(e) {
      const l = limbs();
      signal(l, "SIGSTOP");
      signal(links(), "SIGKILL");
      note(`${e.i} the limb can't be reached for ${e.for} ms`);
      await sleep(500);
      const calls = (await tasks().catch(() => [])).flatMap((t) => [...t.background, ...(t.waiting?.calls ?? [])]).filter((c) => c.tool === "bash");
      if (calls.length) { const c = calls[e.n % calls.length]; note(`${e.i} stop ${c.tool} ${c.id}: ${await act("stop", c.id)}`); }
      await sleep(e.for);
      signal(l, "SIGCONT");
    },
    async "freeze brain"(e) { const b = brains(); signal(b, "SIGSTOP"); note(`${e.i} froze the brain for ${e.for} ms`); await sleep(e.for); signal(b, "SIGCONT"); },
    async "freeze limb"(e) { const b = limbs(); signal(b, "SIGSTOP"); note(`${e.i} froze the limb for ${e.for} ms`); await sleep(e.for); signal(b, "SIGCONT"); },
    async sleep(e) { const all = processes(); signal(all, "SIGSTOP"); faults({ 0: ahead += 3600_000 }); await sleep(300); signal(all, "SIGCONT"); note(`${e.i} slept an hour`); },
    // What waits has its context read again, so that it stays cached.
    async nap(e) { faults({ 0: ahead += 56 * 60_000 }); note(`${e.i} 56 minutes pass`); },
    async "clock back"(e) { faults({ 0: ahead -= e.for * (e.hard ? 5 : 1) }); note(`${e.i} the clock went back ${e.for * (e.hard ? 5 : 1)} ms`); },
    async "full disk"(e) { const long = e.for * (e.hard ? 8 : 1); const errno = e.n % 3 ? 28 : 5; faults({ 1: errno }); note(`${e.i} the disk ${errno === 5 ? "fails" : "is full"} for ${long} ms`); await sleep(long); faults({ 1: 0 }); note(`${e.i} it has room again`); },
    async "slow disk"(e) { faults({ 2: e.hard ? 1500 : 200 }); note(`${e.i} the disk is slow for ${e.for} ms`); await sleep(e.for); faults({ 2: 0 }); },
  };
  let ahead = 0, read = 0, counted = 0;
  // How many lines the brain's log has.
  const lines = () => {
    const fd = fs.openSync(file("brain.log"), "r"), b = Buffer.alloc(1 << 16);
    for (let n; (n = fs.readSync(fd, b, 0, b.length, read)) > 0; read += n) for (let i = 0; i < n; i++) counted += b[i] === 10;
    fs.closeSync(fd);
    return counted;
  };
  const unsent = new Set();

  const soon = async (e) => {
    while (Date.now() < began + 1500 + (e.line ? length * 2000 : e.at) && !(lines() >= e.line)) await sleep(e.line ? 4 : 20);
  };
  await Promise.all(events.map(async (e) => {
    await soon(e);
    try { await does[e.what](e); } catch (err) { note(`${e.i} ${e.what}: ${err.stack}`); }
  }));
  await life;
  await up();
  note("nothing more happens to it");

  // ─── What must hold ───
  const wrong = [];
  const resting = (t) => ["max", "done", "stopped"].includes(t.waiting?.kind) || t.waiting?.kind === "held";
  let last = [], settled = false;
  // It has stopped short of rest once nothing happens for longer than its
  // longest wait to try something again.
  let quiet = Date.now(), upto = 0;
  while (Date.now() - quiet < 100_000) {
    if (lines() > upto) { upto = lines(); quiet = Date.now(); }
    if (brains().length === 0) { wrong.push("the brain ended by itself"); note("the brain ended by itself"); await up(); }
    last = await tasks().catch((e) => { note(`view: ${e.message}`); return []; });
    for (const c of paused) if (last.find((t) => t.id === c)?.pause) await act("resume", c);
    if (last.length && last.every((t) => resting(t) && t.background.every((c) => c.status === "settled") && !t.pending?.length)) { settled = true; break; }
    await sleep(500);
  }
  note(settled ? `at rest: ${last.length} tasks` : "not at rest");
  await sleep(1000);
  if (!settled) note(`its processes: ${processes().map((p) => `\n          ${p.pid} ${p.args.slice(0, 200)}`).join("")}\n${spawnSync("systemctl", ["--user", "status", "harness-limb-*"], { encoding: "utf8" }).stdout}`);
  if (!settled && !last.length) wrong.push("the brain has no chat");
  if (!settled) for (const t of last.filter((t) => !resting(t) || t.background.length || t.pending?.length)) wrong.push(`stuck: ${t.id} ${t.name.slice(0, 30)}: ${JSON.stringify(t.waiting)} trouble ${JSON.stringify(t.trouble)} background ${JSON.stringify(t.background.map((c) => [c.id, c.tool, c.status]))} pending ${JSON.stringify(t.pending)}`);
  for (const t of last) if (t.outcome?.kind === "failed" && !/scripted: no|context filled again|safety filter|could not read/.test(t.outcome.reason)) wrong.push(`failed: ${t.id} ${t.name.slice(0, 30)}: ${JSON.stringify(t.outcome)}`);

  const audited = spawnSync(path.join(running, "bin/harness-brain"), ["--audit", file("brain.sqlite")], { encoding: "utf8", env: env() });
  const verdict = `${audited.stdout}${audited.stderr}`.trim();
  note(`audit: ${verdict.slice(0, 300)}`);
  if (!verdict.includes("equal: ") || verdict.includes("not equal: ")) if (!verdict.includes("compared nothing")) wrong.push(`audit: ${verdict.slice(0, 1500)}`);

  records(wrong, sent, unsent, fs.readFileSync(ledger, "utf8"), settled);

  const others = () => processes().filter((p) => ![...brains(), ...limbs(), ...links()].some((q) => q.pid === p.pid));
  // The limb asks after the keyring now and then, for 5 s at most.
  const left = others();
  if (left.length) { await sleep(6000); const still = others(); left.splice(0, left.length, ...left.filter((p) => still.some((q) => q.pid === p.pid))); }
  if (settled && left.length) wrong.push(...left.map((p) => `left running: ${p.pid} ${p.args.slice(0, 200)}`));
  if (limbs().length > 2) wrong.push(`more than one limb: ${limbs().map((l) => l.pid)}`);
  const down = await drive("down");
  if (!down.ok) wrong.push(...down.err.split("\n").filter((l) => /^(left behind|defunct)/.test(l)));
  if (settled && wrong.reached) for (const at of ["calls/started", "workspace/running"]) {
    for (const limb of fs.readdirSync(file("state/harness/limbs"))) {
      const d = file(`state/harness/limbs/${limb}/${at}`);
      if (fs.existsSync(d)) for (const f of fs.readdirSync(d)) wrong.push(`left on disk: ${at}/${f}`);
    }
  }
  const log = fs.readFileSync(file("brain.log"), "utf8").split("\n");
  const kinds = new Map();
  log.forEach((text, i) => { const c = classify(text, log[i + 1]); if (c?.kind) { const k = `${c.kind}: ${c.signature}`; kinds.set(k, (kinds.get(k) ?? 0) + 1); if (c.kind === "panic" || (c.kind === "refusal" && !text.includes("scripted: no"))) wrong.push(`${c.kind}: ${c.example.slice(0, 400)}`); } });
  return { wrong, kinds, events: events.map((e) => `${e.i} ${e.at} ${e.what}`) };
}

// What the brain's records say of its calls and deliveries, against what ran.
function records(wrong, sent, unsent, ledger, settled) {
  const db = new DatabaseSync(file("brain.sqlite"), { readOnly: true });
  const ok = db.prepare("PRAGMA integrity_check").all();
  if (ok.length !== 1 || ok[0].integrity_check !== "ok") wrong.push(`the database: ${JSON.stringify(ok).slice(0, 300)}`);
  const value = (id) => { const row = db.prepare("SELECT bytes FROM value WHERE id = ?").get(Buffer.from(id, "hex")); return row ? Buffer.from(row.bytes).toString("utf8") : undefined; };
  const me = db.prepare("SELECT replica FROM meta").get().replica;
  const calls = new Map(), deliveries = new Map(), requests = new Map();
  const refused = [], back = new Set(), halted = new Set(); // A chat Max stopped, or that waits for him because it could not go on, hears nothing until he writes, and an agent stopped, failed or out of time nothing more.
  const all = db.prepare("SELECT replica, n, record FROM record ORDER BY n").all().map((r) => ({ replica: r.replica, n: r.n, clock: JSON.parse(r.record).clock, what: JSON.parse(r.record).what }));
  const by = new Map(all.map((r) => [`${r.replica}.${r.n}`, r]));
  const facts = [], forks = new Map();
  for (const r of all.filter((r) => r.replica === me)) {
    if (r.what.Said) facts.push(...r.what.Said.facts.map((f, i) => ({ f, id: `${me}.${r.n}.${i}`, clock: r.clock })));
    else if (r.what.Included) {
      const of = r.what.Included.of ?? r.what.Included.record ?? r.what.Included;
      const why = r.what.Included.refused;
      const theirs = by.get(typeof of === "string" ? of : JSON.stringify(of));
      if (why) refused.push(`${JSON.stringify(of)}: ${JSON.stringify(why)}`);
      else if (theirs?.what.Said) facts.push(...theirs.what.Said.facts.map((f, i) => ({ f, id: `${theirs.replica}.${theirs.n}.${i}`, clock: r.clock })));
    }
  }
  for (const { f, id, clock } of facts) {
    const made = f.Task?.[1].Created;
    if (made?.origin.Fork && !made.by) forks.set(f.Task[0], { of: made.origin.Fork.from, name: made.name, words: value(made.mandate.text), told: 0 });
    if (f.Call) {
      const [call, e] = f.Call;
      const c = calls.get(call) ?? calls.set(call, { settled: [] }).get(call);
      if (e.Made) c.made = e.Made;
      if (e.Settled !== undefined) c.settled.push(e.Settled);
    }
    if (f.Delivery) deliveries.set(id, { ...f.Delivery, heard: [] });
    // A limb out of reach at rest tidies its marks once it is back.
    if (f.Reach) wrong.reached = Boolean(f.Reach.reach.Connected);
    if (f.Task?.[1].Moved?.Back) back.add(f.Task[0]);
    if (f.Task?.[1].Drain === "Halt" || f.Task?.[1].Drain?.Abandon || f.Task?.[1].Drain?.Fail || f.Task?.[1] === "Expired" || f.Task?.[1].Stuck) halted.add(f.Task[0]);
    if (f.ModelCall) {
      const [q, e] = f.ModelCall;
      if (e.Sent) requests.set(q, { sent: e.Sent, read: clock });
      if (e.Refreshed) {
        const q1 = requests.get(q), age = (clock - q1.read) / 60_000;
        if (!(age >= 55 && age < 60)) wrong.push(`read again to stay cached after ${age.toFixed(1)} min: ${q}`);
        q1.read = clock;
        wrong.kept = (wrong.kept ?? 0) + 1;
      }
      if (e.Ended) requests.get(q).ended = e.Ended;
    }
  }
  const outcome = (o) => typeof o === "string" ? o : Object.keys(o)[0];
  for (const [id, c] of calls) {
    if (settled && c.settled.length === 0) wrong.push(`never settled: call ${id} ${c.made?.tool}`);
    if (c.settled.length > 1 && outcome(c.settled[0]) !== "Unknown") wrong.push(`settled twice: ${id} ${c.settled.map(outcome)}`);
    if (c.settled.length > 1) wrong.late = (wrong.late ?? 0) + 1;
  }
  const count = (what) => { const n = new Map(); for (const [, w, t] of ledger.matchAll(/^(\w+) (\S+)$/gm)) if (w === what) n.set(t, (n.get(t) ?? 0) + 1); return n; };
  const starts = count("start");
  const asked = new Map();
  for (const [id, c] of calls) {
    if (c.made?.tool !== "bash") continue;
    const input = JSON.parse(value(c.made.input) ?? "{}");
    const t = /echo start (C\d+)/.exec(input.command)?.[1];
    // One for the background only starts the call that runs it.
    if (!t || input.background) continue;
    // A script starts again in an agent a safety filter sent back.
    asked.set(t, (asked.get(t) ?? 0) + 1);
    const how = c.settled.map(outcome).at(-1);
    if (how === "Completed" && !starts.has(t)) wrong.push(`said to have run, and did not: ${t} call ${id}`);
    wrong.calls = (wrong.calls ?? 0) + 1;
    if (how === "Unknown") wrong.unknown = (wrong.unknown ?? 0) + 1;
  }
  for (const [t, n] of starts) if (n > (asked.get(t) ?? 0)) wrong.push(`asked for ${asked.get(t) ?? 0} times, ran ${n}: ${t}`);
  wrong.requests = requests.size;
  wrong.facts = facts.length;
  wrong.refused = refused;
  wrong.deliveries = deliveries;
  const unanswered = new Map();
  for (const [q, { sent: s, ended }] of requests) {
    if (settled && !ended) wrong.push(`a request with no end: ${q}`);
    // One sent again after a request nothing answered goes on from what that said.
    s.hears = [...(unanswered.get(`${s.task} ${s.base}`) ?? []), ...(s.renders ?? []).flatMap(({ from }) => from.Delivery ?? [])];
    if (!ended?.ending?.Responded) { unanswered.set(`${s.task} ${s.breakpoints.at(-1)}`, s.hears); continue; }
    for (const id of s.hears) deliveries.get(id)?.heard.push(q);
    const said = s.appends.map((a) => value(a.content)).join("");
    for (const f of forks.values()) if (f.of === s.task && said.includes(`Max forked this chat`) && said.includes(`as \`${f.name}\`, for what`)) f.told++;
  }
  for (const [id, d] of deliveries) {
    // One sent back by a safety filter hears again what went.
    if (d.heard.length > 1 && !back.has(d.to)) wrong.push(`heard ${d.heard.length} times: delivery ${id} in ${d.heard}`);
    if (settled && d.heard.length === 0 && !unsent.has(id) && !halted.has(d.to)) wrong.push(`never heard: delivery ${id} to ${d.to ?? d.task}: ${JSON.stringify(d).slice(0, 300)}`);
  }
  for (const [id, f] of forks) if (f.told > 1 && !back.has(f.of)) wrong.push(`its source was told ${f.told} times: fork ${id}`);
  wrong.forks = forks.size;
  for (const s of sent) {
    if (s.fork) { const n = [...forks.values()].filter((f) => f.words === s.words).length; if (n !== 1) wrong.push(`${n} forks from one press: ${s.chat}`); }
    const t = /Max (X\d+)\./.exec(s.words)[1];
    const rows = db.prepare("SELECT count(*) AS n FROM value WHERE instr(bytes, ?) > 0").get(Buffer.from(`Max ${t}.`));
    if (!rows.n) wrong.push(`Max's words are gone: ${t}`);
  }
  db.close();
}

builds();
let bad = 0;
const signatures = new Map();
for (let seed = Number(first ?? 1); seed < Number(first ?? 1) + Number(count); seed++) {
  const started = Date.now();
  const said = [];
  const { wrong, kinds, events } = await run(seed, said).catch(async (e) => {
    await drive("down");
    return { wrong: [`${e.stack}\n     It was at:\n${said.slice(-8).join("\n")}`], kinds: new Map(), events: [] };
  });
  const facts = `${wrong.facts ?? 0} facts, ${wrong.calls ?? 0} commands (${wrong.unknown ?? 0} unknown, ${wrong.late ?? 0} late), ${wrong.requests ?? 0} requests, ${wrong.refused?.length ?? 0} refused, ${wrong.forks ?? 0} forks, ${wrong.kept ?? 0} kept cached`;
  console.log(`${wrong.length ? "FAIL" : "ok  "} seed ${seed}: ${facts}, ${((Date.now() - started) / 1000).toFixed(0)} s; ${events.filter((e) => !/ (chat|say)$/.test(e)).map((e) => e.split(" ").slice(2).join(" ")).join(", ")}`);
  for (const [k, n] of kinds) signatures.set(k, (signatures.get(k) ?? 0) + n);
  if (wrong.length) {
    bad++;
    fs.writeFileSync(file("run.txt"), `${said.join("\n")}\n`);
    for (const w of [...new Set(wrong)].slice(0, 12)) console.log(`     ${w}`);
    const kept = `${dir}-${seed}`;
    fs.rmSync(kept, { recursive: true, force: true });
    fs.cpSync(dir, kept, { recursive: true, filter: (f) => !fs.lstatSync(f).isSocket() });
    if (count === "1") console.log(`${events.join("\n")}\n${said.join("\n")}`);
  }
}
console.log(`${bad} of ${count} failed. What the logs said:`);
for (const [k, n] of [...signatures].sort((a, b) => b[1] - a[1])) console.log(`${String(n).padStart(6)}  ${k}`);
await drive("down", "--wipe");
for (const at of [build, other, `${dir}.synced`]) fs.rmSync(at, { recursive: true, force: true });
process.exit(bad ? 1 : 0);
