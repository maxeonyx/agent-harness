#!/usr/bin/env node
// A report that names a call brings that call's real output to its reader.
// A chat forks an agent, which runs a command and names the call in its
// report: the chat receives the report's words, then the output, as the
// harness recorded it. A label of no call of the fork's brings nothing, nor
// one without its brackets, and of two that are long, each is cut. The demo prints what the chat received.
//
//   node demos/evidence/evidence.mjs [--before DIR]
//
// `--before DIR`, a stored build from before, starts a chat on that build
// first: its fork still has the `attach` tool it was given.
//
// Free (scripted), under 1 min; it takes its brain down.

import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");
const at = join(repo, ".drive.ignore/evidence");
const drive = (command, ...args) =>
  execFileSync("node", ["dev/drive.mjs", command, "--brain", "evidence", ...args], { cwd: repo, encoding: "utf8" }).trim();
const tool = (name, input = {}) => `tool ${name} ${JSON.stringify(input)}`;
const get = async (path) => (await fetch(`http://127.0.0.1:${readFileSync(join(at, "port"), "utf8").trim()}${path}`)).json();
const results = async (chat) => (await get(`/context/${chat}?after=`)).entries
  .flatMap((e) => (e.content ? JSON.parse(e.content) : []))
  .filter((b) => b.type === "tool_result")
  .map((b) => (typeof b.content === "string" ? b.content : b.content.map((c) => c.text ?? "").join("\n")));
// What came to `chat` that it did not write: results, and the messages that
// bring those of work that went to the background.
const given = async (chat) => (await get(`/context/${chat}?after=`)).entries
  .filter((e) => e.role === "user" && e.content)
  .flatMap((e) => JSON.parse(e.content))
  .flatMap((b) => (b.type === "tool_result" ? b.content : b))
  .map((b) => b.text ?? "").join("\n");
const before = process.argv[process.argv.indexOf("--before") + 1 || process.argv.length];

let failed = false;
function check(what, passed, said) {
  console.log(`${passed ? "ok  " : "FAIL"}  ${what}${passed ? "" : `: ${said}`}`);
  failed ||= !passed;
}
// What `chat` is given by a fork that makes `calls` and ends as `end` says,
// told their labels.
async function forked(chat, name, calls, end) {
  const mandate = `${calls.map((command) => tool("bash", { command })).join(" ")}\n${tool("wait")}`;
  drive("say", chat, tool("spawn", { fork: [{ name, mandate }] }));
  let labels = [], fork;
  for (const until = Date.now() + 180_000; labels.length < calls.length && Date.now() < until;) {
    await new Promise((r) => setTimeout(r, 300));
    fork = Object.values((await get("/view")).rows).map((r) => r.Task).find((t) => t?.name === name)?.id;
    if (fork) labels = (await results(fork)).slice(-calls.length).map((r) => r.match(/\[(call:\w+)\]$/)?.[1]).filter(Boolean);
  }
  drive("say", fork, end(labels));
  for (const until = Date.now() + 180_000; Date.now() < until;) {
    const [, came] = (await given(chat)).split(`\n## ${name}\n`);
    if (came !== undefined) return came;
    await new Promise((r) => setTimeout(r, 300));
  }
  return "(nothing came)";
}

const dir = join(at, "dir");
drive("down", "--wipe");
mkdirSync(dir, { recursive: true });
const start = () => {
  const chat = drive("chat", "engineer", dir, "Begin.\nsay Begun.");
  drive("settle", chat);
  return chat;
};
let old;
if (before) {
  drive("up", "--build", before);
  old = start();
}
drive("up");

const command = "echo marker-$((40 + 2))";
if (old) {
  const got = await forked(old, "older", [command], ([label]) => `${tool("attach", { calls: [label] })}\nsay It worked.`);
  check("a chat from the build before still attaches", got.includes("It worked.") && got.includes("marker-42"), got);
}
const chat = start();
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
process.exit(failed ? 1 : 0);
