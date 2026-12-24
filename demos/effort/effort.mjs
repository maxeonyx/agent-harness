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

import { brain, check, end, tool as line, words } from "../chat.mjs";

const { dir, drive, port, entries, blocks, task, start, say } = brain("effort");
const act = (...args) => drive("act", ...args);
// The scripted model says what each call does, as an agent does.
const tool = (name, input) => line(name, { ...input, summary: name });
const set = (key, content, more) => tool("write", { path: `settings:${key}`, content, ...more });
const read = (key) => tool("read", { path: `settings:${key}` });
const look = tool("bash", { command: "date" });

const all = (bs) => bs.map(words).join("\n");
// The level each response ran at, in order.
const levels = async (chat) => (await entries(chat)).filter((e) => e.role === "assistant").map((e) => e.response?.effort).join(" ");
const told = async (chat) => (await blocks(chat)).filter((b) => b.role === "user").flatMap((b) => words(b).match(/Your effort is now `\w+`/g) ?? []).length;
const is = (what, got, wanted) => check(`${what}: ${got}`, got === wanted, `not ${wanted}`);

const chat = start("engineer", dir, "Hello.\nsay Hello.");
const before = (await entries(chat)).at(-1).id;
await say(chat, `Tidy up.
${look}
${set("effort", "low")}
${look}
say Tidied.`);
is("lowered mid-turn, from the next response", await levels(chat), "medium medium medium low low");

console.log(`      its call answered: ${all(await blocks(chat)).match(/Your effort was .*/)?.[0]}`);

await say(chat, `Now decide.
${set("effort", "high")} ${set("", '{"effort": "xhigh"}')}
${set("effort", '"xhigh"')}
say Decided.`);
is("two changes before one request are one, and the level it has is none", await levels(chat), "medium medium medium low low low xhigh xhigh");
is("it was told of each change once", await told(chat), 2);

await say(chat, `Fork at another level.
${tool("spawn", { fork: [{ name: "kid", effort: "low", mandate: `Look.\n${look}\n${set("effort", "high")}\nsay Looked.` }] })}
say Forked.`);
const kid = (await task("kid")).id;
is("a fork runs at its own level, and changes it", (await levels(kid)).split(" ").slice(-3).join(" "), "low low high");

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
const had = (await entries(chat)).length;
await say(chat, `Settings.\n${calls.join("\n")}\nsay Set.`);
console.log("");
for (const e of (await entries(chat)).slice(had).filter((e) => e.role === "user").slice(1)) console.log(`      ${all(JSON.parse(e.content)).replaceAll("\n", "\n        ")}`);
console.log("");
is("the chat has the name it wrote", JSON.parse(drive("task", chat)).name, "Fix the login timeout");

act("back", chat, before);
await say(chat, "Again.\nsay Back.");
is("moved back to before the changes, it still runs at its level", await levels(chat), "medium xhigh");

act("effort", chat, "medium");
await say(chat, `Lower your effort.\n${set("effort", "low")}\nsay Kept.`);
is("a level Max picked stays", await levels(chat), "medium xhigh medium medium");
const refusal = (await blocks(chat)).map(words).find((t) => t.includes("Nothing changed: ")) ?? "";
console.log(`\nThe chat was told: ${refusal.match(/Nothing changed: .*/)?.[0]}`);
const label = all(await blocks(chat)).match(/`(max:\w+)`[^\n]*\n+Lower your effort/)?.[1];
await say(chat, `Yes, do.\n${set("effort", "low", { said: label })}\nsay Lowered.`);
is("until he asks", (await levels(chat)).split(" ").at(-1), "low");

console.log(`\nOpen http://localhost:${port()}/#${chat}`);
end();
