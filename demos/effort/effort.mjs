#!/usr/bin/env node
// An agent changes its own effort partway through a chat, and what each
// response then ran at, as the page shows it. A chat lowers its effort in the
// middle of a turn and raises it in the next, with one request between two
// changes; a fork it starts at another level runs at that one from its first
// response, and changes it itself. Max moves the chat back to before the
// changes, and the level it has now is told to it again. He then picks a level
// from the menu, and the chat may no longer change it on its own. What it reads
// of its settings, and what it is told when a write is refused, is printed.
//
// The scripted model refuses a request the provider would, so each change
// here is also one the provider takes in that place. That the provider's
// cache survives it only a real model shows: `cached` in the page's numbers.
//
// Free (scripted), about 20 s; it leaves the brain up: open the link to see
// how the page draws it.

import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");
const at = join(repo, ".drive.ignore/effort");
const run = (file, ...args) => execFileSync(file, args, { cwd: repo, encoding: "utf8" }).trim();
const drive = (command, ...args) => run("node", "dev/drive.mjs", command, "--brain", "effort", ...args);
const act = (...args) => drive("act", ...args);
// A scripted line that calls `name`.
const tool = (name, input) => `tool ${name} ${JSON.stringify({ ...input, summary: name })}`;
const set = (key, content, more) => tool("write", { path: `settings:${key}`, content, ...more });
const read = (key) => tool("read", { path: `settings:${key}` });
const look = tool("bash", { command: "date" });

drive("down", "--wipe");
drive("up");
const dir = join(at, "dir");
mkdirSync(dir, { recursive: true });
const port = readFileSync(join(at, "port"), "utf8").trim();
const get = async (path) => (await fetch(`http://127.0.0.1:${port}${path}`)).json();

const entries = async (chat) => (await get(`/context/${chat}?after=`)).entries;
const text = (e) => JSON.parse(e.content ?? "[]").map((b) => b.type === "tool_result" ? b.content.map((c) => c.text ?? "").join("\n") : b.text ?? "").join("\n");
// The level each response ran at, in order.
const levels = async (chat) => (await entries(chat)).filter((e) => e.role === "assistant").map((e) => e.response?.effort).join(" ");
const told = async (chat) => (await entries(chat)).filter((e) => e.role === "user").flatMap((e) => text(e).match(/Your effort is now `\w+`/g) ?? []).length;
let failed = false;
function check(what, got, wanted) {
  const passed = got === wanted;
  console.log(`${passed ? "ok  " : "FAIL"}  ${what}: ${got}${passed ? "" : `, not ${wanted}`}`);
  failed ||= !passed;
}

const chat = drive("chat", "engineer", dir, "Hello.\nsay Hello.");
drive("settle", chat);
const before = (await entries(chat)).at(-1).id;
drive("say", chat, `Tidy up.
${look}
${set("effort", "low")}
${look}
say Tidied.`);
drive("settle", chat);
check("lowered mid-turn, from the next response", await levels(chat), "medium medium medium low low");

console.log(`      its call answered: ${(await entries(chat)).map(text).join("\n").match(/Your effort was .*/)?.[0]}`);

drive("say", chat, `Now decide.
${set("effort", "high")} ${set("", '{"effort": "xhigh"}')}
${set("effort", '"xhigh"')}
say Decided.`);
drive("settle", chat);
check("two changes before one request are one, and the level it has is none", await levels(chat), "medium medium medium low low low xhigh xhigh");
check("it was told of each change once", await told(chat), 2);

drive("say", chat, `Fork at another level.
${tool("spawn", { fork: [{ name: "kid", effort: "low", mandate: `Look.\n${look}\n${set("effort", "high")}\nsay Looked.` }] })}
say Forked.`);
drive("settle", chat);
const kid = Object.values((await get("/view")).rows).find((r) => r.Task?.name === "kid").Task.id;
check("a fork runs at its own level, and changes it", (await levels(kid)).split(" ").slice(-3).join(" "), "low low high");

// Reading and writing them: each line's answer, or why it was refused.
const calls = [
  read(""), read("effort"), read("colour"),
  set("", '{"name": "Fix the login timeout", "effort": "low"}'),
  set("", '{"effort": "high", "model": "claude-haiku-5"}'), set("role", "chat"), set("effort", "fast"), set("", "low"),
  tool("run", { program: `const all = JSON.parse(await read({ path: "settings:" }));
await write({ path: "settings:", content: JSON.stringify(all) });
await write({ path: "settings:effort", content: "xhigh" });
return [all.name, await read({ path: "settings:effort" })];` }),
];
const start = (await entries(chat)).length;
drive("say", chat, `Settings.\n${calls.join("\n")}\nsay Set.`);
drive("settle", chat);
console.log("");
for (const e of (await entries(chat)).slice(start).filter((e) => e.role === "user").slice(1)) console.log(`      ${text(e).replaceAll("\n", "\n        ")}`);
console.log("");
check("the chat has the name it wrote", Object.values((await get("/view")).rows).find((r) => r.Task?.id === chat)?.Task.name, "Fix the login timeout");

act("back", chat, before);
drive("say", chat, "Again.\nsay Back.");
drive("settle", chat);
check("moved back to before the changes, it still runs at its level", await levels(chat), "medium xhigh");

act("effort", chat, "medium");
drive("say", chat, `Lower your effort.\n${set("effort", "low")}\nsay Kept.`);
drive("settle", chat);
check("a level Max picked stays", await levels(chat), "medium xhigh medium medium");
const refusal = (await entries(chat)).map(text).find((t) => t.includes("Nothing changed: ")) ?? "";
console.log(`\nThe chat was told: ${refusal.match(/Nothing changed: .*/)?.[0]}`);
const label = (await entries(chat)).map(text).join("\n").match(/`(max:\w+)`[^\n]*\n+Lower your effort/)?.[1];
drive("say", chat, `Yes, do.\n${set("effort", "low", { said: label })}\nsay Lowered.`);
drive("settle", chat);
check("until he asks", (await levels(chat)).split(" ").at(-1), "low");

console.log(`\nOpen http://localhost:${port}/#${chat}`);
process.exit(failed ? 1 : 0);
