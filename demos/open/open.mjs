#!/usr/bin/env node
// One `read` and one `write`, whatever their `path` names. A chat
// with a workspace reads a file, its page, Max's words, another chat, a skill,
// a web page and an earlier call, and not the brain's own port. A max-advocate,
// with neither files nor web, reads the rest, and opens no web address by any
// way it has. Then each does the same from a program. A page slow to come is
// stopped, and another is waited for across a restart. A program changes part of
// a file and of the page, is told when it changed nothing, and is refused when
// the file changed under it. A page is refused the same way to whoever has not
// seen what a program, a fork or their source wrote on it. A `blank` agent is
// given its words and nothing else. The demo prints the definitions as each agent has
// them, and checks what each call came to.
//
//   node demos/open/open.mjs [--before DIR]
//
// `--before DIR`, a stored build that still gave agents `edit`, starts a chat on
// that build first: it goes on calling it on this one, directly and in a
// program, and naming its page `page`, and loses both when it compacts.
//
// Free (scripted), about 3 min, and needs the internet (example.com, httpbin.org); it leaves the brain up.

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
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
// The chat's whole context: one answer holds only so many bytes of it.
const read = async (chat) => {
  const all = [];
  for (let length = 1; all.length < length;) {
    const more = await get(`/context/${chat}?after=${all.at(-1)?.id ?? ""}`);
    if (!more.entries.length) break;
    all.push(...more.entries);
    length = more.length;
  }
  return all;
};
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
  old = start("chat", dir, `${tool("write", { path: "page", content: "# Before\n" })}\nsay Begun.`);
}
drive("up");

if (old) {
  const edit = (path, old, now) => ({ path, edits: [{ old, new: now }] });
  const [first, page, file, program] = await say(old,
    tool("write", { path: "page", content: "# Old\n" }),
    tool("edit", edit("page", "Old", "Older")),
    tool("edit", edit("notes.txt", "three", "four")),
    tool("run", { program: `return await edit(${JSON.stringify(edit("notes.txt", "four", "three"))}) + await edit(${JSON.stringify(edit("page", "Older", "Oldest"))})` }));
  check("a chat from the build before writes over the page it wrote there", first.startsWith("Staged: "), first);
  check("and still edits its page", page.startsWith("Staged: 1 line added, 1 removed."), page);
  check("and a file", file.startsWith("Replaced 1"), file);
  check("and both in a program", program.includes("Replaced 1") && program.includes("Staged: 1 line"), program);
  const whole = async () => JSON.stringify(await read(old));
  await say(old, `${tool("compact_and_continue", { carry: "say Compacted." })} ${tool("read", { path: "page" })}`);
  check("a read of `page` it packs opens its new context", (await whole()).includes("# Oldest"), await whole());
  const told = (await whole()).match(/Your tools have changed: [^\n]*?now a file\./)?.[0];
  console.log(`      ${told}`);
  check("and it is told which of its names are gone", told, await whole());
  const names = (await tools(old)).map((t) => t.name);
  check("once it compacts it has the new tools", !names.includes("edit") && names.includes("write"), names.join(" "));
}

