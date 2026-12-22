#!/usr/bin/env node
// One `read`, one `write` and one `edit`, whatever their `path` names. A chat
// with a workspace reads a file, its page, Max's words, another chat, a skill
// and an earlier call; a chat with none reads all but a file, and is told so
// when it asks for one. Then each does the same from a program. The demo
// prints the three definitions as each agent has them, and checks what each
// call came to.
//
//   node demos/open/open.mjs [--before DIR]
//
// `--before DIR`, a stored build from before the three were one, starts
// a chat on that build first: it goes on calling `page_write`, `context` and
// `skill` on this one, and is given the new tools when it compacts.
//
// Free (scripted), about 1 min; it leaves the brain up: end it with
// `node dev/drive.mjs down --brain open`.

import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");
const at = join(repo, ".drive.ignore/open");
const drive = (command, ...args) =>
  execFileSync("node", ["dev/drive.mjs", command, "--brain", "open", ...args], { cwd: repo, encoding: "utf8" }).trim();
const tool = (name, input = {}) => `tool ${name} ${JSON.stringify(input)}`;
const before = process.argv[process.argv.indexOf("--before") + 1 || process.argv.length];

const port = () => readFileSync(join(at, "port"), "utf8").trim();
const get = async (path) => (await fetch(`http://127.0.0.1:${port()}${path}`)).json();
const read = async (chat) => (await get(`/context/${chat}?after=`)).entries;
// What the chat's calls came to, in order.
const results = async (chat) => (await read(chat)).flatMap((e) => (e.content ? JSON.parse(e.content) : []))
  .filter((b) => b.type === "tool_result")
  .map((b) => (typeof b.content === "string" ? b.content : b.content.map((c) => c.text ?? "").join("\n")));
const tools = async (chat) => get(`/value/${(await read(chat))[0].tools.value}`);
let failed = false;
function check(what, passed, said) {
  console.log(`${passed ? "ok  " : "FAIL"}  ${what}${passed ? "" : `: ${said}`}`);
  failed ||= !passed;
}
// Say `lines` to `chat`, and give what the calls in them came to.
async function say(chat, ...lines) {
  const had = (await results(chat)).length;
  drive("say", chat, lines.join("\n"));
  drive("settle", chat);
  return (await results(chat)).slice(had);
}
const start = (role, dir, words) => {
  const chat = drive("chat", role, dir, words);
  drive("settle", chat);
  return chat;
};

const dir = join(at, "dir");
drive("down", "--wipe");
rmSync(dir, { recursive: true, force: true });
mkdirSync(dir, { recursive: true });
writeFileSync(join(dir, "notes.txt"), "one\ntwo\nthree\n");
writeFileSync(join(dir, "page"), "a file called page\n");

let old;
if (before) {
  drive("up", "--build", before);
  old = start("chat", dir, "Begin on the build before.\nsay Begun.");
}
drive("up");

if (old) {
  const [wrote, back, file, skill] = await say(old, tool("page_write", { body: "# Old" }), tool("page_read"), tool("read", { path: "page" }), tool("skill", { name: "tools" }));
  check("a chat from the build before still has page_write", wrote.startsWith("Staged."), wrote);
  check("and page_read", back.includes("# Old"), back);
  check("its read of a file called page is still that file", file.includes("a file called page"), file);
  check("and its skill loads", skill.length > 200, skill);
  await say(old, tool("compact_and_continue", { carry: "say Compacted." }));
  const names = (await tools(old)).map((t) => t.name);
  check("once it compacts it has the new tools", !names.includes("page_write") && names.includes("read"), names.join(" "));
}

const words = "The hull is Resene Bluey.";
for (const [role, where, files] of [["chat", dir, true], ["max-advocate", "-", false]]) {
  console.log(`\n== ${role}, ${files ? "in a workspace" : "with none"}`);
  const chat = start(role, where, `${words}\nsay Noted.`);
  for (const t of (await tools(chat)).filter((t) => ["read", "write", "edit"].includes(t.name))) console.log(JSON.stringify(t));
  // The oldest of his words that hold it: this search is itself the newest.
  const label = (await say(chat, tool("find", { words: words, max_only: true })))[0].match(/max-\w+/g).at(-1);
  const [wrote, edited, page, said, other, skill, missing] = await say(
    chat,
    tool("write", { path: "page", content: "# Hull\n\nBlue, blue." }),
    tool("edit", { path: "page", edits: [{ old: "Blue, blue.", new: "Bluey." }] }),
    tool("read", { path: "page" }),
    tool("read", { path: label }),
    tool("read", { path: `chat:${chat}` }),
    tool("read", { path: "skill:tools" }),
    tool("read", { path: "notes.txt", offset: 2, limit: 1 }),
  );
  check("write page stages it", wrote.startsWith("Staged."), wrote);
  check("edit page changes it", edited.startsWith("Staged."), edited);
  check("read page gives it back", page.includes("Bluey."), page);
  check("read max-… gives Max's words", said.includes(words), said);
  check("read chat:… gives that chat", other.includes("Noted."), other);
  check("read skill:… gives the skill", skill.length > 200, skill);
  check(files ? "read of a file gives its line" : "read of a file says it has no files",
    files ? /2\ttwo/.test(missing) : missing.includes("no file tools"), missing);
  const call = page.match(/call-\w+/)?.[0];
  const [earlier, program] = await say(
    chat,
    tool("read", { path: call }),
    tool("run", { program: `const page = await read({ path: "page" }); await write({ path: "page", content: page + "\\n\\nFrom a program." }); return [await read({ path: "page" }), (await read({ path: "${call}" })).length, (await read({ path: "${label}" })).includes("Resene")];` }),
  );
  check("read call-… gives that call's output, under the name it was called by", earlier.includes("[harness] The `read` call") && earlier.includes("Bluey."), earlier);
  check("a program reads and writes the page as text", program.includes('"# Hull\\n\\nBluey.\\n\\nFrom a program."') && program.includes("true"), program);
  if (files) {
    const [file] = await say(chat, tool("read", { path: "./page" }));
    check("read ./page is the file called page", file.includes("a file called page"), file);
  } else {
    const [none] = await say(chat, tool("run", { program: 'return await read({ path: "notes.txt" })' }));
    check("a program's read of a file says so too", none.includes("no file tools"), none);
  }
  await say(chat, tool("compact_and_continue", { carry: `Packed.\nsay Done. ${tool("read", { path: "page" })} ${tool("read", { path: call })}` }));
}
console.log(`\nOpen http://localhost:${port()}; end it with: node dev/drive.mjs down --brain open`);
process.exit(failed ? 1 : 0);
