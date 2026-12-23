#!/usr/bin/env node
// Values that last from one `run` to the next. A chat on the scripted model
// keeps a file's rows and a helper without being shown them, and a later
// program uses both. What is kept outlives a program that fails after it, a
// kill -9 of the brain between programs, and one while a program that kept
// something still runs. A fork starts with what its source had, and neither
// sees the other's later. A compaction starts with nothing, but for what a
// `run` beside it keeps again. What can't be saved, or is too much, fails
// where it was kept. Each result is printed as its agent is shown it, and a
// line says whether it was right. It leaves the test brain `run-keep` running.

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");
const at = join(repo, ".drive.ignore/run-keep");
const dir = join(at, "dir");
const drive = (command, ...args) =>
  execFileSync("node", ["dev/drive.mjs", command, "--brain", "run-keep", ...args], { cwd: repo, encoding: "utf8" }).trim();
const tool = (name, input = {}) => `tool ${name} ${JSON.stringify(input)}`;
const run = (program) => tool("run", { program });

drive("down", "--wipe");
drive("up");
mkdirSync(dir, { recursive: true });
writeFileSync(join(dir, "rows.txt"), Array.from({ length: 2000 }, (_, i) => `row ${i + 1}, secret ${(i + 1) * 7}\n`).join(""));

let failed = false;
function check(what, passed) {
  console.log(`${passed ? "ok  " : "FAIL"}  ${what}`);
  failed ||= !passed;
}
function relaunch(when) {
  process.kill(Number(readFileSync(join(at, "pid"), "utf8")), "SIGKILL");
  drive("up");
  console.log(`--    killed the brain and relaunched it, ${when}`);
}
// The text of each block the last message to the task's agent holds.
async function shown(task) {
  drive("settle", task);
  const port = readFileSync(join(at, "port"), "utf8").trim();
  const read = await (await fetch(`http://127.0.0.1:${port}/context/${task}?after=`)).json();
  const theirs = read.entries.filter((e) => e.role === "user" && e.content);
  return theirs.map((e) => JSON.parse(e.content).map((b) => b.type === "tool_result" ? b.content.map((c) => c.text ?? "").join("\n") : b.text ?? "").join("\n"));
}
// Have the chat do `script`, and print what its agent is shown for it.
let messages = 0;
async function does(script) {
  drive("say", chat, script);
  return await saw();
}
async function saw() {
  const all = await shown(chat);
  if (all.length < messages) messages = 0;
  const news = all.slice(messages).join("\n").split("\n").filter((l) => !l.startsWith("tool ") && !l.startsWith("[harness] Max wrote")).join("\n");
  messages = all.length;
  console.log(news.replace(/^/gm, "      ").slice(0, 2500));
  return news;
}
// How many bytes the stored values that hold this take.
function stored(words) {
  const db = new DatabaseSync(join(at, "brain.sqlite"), { readOnly: true });
  return db.prepare("SELECT total(length(bytes)) AS n FROM value WHERE instr(bytes, ?)").get(words).n;
}

const swap = "const swap = (text, old, now) => { const parts = text.split(old); if (parts.length !== 2) throw Error(`${parts.length - 1} matches: ${old}`); return parts.join(now); };";
const chat = drive("chat", "chat", dir, run(`${swap} const rows = (await read({ path: "rows.txt" })).trim().split("\\n"); await keep({ rows, swap });`));
let news = await saw();
check("a program that returns nothing says what it kept, and doesn't show it", /Kept: rows \(\d+ KiB\), swap \(\d+ B\)\./.test(news) && !news.includes("secret"));

news = await does(run('const { rows, swap } = await kept(); await write({ path: "one.txt", content: swap(rows[41], "secret", "answer") }); return rows.length;'));
check("a later program uses the rows and the helper", news.includes("2000") && readFileSync(join(dir, "one.txt"), "utf8") === "row 42, answer 294");

const before = stored("secret 1239");
news = await does(run('await keep({ ...await kept(), count: 3 }); throw Error("it broke later");'));
check("what a program that fails had kept is kept", news.includes("it broke later") && news.includes("count (1 B)"));
check(`rows passed on are not stored again (${before} bytes)`, before > 0 && stored("secret 1239") === before);

relaunch("between two programs");
drive("say", chat, run('const { count, rows } = await kept(); await keep({ rows, during: count + 1 }); await bash({ command: "echo began >> began.txt; sleep 4" }); return (await kept()).during;'));
while (!existsSync(join(dir, "began.txt"))) await sleep(100);
relaunch("while a program that kept something runs");
news = await saw();
check("both kept what they had, and what was dropped is named", news.includes("No longer kept: swap, count.") && /^4$/m.test(news) && readFileSync(join(dir, "began.txt"), "utf8") === "began\n");

news = await does([
  tool("spawn", { background: "helper", fork: [{ name: "helper", mandate: `${run('await bash({ command: "sleep 2" }); const had = Object.keys(await kept()); await write({ path: "had.txt", content: had.join() }); await keep({ theirs: 1 });')}\nsay The helper is done.` }] }),
  run("await keep({ mine: 1 });"),
  tool("wait"),
  run("return Object.keys(await kept());"),
].join("\n"));
check("a fork has what its source had when it began, not what that kept later", readFileSync(join(dir, "had.txt"), "utf8") === "rows,during" && news.includes("The helper is done."));
check("and its source never has what the fork kept", news.includes('["mine"]'));

news = await does(tool("compact_and_report"));
check("an agent about to compact is told what it keeps", news.includes("Your programs have kept mine (1 B)."));
news = await does(`${run("const { mine } = await kept(); await keep({ mine, again: () => mine });")} ${tool("compact_and_report", { carry: "Nothing.", report: "Compacted, keeping some." })}`);
check("a compaction brings what a `run` beside it keeps again", news.includes("Kept: mine (1 B), again (") && !news.includes("is gone"));
news = await does(run("const { mine, again } = await kept(); console.log(mine); return again();"));
check("a kept function that uses a variable outside itself says so", news.includes("mine is not defined") && news.includes("A kept function is only its source"));
await does(tool("compact_and_report"));
news = await does(tool("compact_and_report", { carry: "Nothing.", report: "Compacted, keeping none." }));
check("a compaction names what it dropped", news.includes("What your programs had kept is gone: mine, again."));
news = await does(run("const { mine } = await kept();"));
check("and nothing is left", news.includes("`mine` isn't kept. Nothing is, in this context."));

news = await does(run('await keep({ small: 1, big: "x".repeat(5 << 20) });'));
check("too much fails, saying what is large", news.includes("Largest first: big (5.00 MiB), small (1 B)."));
news = await does(run('await keep({ small: 1, big: "x".repeat(5 << 20) }, { more: true }); return (await kept()).big.length;'));
check("more, on purpose", news.includes("5242880"));
news = await does(run('await keep({ page: { parts: [1, read({ path: "one.txt" })] } });'));
check("what can't be saved is named", news.includes("`page.parts[1]` is a promise: `await` it first."));
news = await does(tool("keep", { a: 1 }));
check("only a program can keep", news.includes("`keep` is a function in a `run` program."));
process.exit(failed ? 1 : 0);
