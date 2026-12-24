#!/usr/bin/env node
// Files and the shell are two tool sets, so an orchestrator works on files
// and starts agents that hold the shell it doesn't.
//
// Free (scripted), under 1 min; it leaves the brain up.

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { brain, check, end, tool, words } from "../chat.mjs";

const { dir, drive, port, get, entries, results, tools, start, say } = brain("shell");
const bash = (command, more = {}) => tool("bash", { command, ...more });
const files = ["read", "run", "write"];

mkdirSync(join(dir, "origin"), { recursive: true });
writeFileSync(join(dir, "origin/AGENTS.md"), "Say what you built.\n");
const git = (...args) => execFileSync("git", ["-c", "user.name=Demo", "-c", "user.email=demo@localhost", ...args], { cwd: join(dir, "origin") });
git("init", "-q", "-b", "main");
git("add", "AGENTS.md");
git("commit", "-qm", "Begin");
writeFileSync(join(dir, "big.log"), Array.from({ length: 200000 }, (_, n) => `${n} ${n === 150000 ? "ERROR the hull leaks" : "all is well"}\n`).join(""));

const chat = start("orchestrator", dir, "Begin.\nsay Begun.");
const names = (await tools(chat)).map((t) => t.name);
check("it holds files and `run`", files.every((n) => names.includes(n)), names.join(" "));
check("it holds no bash", !names.includes("bash"), names.join(" "));
const [root] = await entries(chat);
const system = (await get(`/value/${root.system.value}`)).map(words).join("\n");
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
check("a program has no bash either", none.startsWith("undefined\n"), none);
check("a call of bash is refused", !direct.startsWith("no"), direct);

const mandate = `${bash(`git clone -q ${join(dir, "origin")} . && ls -A && git log --oneline`)} ${tool("read", { path: "AGENTS.md" })}\nsay Built.`;
await say(chat, tool("spawn", { start: { engineer: [{ name: "builder", dir: "clones/builder", mandate }] } }));
const child = drive("log", chat).match(/child (\S+) "builder"/)?.[1];
const [cloned, rules] = child ? await results(child) : ["no child", ""];
check("its engineer clones into a directory that wasn't there", cloned.includes("AGENTS.md") && cloned.includes("Begin"), cloned);
check("and reads the clone's AGENTS.md", rules.includes("Say what you built"), rules);

console.log(`\nOpen http://localhost:${port()}`);
end();
