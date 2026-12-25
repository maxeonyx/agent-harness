#!/usr/bin/env node
// A report that names a call brings that call's real output to its reader.
// A chat forks an agent, which runs a command and names the call in its
// report: the chat receives the report's words, then the output, as the
// harness recorded it. A label of no call of the fork's brings nothing, nor
// one without its brackets, and of two that are long, each is cut. The demo prints what the chat received.
//
// Free (scripted), under 1 min; it takes its brain down.

import { brain, check, end, tool, words } from "../chat.mjs";

const { dir, drive, task, blocks, results, start } = brain("evidence");
// What came to `chat` that it did not write: results, and the messages that
// bring those of work that went to the background.
const given = async (chat) => (await blocks(chat)).filter((b) => b.role === "user").map(words).join("\n");

// What `chat` is given by a fork that makes `calls` and ends as `end` says,
// told their labels.
async function forked(chat, name, calls, end) {
  const mandate = `${calls.map((command) => tool("bash", { command })).join(" ")}\n${tool("wait")}`;
  drive("say", chat, tool("spawn", { name, as: "fork", mandate }));
  let labels = [], fork;
  for (const until = Date.now() + 180_000; labels.length < calls.length && Date.now() < until;) {
    await new Promise((r) => setTimeout(r, 300));
    fork = (await task(name))?.id;
    if (fork) labels = (await results(fork)).slice(-calls.length).map((r) => r.match(/\[(call:\w+)\]$/)?.[1]).filter(Boolean);
  }
  drive("say", fork, end(labels));
  for (const until = Date.now() + 180_000; Date.now() < until;) {
    const [, came] = (await given(chat)).split(new RegExp(`Your agent \`${name}\` \\(.*\\) finished:\n`));
    if (came !== undefined) return came;
    await new Promise((r) => setTimeout(r, 300));
  }
  return "(nothing came)";
}

const command = "echo marker-$((40 + 2))";
const chat = start("engineer", dir, "Begin.\nsay Begun.");
const one = await forked(chat, "one", [command], ([label]) => `say It worked: [${label}], and not [call:000000].`);
console.log(`\n${one}\n`);
check("the report's words come first, then the call's output", one.indexOf("It worked") < one.indexOf("marker-42"), one);
check("once", one.split("marker-42").length === 2, one);
const none = await forked(chat, "none", [command], ([label]) => `say It worked. See \`${label}\`.`);
check("a label without its brackets brings nothing", none.includes("It worked.") && !none.includes("marker-42"), none);
const long = "for i in $(seq 40); do printf '%0380d\\n' $i; done";
const six = await forked(chat, "six", Array(6).fill(long), (labels) => `say All six: ${labels.map((l) => `[${l}]`).join(", ")}.`);
check(`six long outputs are each cut, and stop at 64 KiB (${six.length} bytes)`, six.length < 80_000 && six.includes("too much to bring here"), six.slice(0, 500));
drive("down");
end();