// A program that changes part of what `path` names, by the form `run` teaches.
const form = `const swap = (text, old, now) => { const parts = text.split(old); if (parts.length !== 2) throw Error(\`\${parts.length - 1} matches: \${old}\`); return parts.join(now); };`;
const swap = (path, old, now) => tool("run", { program: `${form}\nconst path = ${JSON.stringify(path)};\nawait write({ path, content: swap(await read({ path }), ${JSON.stringify(old)}, ${JSON.stringify(now)}) });` });
const words = "The hull is Resene Bluey.";
for (const [role, where, files] of [["chat", dir, true], ["max-advocate", "-", false]]) {
  console.log(`\n== ${role}, ${files ? "in a workspace" : "with none"}`);
  const chat = start(role, where, `${words}\nsay Noted.`);
  for (const t of (await tools(chat)).filter((t) => ["read", "write", "run"].includes(t.name))) console.log(JSON.stringify(t));
  const run = (await tools(chat)).find((t) => t.name === "run").description;
  check("run teaches the form this uses, for what it can write", run.includes(form) && run.includes(files ? "a file or your page" : "your page,"), run);
  // The oldest of his words that hold it: this search is itself the newest.
  const label = (await say(chat, tool("find", { words: words, max_only: true })))[0].match(/max:\w+/g).at(-1);
  const [wrote, edited, page, said, other, skill, missing] = await say(
    chat,
    tool("write", { path: "page:staged", content: "# Hull\n\nBlue, blue." }),
    swap("page:staged", "Blue, blue.", "Bluey, $& all."),
    tool("read", { path: "page:staged" }),
    tool("read", { path: label }),
    tool("read", { path: `chat:${chat}` }),
    tool("read", { path: "skill:tools" }),
    tool("read", { path: "notes.txt", offset: 2, limit: 1 }),
  );
  check("write page stages it", wrote.startsWith("Staged."), wrote);
  check("a program changes part of it, and its agent is told", edited.includes("Staged: 1 line added, 1 removed."), edited);
  check("read page gives it back", page.includes("Bluey, $& all."), page);
  check("read max:… gives Max's words", said.includes(words), said);
  check("read chat:… gives that chat, with a line for each call", other.includes("Noted.") && /→ find \(`call:\w+`\): /.test(other), other);
  check("read skill:… gives the skill", skill.length > 200, skill);
  check(files ? "read of a file gives its line" : "read of a file says it has no files",
    files ? /2\ttwo/.test(missing) : missing.includes("no file tools"), missing);
  const call = page.match(/call:\w+/)?.[0];
  const [theirs] = await say(start("max-advocate", "-", "say Noted."), tool("read", { path: call }));
  check("another chat opens a call by the label it read there", theirs.includes("Bluey, $& all."), theirs);
  if (files) {
    const [early] = await say(chat, tool("read", { path: "page:shown" }));
    check("page:shown says he has not been shown one", early.includes("has not been shown"), early);
    drive("say", chat, tool("present"));
    drive("settle", chat);
    // The first is what the `present` came to.
    const [, same, , staged, shown, refused] = await say(
      chat,
      tool("read", { path: "page:staged" }),
      tool("write", { path: "page:staged", content: "# Hull\n\nRed." }),
      tool("read", { path: "page:staged" }),
      tool("read", { path: "page:shown" }),
      tool("write", { path: "page:shown", content: "Red." }),
      tool("write", { path: "page:staged", content: "# Hull\n\nBluey, $& all." }),
    );
    [same, staged, shown, refused].forEach((s) => console.log(`      ${s.replace(/\s+/g, " ")}`));
    check("page:staged says it is what he was shown", same.includes("as staged, it is version 1"), same);
    check("changed, it gives only itself, and names page:shown", staged.includes("Red.") && !staged.includes("Bluey") && staged.includes("`page:shown`"), staged);
    check("page:shown gives what he was shown", shown.includes("Bluey, $& all.") && !shown.includes("Red."), shown);
    check("a write to page:shown is refused, naming page:staged", refused.includes("write `page:staged`"), refused);
  }
  const [earlier, program] = await say(
    chat,
    tool("read", { path: call }),
    tool("run", { program: `const page = await read({ path: "page:staged" }); await write({ path: "page:staged", content: page + "\\n\\nFrom a program." }); return [await read({ path: "page:staged" }), (await read({ path: "${call}" })).length, (await read({ path: "${label}" })).includes("Resene")];` }),
  );
  check("read call:… gives that call's output, under the name it was called by", earlier.includes("[harness] The `read` call") && earlier.includes("Bluey, $& all."), earlier);
  // As a commit names them, and as chats from before the colon do.
  const dashed = (name) => name.replace(":", "-");
  const same = await say(chat, ...[`harness:${label}`, dashed(label), `harness:${call}`, dashed(call), `harness:chat:${chat}`, "harness:page:staged"].map((path) => tool("read", { path })));
  check("each opens under its other names too", same.slice(0, 2).every((s) => s.includes(words)) && same.slice(2, 4).every((s) => s.includes("Bluey, $& all.")) &&
    same[4].includes("Noted.") && same[5].includes("Bluey"), same.join("\n---\n"));
  check("a program reads and writes the page as text", program.includes('"# Hull\\n\\nBluey, $& all.\\n\\nFrom a program."') && program.includes("true"), program);
  if (files) {
    const [file, bare, named] = await say(chat, tool("read", { path: "page" }), tool("run", { program: 'return await read({ path: "page" });' }), tool("read", { path: "./page:staged" }));
    check("read page is the file called page", file.includes("a file called page"), file);
    check("and in a program", bare.includes("a file called page"), bare);
    check("./page:staged is a file", named.includes("cannot read"), named);
    writeFileSync(join(dir, "call:x"), "a file called call:x");
    const [mine, unknown] = await say(chat, tool("read", { path: "./call:x" }), tool("read", { path: "call:x" }));
    check("./call:x is a file, and call:x is not", mine.includes("a file called call:x") && unknown.includes("labelled `call:x`"), `${mine}\n${unknown}`);
    const said = await say(chat, swap("notes.txt", "two", "2"), swap("notes.txt", "a hull", "2"),
      tool("run", { program: 'const path = "page:staged"; await write({ path, content: (await read({ path })).replace("a hull", "2") });' }),
      tool("write", { path: "new.txt", content: "one\ntwo\n" }), tool("write", { path: "new.txt", content: "two\none\n" }));
    said.forEach((s) => console.log(`      ${s.replace(/\s+/g, " ")}`));
    const [part, none, unstaged, made, turned] = said;
    check("a program changes part of a file, and its agent is told", part.includes("Wrote notes.txt: 1 line added, 1 removed."), part);
    check("one whose words are not there throws", none.includes("0 matches: a hull"), none);
    check("one that uses `replace` instead is told it changed nothing", unstaged.includes("Nothing changed: the page"), unstaged);
    check("a new file says it is new", made.includes("a new file: 2 lines added"), made);
    check("lines that only moved are not a change of lines", turned.includes("another order"), turned);
    drive("say", chat, tool("run", { program: 'const text = await read({ path: "notes.txt" }); await write({ path: "ready", content: "" }); await wait({ after: "8s" }); await write({ path: "notes.txt", content: text + "mine\\n" });' }));
    while (!existsSync(join(dir, "ready"))) await new Promise((r) => setTimeout(r, 200));
    writeFileSync(join(dir, "notes.txt"), "theirs\n");
    drive("settle", chat);
    const refused = (await results(chat)).at(-1);
    console.log(`      ${refused.replace(/\s+/g, " ")}`);
    check("a program's write over what changed since it read it is refused", refused.includes("has changed since you last saw it") && readFileSync(join(dir, "notes.txt"), "utf8") === "theirs\n", refused);
    writeFileSync(join(dir, "notes.txt"), "theirs too\n");
    const [stale] = await say(chat, tool("run", { program: 'await write({ path: "notes.txt", content: "mine" });' }));
    check("and over what changed since its agent saw it", stale.includes("has changed since you last saw it"), stale);
    writeFileSync(join(dir, "bytes"), Buffer.from([0xff, 0xfe, 0x0a]));
    const [bytes, blank] = await say(chat, tool("write", { path: "bytes", content: "\ufffd\ufffd\n" }), tool("write", { path: "blank.txt", content: "" }));
    [bytes, blank].forEach((s) => console.log(`      ${s}`));
    check("a write over what is not text says so", bytes.includes("over what was not text") && bytes.includes("(3 bytes)"), bytes);
    check("an empty file is empty", blank.includes("a new file: it is empty"), blank);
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
      tool("read", { ...address, background: "aside" }),
    );
    const fork = drive("log", chat).match(/child (\S+) "fork"/)[1];
    refused[2] = (await results(fork)).at(-1);
    for (const [i, how] of ["read", "a program's read", "a fork's read", "a read in the background"].entries())
      check(`${how} of https://… is refused`, refused[i]?.includes("opens only what its `path` lists"), refused[i]);
  }
  await say(chat, tool("compact_and_continue", { carry: `Packed.\nsay Done. ${tool("read", { path: "page:staged" })} ${tool("read", { path: call })}` }));
}

