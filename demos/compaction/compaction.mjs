#!/usr/bin/env node
// A chat starts its context again, twice in one turn. Max settles something,
// says how he feels, and later asks for work; the chat asks how to pack
// (nothing is compacted), then compacts with the calls it wants, his settled
// words among them, and compacts once more before it is done. The demo
// prints what the first step told it and the whole opening of the context it
// ends in, and checks that the opening holds the first message, the note,
// the calls with their results and what Max asked this turn, each dated, and
// nothing else he said. A second chat asks to compact twice with no work
// between, and is refused.
//
// Free (scripted), about 30 s; it leaves the brain up: open the link to see
// how the page draws it, and end it with
// `node dev/drive.mjs down --brain compaction`.

import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");
const at = join(repo, ".drive.ignore/compaction");
const drive = (command, ...args) =>
  execFileSync("node", ["dev/drive.mjs", command, "--brain", "compaction", ...args], { cwd: repo, encoding: "utf8" }).trim();
// A scripted line that calls `name`.
const tool = (name, input = {}) => `tool ${name} ${JSON.stringify(input)}`;

drive("down", "--wipe");
drive("up");
const dir = join(at, "dir");
rmSync(dir, { recursive: true, force: true });
mkdirSync(dir, { recursive: true });
const port = readFileSync(join(at, "port"), "utf8").trim();

// The text of each block the chat's context holds, by who said it.
async function context(chat) {
  const read = await (await fetch(`http://127.0.0.1:${port}/context/${chat}?after=`)).json();
  return read.entries.flatMap((e) => (e.content ? JSON.parse(e.content) : []).map((b) => ({
    role: e.role,
    text: b.type === "tool_result" ? b.content.map((c) => c.text ?? "").join("\n") : b.text ?? "",
  })));
}
let failed = false;
function check(what, passed) {
  console.log(`${passed ? "ok  " : "FAIL"}  ${what}`);
  failed ||= !passed;
}
function say(chat, words) {
  drive("say", chat, words);
  drive("settle", chat);
}

const chat = drive("chat", "chat", dir, "I'm building a reading log.\nsay What should it be like?");
drive("settle", chat);
say(chat, "Settled: the log is TOML.\nsay Noted.");
say(chat, "I'm furious today, everything is broken.\nsay I'm sorry.");
say(chat, `Get ready to start again.
${tool("page_write", { body: "# Reading log\n\nA draft." })}
${tool("compact_and_continue")}
say Nothing is compacted yet.`);

const guidance = (await context(chat)).find((b) => b.text.startsWith("Nothing is compacted yet."))?.text ?? "";
console.log(`== The first step, compact_and_continue called with nothing, told the chat:\n\n${guidance}\n`);
const settled = guidance.match(/`(max-\w+)`[^\n]*: Settled:/)?.[1];
check("the first step lists Max's messages, with their labels", settled !== undefined);

const second = [tool("compact_and_continue", { carry: "The second note.\nsay The log is started." }), tool("context", { at: [settled] }), tool("page_read"), tool("bash", { command: "ls missing" })].join(" ");
say(chat, `Start the log, in two steps.
${tool("bash", { command: "echo first step" })}
${tool("compact_and_continue", { carry: `The first note.\n${tool("bash", { command: "echo second step" })}\n${second}` })}`);

const now = await context(chat);
const opening = now.slice(0, now.findIndex((b) => b.role === "assistant"));
console.log(`\n== The opening of its context, two compactions later:\n\n${opening.map((b) => b.text).join("\n")}\n`);
const after = (text) => opening.findIndex((b) => b.text.includes(text));
const dated = /on \w{3} \d{1,2} \w{3} \d{4} \d\d:\d\d/;
const order = ["I'm building a reading log.", "You compacted your work", "The second note.", "Settled: the log is TOML.", "# Reading log", "missing", "That is the end of your package.", "Start the log, in two steps."];
check("it opens with how the chat began, the note, each call's result, and what Max asked this turn, in that order",
  order.every((text, i) => after(text) > (i ? after(order[i - 1]) : -1)));
check("every line that hands back Max's words says when he wrote them",
  opening.filter((b) => b.text.includes("Max wrote this")).every((b) => dated.test(b.text)));
check("the package says when it was made", dated.test(opening[after("You compacted your work")]?.text ?? ""));
check("what the chat didn't bring stayed behind", after("furious") < 0 && after("What you carried:\n\nThe first note.") < 0);

const loop = drive("chat", "chat", dir, tool("compact_and_continue", { carry: tool("compact_and_continue", { carry: "Again." }) }));
drive("settle", loop);
check("compacting again with no work between is refused", (await context(loop)).some((b) => b.role === "user" && b.text.includes("you compacted last and have made no other call since")));

console.log(`\nOpen http://localhost:${port}/#${chat}; end it with: node dev/drive.mjs down --brain compaction`);
process.exit(failed ? 1 : 0);
