#!/usr/bin/env node
// Where an agent starts, and on what. A chat clones a repo and starts an
// engineer in the clone in one response: the engineer starts once the clone
// is whole, on the clone's `AGENTS.md`, while a fork written beside it starts
// at once. Resumed beside a new clone, it waits for that too. An `AGENTS.md`
// edited while nobody works in its directory, or while a chat idles there,
// reaches the next agent to start there. A chat moves into a copy made in the
// response that asks for the move.
//
// Free (scripted), about 30 s; it leaves the brain up.

import { execFileSync } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { brain, check, end, tool } from "../chat.mjs";

const { dir: dirs, port, entries, task, start, say } = brain("starts");
const bash = (command) => tool("bash", { command });

const origin = join(dirs, "origin");
mkdirSync(origin);
const git = (...args) => execFileSync("git", args, { cwd: origin });
const rules = (dir, text) => writeFileSync(join(dir, "AGENTS.md"), `${text}\n`);
rules(origin, "Rule one.");
git("init", "-q");
git("add", "AGENTS.md");
git("-c", "user.name=demo", "-c", "user.email=demo@localhost", "commit", "-qm", "One rule");

// Everything `chat`'s context holds, with the instructions its root opens with.
async function context(chat) {
  const all = await entries(chat);
  const root = await fetch(`http://127.0.0.1:${port()}/value/${all[0].system.value}`);
  return await root.text() + JSON.stringify(all);
}
const clone = join(dirs, "clone");
const starter = start("chat", dirs, [
  bash("sleep 3; git clone -q origin clone; date +cloned=%s%N"),
  tool("spawn", {
    start: { engineer: [{ name: "cloned", dir: "clone", mandate: `${bash("ls -A; date +%s%N")}\nsay Built.` }] },
    fork: [{ name: "beside", mandate: `${bash("date +beside=%s%N")}\nsay Looked.` }],
  }),
].join(" "));
const engineer = (await task("cloned")).id;
const time = (text, what) => BigInt(text.match(new RegExp(`${what}=(\\d+)`))?.[1] ?? 0);
const [said, beside] = [await context(starter), await context((await task("beside")).id)];
check("an engineer started beside the clone it works in starts on the clone's AGENTS.md", (await context(engineer)).includes("Rule one."));
check("and a fork written beside it ran before the clone was made", time(beside, "beside") > 0n && time(beside, "beside") < time(said, "cloned"));

rmSync(clone, { recursive: true });
await say(starter, [
  bash("sleep 3; git clone -q origin clone"),
  tool("spawn", { resume: [{ agent: "cloned", mandate: `${bash('echo "again=$(cat AGENTS.md)"')}\nsay Built again.` }] }),
].join(" "));
const resumed = await context((await task("cloned")).id);
check("an engineer resumed beside a new clone of its directory starts once that is whole", resumed.includes("again=Rule one."));

rules(clone, "Rule two, written while nobody worked here.");
const second = start("engineer", clone, "say Here.");
check("an AGENTS.md edited while nobody works there reaches the next agent", (await context(second)).includes("Rule two"));

rules(clone, "Rule three, written beside an idle chat.");
await new Promise((r) => setTimeout(r, 3000));
const third = start("engineer", clone, "say Here too.");
check("and so does one edited beside an idle chat", (await context(third)).includes("Rule three"));

const mover = start("engineer", dirs, `${bash("sleep 2; cp -r origin copy")} ${tool("compact_and_continue", { dir: "copy", carry: `${bash("ls -A")}\nsay Moved.` })}`);
const moved = await context(mover);
check("a chat moves into a copy made in the same response", moved.includes("Rule one.") && moved.includes("AGENTS.md"));

console.log(`\nOpen http://localhost:${port()}/#${starter}`);
end();