console.log("\n== a page written by more than one");
{
  const path = "page:staged";
  const content = (...paragraphs) => ["# Hull", ...paragraphs].join("\n\n");
  const chat = start("chat", dir, `${tool("write", { path, content: content("One.") })}\nsay Staged.`);
  const page = async () => (await say(chat, tool("run", { program: `return await read({ path: "${path}" })` })))[0];
  // A program that read the page, then waits while its agent writes it.
  drive("say", chat, [
    tool("run", { background: "slow", program: `const text = await read({ path: "${path}" }); await write({ path: "read", content: "" }); await wait({ after: "8s" }); await write({ path: "${path}", content: text + "\\n\\nThe program's." });` }),
    tool("wait", { after: "3s" }),
    tool("write", { path, content: content("One.", "The agent's.") }),
    tool("write", { path, content: content("One.", "The agent's.", "Again.") }),
    tool("wait", { on: ["slow"] }),
  ].join("\n"));
  drive("settle", chat);
  const slow = await results(chat);
  slow.slice(-3).forEach((s) => console.log(`      ${s.replace(/\s+/g, " ")}`));
  check("its own write after its own is taken", slow.at(-2).startsWith("Staged: "), slow.at(-2));
  check("its program's write over it is refused", slow.at(-1).includes("changed since you last saw it"), slow.at(-1));
  check("and the page is as the agent left it", (await page()).includes("Again.") && !(await page()).includes("The program's."), await page());

  const fork = (name, ...lines) => ({ name, mandate: [...lines, "say Done."].join("\n") });
  drive("say", chat, tool("spawn", { fork: [
    fork("first", tool("write", { path, content: content("The first fork's.") })),
    fork("second", tool("wait", { after: "4s" }), tool("write", { path, content: content("The second fork's.") }), tool("write", { path, content: content("The first fork's.", "The second fork's.") })),
  ] }));
  drive("settle", chat);
  const second = await results(drive("log", chat).match(/child (\S+) "second"/)[1]);
  second.slice(-2).forEach((s) => console.log(`      ${s.replace(/\s+/g, " ")}`));
  check("a fork's write over another's is refused, showing it the page", second.at(-2).includes("page:staged changed since you last saw it") && second.at(-2).includes("The first fork's."), second.at(-2));
  check("and then taken", second.at(-1).startsWith("Staged: "), second.at(-1));
  const [source, again] = await say(chat, tool("write", { path, content: content("The source's.") }), tool("write", { path, content: content("The source's.") }));
  console.log(`      ${source.replace(/\s+/g, " ")}`);
  check("so is their source's over theirs", source.includes("Refused") && source.includes("The second fork's."), source);
  check("and then taken", again.startsWith("Staged: "), again);
  check("the source was told that the page changed", JSON.stringify(await read(chat)).includes("Changed since you last saw them: page:staged"), "it was not");
  const [whole] = await say(chat, `${tool("write", { path, content: content("One response.") })} ${tool("write", { path, content: content("One response, twice.") })} ${tool("run", { program: `await write({ path: "${path}", content: "# Hull\\n\\nOne program." }); await write({ path: "${path}", content: "# Hull\\n\\nOne program, twice." });` })}`);
  check("one response writes it as often as it likes", whole.startsWith("Staged: ") && (await page()).includes("One program, twice."), await page());
  const [after] = await say(chat, tool("write", { path, content: content("After its program.") }));
  check("and its agent writes after its program", after.startsWith("Staged: "), after);
  await say(chat, tool("compact_and_continue", { carry: "say Compacted." }));
  const [packed] = await say(chat, tool("write", { path, content: content("After compacting.") }));
  check("and after it compacts", packed.startsWith("Staged: "), packed);
}

