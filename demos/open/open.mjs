#!/usr/bin/env node
// One `read`, one `write` and one `edit`, whatever their `path` names. A chat
// with a workspace reads a file, its page, Max's words, another chat, a skill,
// a web page and an earlier call, and not the brain's own port. A max-advocate,
// with neither files nor web, reads the rest, and opens no web address by any
// way it has. Then each does the same from a program. A page slow to come is
// stopped, and another is waited for across a restart. The demo prints the
// three definitions as each agent has them, and checks what each call came to.
//
//   node demos/open/open.mjs [--before DIR]
//
// `--before DIR`, a stored build from before the three were one, starts
// a chat on that build first: it goes on calling `page_write`, `context` and
// `skill` on this one, and is given the new tools when it compacts.
//
// Free (scripted), about 2 min, and needs the internet (example.com, httpbin.org); it leaves the brain up: end it with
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
  const had = (await tools(old)).map((t) => t.name);
  check("and it has the web_fetch it was given", had.includes("web_fetch"), had.join(" "));
  await say(old, tool("compact_and_continue", { carry: "say Compacted." }));
  const names = (await tools(old)).map((t) => t.name);
  check("once it compacts it has the new tools", !names.includes("page_write") && !names.includes("web_fetch") && names.includes("read"), names.join(" "));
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
  if (files) {
    const [web, own, coded] = await say(
      chat,
      tool("read", { path: "https://example.com/" }),
      tool("read", { path: `http://127.0.0.1:${port()}/view` }),
      tool("run", { program: `const page = await read({ path: "https://example.com/" }); let own; try { own = await read({ path: "http://localhost:${port()}/view" }); } catch (e) { own = e.message; } return [page.split("\\n")[0], own];` }),
    );
    check("read https://… gives the page, saying whose words it is", web.startsWith("[harness] From https://example.com/.") && web.includes("# Example Domain"), web);
    check("read of the brain's own port is refused", own.includes("not on the public internet"), own);
    check("and in a program", coded.includes('"# Example Domain"') && coded.includes("not on the public internet"), coded);
  } else {
    // It can search all of Max's words, so no way it has opens an address.
    const address = { path: "https://example.com/" };
    const names = (await tools(chat)).map((t) => t.name);
    check("it holds no web tool", !names.some((n) => n.includes("web")), names.join(" "));
    const refused = await say(
      chat,
      tool("read", address),
      tool("run", { program: `return await read(${JSON.stringify(address)})` }),
      tool("spawn", { fork: [{ name: "fork", mandate: `${tool("read", address)}\nsay Done.` }] }),
      tool("background", { name: "aside", tool: "read", input: address }),
    );
    const fork = drive("log", chat).match(/child (\S+) "fork"/)[1];
    refused[2] = (await results(fork)).at(-1);
    for (const [i, how] of ["read", "a program's read", "a fork's read", "a read in the background"].entries())
      check(`${how} of https://… is refused`, refused[i]?.includes("opens only what its `path` lists"), refused[i]);
  }
  await say(chat, tool("compact_and_continue", { carry: `Packed.\nsay Done. ${tool("read", { path: "page" })} ${tool("read", { path: call })}` }));
}

console.log("\n== a page that takes 10 seconds");
const slow = { tool: "run", input: { program: 'return await read({ path: "https://httpbin.org/delay/10" })' } };
const chat = start("chat", dir, "Begin.\nsay Begun.");
const stopped = (await say(chat, `${tool("background", { name: "slow", ...slow })} ${tool("stop", { call: "slow" })}`)).join("\n");
check("stopped, it ends at once", stopped.includes("Stopp") || stopped.includes("stop"), stopped);
drive("say", chat, tool("background", { name: "again", ...slow }));
drive("down");
drive("up");
const [came] = (await say(chat, tool("wait", { on: ["again"] }))).slice(-1);
check("the brain stopped and started while one is fetched, it still comes", came.includes('"url": "https://httpbin.org/delay/10"'), came);
console.log(`\nOpen http://localhost:${port()}; end it with: node dev/drive.mjs down --brain open`);
process.exit(failed ? 1 : 0);
