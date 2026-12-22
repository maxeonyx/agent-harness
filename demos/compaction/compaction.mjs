#!/usr/bin/env node
// A chat starts its context again, twice in one turn. Max settles something,
// says how he feels, and later asks for work; the chat asks how to pack
// (nothing is compacted), then compacts with the calls it wants, his settled
// words among them, and compacts once more before it is done. The demo
// prints what the first step told it and the whole opening of the context it
// ends in, and checks that the opening holds the first message, the note,
// the calls with their results and what Max last asked, each dated, and
// nothing else he said. A second chat asks to compact twice with no work
// between, and is refused. A third shows its page, and is woken first by a
// background result and then by a script's notice, and compacts in each of
// those turns: what Max last asked still comes, and the notice comes as the
// script's.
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
${tool("write", { path: "page", content: "# Reading log\n\nA draft." })}
${tool("compact_and_continue")}
say Nothing is compacted yet.`);

const guidance = (await context(chat)).find((b) => b.text.startsWith("Nothing is compacted yet."))?.text ?? "";
console.log(`== The first step, compact_and_continue called with nothing, told the chat:\n\n${guidance}\n`);
const settled = guidance.match(/`(max-\w+)`[^\n]*: Settled:/)?.[1];
check("the first step lists Max's messages, with their labels", settled !== undefined);

const second = [tool("compact_and_continue", { carry: "The second note.\nsay The log is started." }), tool("read", { path: settled }), tool("read", { path: "page" }), tool("bash", { command: "ls missing" })].join(" ");
say(chat, `Start the log, in two steps.
${tool("bash", { command: "echo first step" })}
${tool("compact_and_continue", { carry: `The first note.\n${tool("bash", { command: "echo second step" })}\n${second}` })}`);

const now = await context(chat);
const opening = now.slice(0, now.findIndex((b) => b.role === "assistant"));
console.log(`\n== The opening of its context, two compactions later:\n\n${opening.map((b) => b.text).join("\n")}\n`);
const after = (text) => opening.findIndex((b) => b.text.includes(text));
const dated = /on \w{3} \d{1,2} \w{3} \d{4} \d\d:\d\d/;
const order = ["I'm building a reading log.", "You compacted your work", "The second note.", "Settled: the log is TOML.", "# Reading log", "missing", "That is the end of your package.", "Start the log, in two steps."];
check("it opens with how the chat began, the note, each call's result, and what Max last asked, in that order",
  order.every((text, i) => after(text) > (i ? after(order[i - 1]) : -1)));
check("every line that hands back Max's words says when he wrote them",
  opening.filter((b) => b.text.includes("Max wrote this")).every((b) => dated.test(b.text)));
check("the package says when it was made", dated.test(opening[after("You compacted your work")]?.text ?? ""));
check("what the chat didn't bring stayed behind", after("furious") < 0 && after("What you carried:\n\nThe first note.") < 0);

const loop = drive("chat", "chat", dir, tool("compact_and_continue", { carry: tool("compact_and_continue", { carry: "Again." }) }));
drive("settle", loop);
check("compacting again with no work between is refused", (await context(loop)).some((b) => b.role === "user" && b.text.includes("you compacted last and have made no other call since")));

const woken = drive("chat", "chat", dir, "Watch the deploy.\nsay What for?");
drive("settle", woken);
say(woken, `Tell me when it's out, and only then.
${tool("background", { name: "deploy", tool: "bash", input: { command: "sleep 6; echo deployed" } })}
${tool("write", { path: "page", content: "# Deploy\n\nWaiting." })}
${tool("present")}
${tool("compact_and_continue", { carry: "say Packed after the result." })}`);
const heard = async (text) => {
  for (let i = 0; i < 60; i++) {
    const now = await context(woken);
    if (now.some((b) => b.role === "assistant" && b.text.includes(text))) return now;
    await new Promise((r) => setTimeout(r, 500));
  }
  return context(woken);
};
const asked = (blocks) => blocks.some((b) => b.text.includes("Tell me when it's out")) && blocks.some((b) => /^\[harness\] Max wrote this on /.test(b.text));
check("woken by a result after showing its page, it still opens with what Max last asked", asked(await heard("Packed after the result.")));
execFileSync(readFileSync(join(at, "act"), "utf8").trim(), [port, "notice", woken, "dev/watch", `The deploy is healthy.\n${tool("compact_and_continue", { carry: "say Packed after the notice." })}`]);
const noticed = await heard("Packed after the notice.");
check("a notice that began the turn comes as the script's, beside what Max last asked",
  asked(noticed) && noticed.some((b) => b.text.includes("`dev/watch`") && b.text.includes("not Max")) && noticed.some((b) => b.text.includes("The deploy is healthy.")));

console.log(`\nOpen http://localhost:${port}/#${chat}; end it with: node dev/drive.mjs down --brain compaction`);
process.exit(failed ? 1 : 0);