console.log("\n== a model alone");
{
  const chat = start("chat", dir, `${words}\nsay Noted.`);
  const label = (await say(chat, tool("find", { words, max_only: true })))[0].match(/max:\w+/g).at(-1);
  await say(chat, "He says it in a message.\nsay Noted.");
  const message = (await say(chat, tool("find", { words: "He says it in a message", max_only: true })))[0].match(/max:\w+/g).at(-1);
  drive("say", chat, tool("spawn", { start: { brief: "A brief.", quotes: [label, message], blank: [{ name: "alone", mandate: "say Alone." }] } }));
  drive("settle", chat);
  const entries = await read(drive("log", chat).match(/child (\S+) "alone"/)[1]);
  const texts = entries.flatMap((e) => (e.content && e.role === "user" ? JSON.parse(e.content) : [])).map((b) => b.text);
  console.log(`      ${JSON.stringify(texts)}`);
  check("it is given its brief, his words as he wrote them, and its mandate", texts.length === 4 && texts[1].startsWith(words) && texts[2].startsWith("He says it in a message.") && !texts.some((t) => t.startsWith("[")), JSON.stringify(texts));
  const spawn = (await tools(chat)).find((t) => t.name === "spawn").input_schema.properties;
  check("`spawn` starts one, and opens no chat with it", spawn.start.properties.blank && !spawn.chat.properties.role.enum.includes("blank"), JSON.stringify(spawn.chat));
  const [refused] = await say(chat, tool("spawn", { chat: { name: "talk", role: "blank", mandate: "say Hello." } }));
  check("asked to anyway, it says why not", refused.includes("no chat for Max"), refused);
}

console.log("\n== a page that takes 10 seconds");
const slow = { program: 'return await read({ path: "https://httpbin.org/delay/10" })' };
const chat = start("chat", dir, "Begin.\nsay Begun.");
const stopped = (await say(chat, `${tool("run", { ...slow, background: "slow" })} ${tool("stop", { call: "slow" })}`)).join("\n");
check("stopped, it ends at once", stopped.includes("Stopp") || stopped.includes("stop"), stopped);
drive("say", chat, tool("run", { ...slow, background: "again" }));
drive("down");
drive("up");
const [came] = (await say(chat, tool("wait", { on: ["again"] }))).slice(-1);
check("the brain stopped and started while one is fetched, it still comes", came.includes('"url": "https://httpbin.org/delay/10"'), came);
console.log(`\nOpen http://localhost:${port()}`);
process.exit(failed ? 1 : 0);
