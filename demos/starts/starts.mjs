#!/usr/bin/env node
// Where an agent starts, and on what. A chat clones a repo and starts an
// engineer in the clone in one response: the engineer starts once the clone
// is whole, on the clone's `AGENTS.md`, while a fork written beside it starts
// at once. An `AGENTS.md` edited while nobody works in its directory, or
// while a chat idles there, reaches the next agent to start there. A chat
// moves into a copy made in the response that asks for the move.
//
// Free (scripted), about 30 s; it leaves the brain up.

import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");
const at = join(repo, ".drive.ignore/starts");
const run = (command, args, cwd = repo) => execFileSync(command, args, { cwd, encoding: "utf8" }).trim();
const drive = (command, ...args) => run("node", ["dev/drive.mjs", command, "--brain", "starts", ...args]);
// A scripted tool use of `name`.
const tool = (name, input) => `tool ${name} ${JSON.stringify(input)}`;
const bash = (command) => tool("bash", { command });

drive("down", "--wipe");
drive("up");
const port = readFileSync(join(at, "port"), "utf8").trim();
const dirs = join(at, "dirs");
const origin = join(dirs, "origin");
rmSync(dirs, { recursive: true, force: true });
mkdirSync(origin, { recursive: true });
const rules = (dir, text) => writeFileSync(join(dir, "AGENTS.md"), `${text}\n`);
rules(origin, "Rule one.");
run("git", ["init", "-q"], origin);
run("git", ["add", "AGENTS.md"], origin);
run("git", ["-c", "user.name=demo", "-c", "user.email=demo@localhost", "commit", "-qm", "One rule"], origin);

const get = async (path) => (await fetch(`http://127.0.0.1:${port}${path}`)).json();
async function named(name) {
  const { rows } = await get("/view");
  return Object.values(rows).map((r) => r.Task).find((t) => t?.name === name);
}
// Everything `chat`'s context holds, with the instructions its root opens with.
async function context(chat) {
  const read = await get(`/context/${chat}?after=`);
  const root = await fetch(`http://127.0.0.1:${port}/value/${read.entries[0].system.value}`);
  return await root.text() + JSON.stringify(read);
}
let failed = false;
function check(what, passed) {
  console.log(`${passed ? "ok  " : "FAIL"}  ${what}`);
  failed ||= !passed;
}
function chat(role, dir, words) {
  const id = drive("chat", role, dir, words);
  drive("settle", id);
  return id;
}

const clone = join(dirs, "clone");
const starter = chat("chat", dirs, [
  bash("sleep 3; git clone -q origin clone; date +cloned=%s%N"),
  tool("spawn", {
    start: { engineer: [{ name: "cloned", dir: "clone", mandate: `${bash("ls -A; date +%s%N")}\nsay Built.` }] },
    fork: [{ name: "beside", mandate: `${bash("date +beside=%s%N")}\nsay Looked.` }],
  }),
].join(" "));
const engineer = (await named("cloned")).id;
const time = (text, what) => BigInt(text.match(new RegExp(`${what}=(\\d+)`))?.[1] ?? 0);
const [said, beside] = [await context(starter), await context((await named("beside")).id)];
check("an engineer started beside the clone it works in starts on the clone's AGENTS.md", (await context(engineer)).includes("Rule one."));
check("and a fork written beside it ran before the clone was made", time(beside, "beside") > 0n && time(beside, "beside") < time(said, "cloned"));

rules(clone, "Rule two, written while nobody worked here.");
const second = chat("engineer", clone, "say Here.");
check("an AGENTS.md edited while nobody works there reaches the next agent", (await context(second)).includes("Rule two"));

rules(clone, "Rule three, written beside an idle chat.");
await new Promise((r) => setTimeout(r, 3000));
const third = chat("engineer", clone, "say Here too.");
check("and so does one edited beside an idle chat", (await context(third)).includes("Rule three"));

const mover = chat("engineer", dirs, `${bash("sleep 2; cp -r origin copy")} ${tool("compact_and_continue", { dir: "copy", carry: `${bash("ls -A")}\nsay Moved.` })}`);
const moved = await context(mover);
check("a chat moves into a copy made in the same response", moved.includes("Rule one.") && moved.includes("AGENTS.md"));

console.log(`\nOpen http://localhost:${port}/#${starter}`);
process.exit(failed ? 1 : 0);
