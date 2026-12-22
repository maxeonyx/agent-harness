#!/usr/bin/env node
// Files and the shell are two tool sets, so an orchestrator works on files
// and starts agents that hold the shell it doesn't.
//
//   node demos/shell/shell.mjs [--before DIR]
//
// `--before`, a stored build from before the split (one under ~/.local/share/agent-harness/builds), begins an
// orchestrator on it with a command running. On this build the command runs on, its `bash` works until it compacts, and
// then it holds none. At the end the brain goes back to that build, and the chats begun on this one carry on.
//
// Free (scripted), about 2 min; it leaves the brain up: end it with `node dev/drive.mjs down --brain shell`.

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");
const at = join(repo, ".drive.ignore/shell");
const run = (command, args, cwd) => execFileSync(command, args, { cwd, encoding: "utf8" }).trim();
const drive = (command, ...args) => run("node", ["dev/drive.mjs", command, "--brain", "shell", ...args], repo);
const tool = (name, input = {}) => `tool ${name} ${JSON.stringify(input)}`;
const before = process.argv[process.argv.indexOf("--before") + 1 || process.argv.length];

const port = () => readFileSync(join(at, "port"), "utf8").trim();
const get = async (path) => (await fetch(`http://127.0.0.1:${port()}${path}`)).json();
const read = async (chat) => (await get(`/context/${chat}?after=`)).entries;
const text = (content) => (typeof content === "string" ? content : content.map((c) => c.text ?? "").join("\n"));
// What the chat's calls came to, in order.
const results = async (chat) => (await read(chat)).flatMap((e) => (e.content ? JSON.parse(e.content) : []))
  .filter((b) => b.type === "tool_result").map((b) => text(b.content).replace(/\n\[call-\w+\]$/, ""));
const holds = async (chat) => (await get(`/value/${(await read(chat))[0].tools.value}`)).map((t) => t.name);
let failed = false;
function check(what, passed, said) {
  console.log(`${passed ? "ok  " : "FAIL"}  ${what}${passed ? "" : `: ${said}`}`);
  failed ||= !passed;
}
// Say `lines` to `chat`, and give what the calls in them came to.
async function say(chat, ...lines) {
  const had = (await results(chat)).length;
  drive("say", chat, lines.join("\n"));
  drive("settle", chat);
  return (await results(chat)).slice(had);
}
// Another build takes over, with the limb and its commands running on.
const relaunch = (...args) => {
  process.kill(Number(readFileSync(join(at, "pid"), "utf8")), "SIGKILL");
  drive("up", ...args);
};
const start = (role, words) => {
  const chat = drive("chat", role, dir, words);
  drive("settle", chat);
  return chat;
};
const bash = (command, more = {}) => tool("bash", { command, ...more });
const files = ["edit", "read", "run", "write"];

const dir = join(at, "dir");
drive("down", "--wipe");
rmSync(dir, { recursive: true, force: true });
mkdirSync(join(dir, "origin"), { recursive: true });
writeFileSync(join(dir, "origin/AGENTS.md"), "Say what you built.\n");
const git = (...args) => run("git", ["-c", "user.name=Demo", "-c", "user.email=demo@localhost", ...args], join(dir, "origin"));
git("init", "-q", "-b", "main");
git("add", "AGENTS.md");
git("commit", "-qm", "Begin");
writeFileSync(join(dir, "big.log"), Array.from({ length: 200000 }, (_, n) => `${n} ${n === 150000 ? "ERROR the hull leaks" : "all is well"}\n`).join(""));

let old;
if (before) {
  drive("up", "--build", before);
  old = start("orchestrator", "Begin on the build before.\nsay Begun.");
  drive("say", old, bash("sleep 45; echo it ran on", { background: "long" }));
  relaunch();
} else drive("up");

if (old) {
  console.log("== an orchestrator from the build before the split");
  const now = (await say(old, bash("echo still here"))).at(-1);
  check("its bash works", now.startsWith("still here"), now);
  const [long] = await say(old, tool("wait", { on: ["long"] }));
  check("its command that was running runs on, onto this build", long.includes("it ran on"), long);
  await say(old, tool("compact_and_continue", { carry: "say Compacted." }));
  const names = await holds(old);
  check("once it compacts it has files and no shell", !names.includes("bash") && files.every((n) => names.includes(n)), names.join(" "));
}

console.log("\n== a new orchestrator");
const chat = start("orchestrator", "Begin.\nsay Begun.");
const names = await holds(chat);
check("it holds files and `run`", files.every((n) => names.includes(n)), names.join(" "));
check("it holds no bash", !names.includes("bash"), names.join(" "));
const [root] = await read(chat);
const system = text(await get(`/value/${root.system.value}`));
const told = system.split("\n").filter((l) => l.includes("`bash`") && l.includes("shell"));
check("nothing tells it how to use one", told.length === 0, told.join("\n"));
const [wrote, found, none, direct] = await say(
  chat,
  tool("write", { path: "plan.md", content: "# Plan\n" }),
  tool("run", { program: 'return (await read({ path: "big.log" })).split("\\n").filter((l) => l.includes("ERROR"))' }),
  tool("run", { program: 'return typeof bash' }),
  bash("echo no"),
);
check("it writes a file", !wrote.includes("failed") && existsSync(join(dir, "plan.md")), wrote);
check("a program finds one line in a log of 200,000", found.includes("150000 ERROR the hull leaks") && found.length < 200, found.slice(0, 300));
check("a program has no bash either", none === "undefined", none);
check("a call of bash is refused", !direct.startsWith("no"), direct);

const mandate = `${bash(`git clone -q ${join(dir, "origin")} . && ls -A && git log --oneline`)} ${tool("read", { path: "AGENTS.md" })}\nsay Built.`;
await say(chat, tool("spawn", { start: { engineer: [{ name: "builder", dir: "clones/builder", mandate }] } }));
const child = drive("log", chat).match(/child (\S+) "builder"/)?.[1];
const [cloned, rules] = child ? await results(child) : ["no child", ""];
check("its engineer clones into a directory that wasn't there", cloned.includes("AGENTS.md") && cloned.includes("Begin"), cloned);
check("and reads the clone's AGENTS.md", rules.includes("Say what you built"), rules);

if (before) {
  console.log("\n== back on the build before");
  const other = start("chat", "Begin.\nsay Begun.");
  drive("say", other, bash("sleep 45; echo it came back", { background: "back" }));
  relaunch("--build", before);
  const here = (await say(other, bash("echo here"))).at(-1);
  check("a chat begun on this build keeps its bash", here.startsWith("here"), here);
  const [back] = await say(other, tool("wait", { on: ["back"] }));
  check("its command runs on", back.includes("it came back"), back);
  const [plan] = await say(chat, tool("read", { path: "plan.md" }));
  check("the orchestrator still reads its files", plan.includes("# Plan"), plan);
  relaunch();
  const [again] = await say(other, bash("echo and here"));
  check("and forward again, its bash works", again.startsWith("and here"), again);
}
console.log(`\nOpen http://localhost:${port()}; end it with: node dev/drive.mjs down --brain shell`);
process.exit(failed ? 1 : 0);
