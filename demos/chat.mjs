// What a demo of scripted chats is written with: a test brain of its own,
// what Max does to it, and what came of it.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";

const repo = resolve(import.meta.dirname, "..");

// A scripted line in which the agent calls `name`.
export const tool = (name, input = {}) => `tool ${name} ${JSON.stringify(input)}`;

// A block's words, or those a call's result holds.
const text = (content) => typeof content === "string" ? content : content.map((c) => c.text ?? "").join("\n");
export const words = (block) => block.type === "tool_result" ? text(block.content) : block.text ?? "";

let failed = false;
// Whether `what` was `right`, in a line: when it wasn't, with what was `said`.
export function check(what, right, said) {
  console.log(`${right ? "ok  " : "FAIL"}  ${what}${right || said === undefined ? "" : `: ${said}`}`);
  failed ||= !right;
}
// Ends the demo: it fails if a check did.
export const end = () => process.exit(failed ? 1 : 0);

// The test brain `name`, new and up, on the scripted model.
export function brain(name) {
  const at = join(repo, ".drive.ignore", name), dir = join(at, "dir");
  const drive = (command, ...args) =>
    execFileSync("node", ["dev/drive.mjs", command, "--brain", name, ...args], { cwd: repo, encoding: "utf8" }).trim();
  const port = () => Number(readFileSync(join(at, "port"), "utf8"));
  const get = async (route) => (await fetch(`http://127.0.0.1:${port()}${route}`)).json();
  // The chat's whole context: one answer holds only so many bytes of it.
  const entries = async (chat) => {
    const all = [];
    let more;
    do {
      more = await get(`/context/${chat}?after=${all.at(-1)?.id ?? ""}`);
      all.push(...more.entries);
    } while (more.entries.length > 0 && all.length < more.length);
    return all;
  };
  // Every block of it, each with the `role` that said it.
  const blocks = async (chat) => (await entries(chat)).flatMap(({ role, content }) => JSON.parse(content ?? "[]").map((b) => ({ role, ...b })));
  // What the chat's calls came to, in order.
  const results = async (chat) => (await blocks(chat)).filter((b) => b.type === "tool_result").map(words);
  drive("down", "--wipe");
  drive("up");
  mkdirSync(dir, { recursive: true });
  return {
    at, dir, drive, port, get, entries, blocks, results,
    // The tools it holds, as its requests give them.
    tools: async (chat) => get(`/value/${(await entries(chat))[0].tools.value}`),
    // The newest task called `name`.
    task: async (called) => Object.values((await get("/view")).rows).map((r) => r.Task).filter((t) => t?.name === called).sort((a, b) => a.created.at - b.created.at).at(-1),
    // Max starts a chat in `where`, and it settles: its id.
    start(role, where, said) {
      const chat = drive("chat", role, where, said);
      drive("settle", chat);
      return chat;
    },
    // Max says `lines` to `chat`, and it settles: what the calls in them came to.
    async say(chat, ...lines) {
      const had = (await results(chat)).length;
      drive("say", chat, lines.join("\n"));
      drive("settle", chat);
      return (await results(chat)).slice(had);
    },
    // The brain killed, and up again.
    relaunch() {
      process.kill(Number(readFileSync(join(at, "pid"), "utf8")), "SIGKILL");
      drive("up");
    },
  };
}
