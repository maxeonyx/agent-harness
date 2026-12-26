#!/usr/bin/env node
// An agent takes a secret out of the harness's history. A made-up token gets
// into it every way a real one does: a chat's first words, which name it, a
// command that prints it, one whose output is too long to show whole, a file
// and a picture an agent reads, a program's kept value, a sub-agent's
// mandate, a search, a seed of the brain's state. The agent looks for it with
// `redact`, which changes nothing, then takes it out, and the demo searches
// every file the harness keeps for it. The chat then goes on, is compacted, searched and reopened,
// and what prints the token again is stored without it. A second token is
// taken out with the name `secret-name` gives it, while somebody still reads
// the database as it was, which keeps old copies in its log: the brain is
// killed there, and the next one finishes. At the end that is lifted, and the
// token is stored as it is said. Every file is searched each time.
//
// Free (scripted), about 1 min; it leaves the brain up: open the link to see
// what stands where the token was.

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { crc32, deflateSync } from "node:zlib";
import { brain, check, end, tool, words } from "../chat.mjs";

// Made up here, and in no file of the repository.
const made = (as) => `${as}-${[...crypto.getRandomValues(new Uint8Array(15))].map((b) => b.toString(36).padStart(2, "0")).join("")}`;
const token = made("tok_demo"), second = made("tok_next");
const pause = (ms) => new Promise((r) => setTimeout(r, ms));

const { at, dir, drive, port, get, blocks, start, say, relaunch, task } = brain("redact");

// The files that hold `secret`, but for what the demo put in the chat's own
// directory. The brain's log names a chat by its first words, from before.
function holding(whole, ...known) {
  // A chat's name holds as much of it as there was room for.
  const secret = whole.slice(0, 20);
  const files = readdirSync(at, { recursive: true, withFileTypes: true }).filter((f) => f.isFile()).map((f) => join(f.parentPath, f.name));
  return files.filter((f) => !f.startsWith(`${dir}/`) && !known.includes(f.slice(at.length + 1)) && readFileSync(f).includes(secret)).map((f) => f.slice(at.length + 1));
}
const gone = (what, secret, ...known) => check(`${what}, no file the harness keeps holds it`, holding(secret, ...known).length === 0, holding(secret, ...known));

// A picture with the token in its bytes, where a camera writes its notes.
function picture() {
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]), size = Buffer.alloc(4), crc = Buffer.alloc(4);
    size.writeUInt32BE(data.length);
    crc.writeUInt32BE(crc32(body));
    return Buffer.concat([size, body, crc]);
  };
  const head = Buffer.from([0, 0, 0, 40, 0, 0, 0, 40, 8, 2, 0, 0, 0]);
  const pixels = deflateSync(Buffer.alloc(40 * 121, 99));
  return Buffer.concat([Buffer.from("\x89PNG\r\n\x1a\n", "latin1"), chunk("IHDR", head), chunk("tEXt", Buffer.from(`Comment\0${token}`)), chunk("IDAT", pixels), chunk("IEND", Buffer.alloc(0))]);
}

writeFileSync(join(dir, "env"), `TOKEN=${token}\n`);
writeFileSync(join(dir, "next"), second);
writeFileSync(join(dir, "picture.png"), picture());
writeFileSync(join(dir, "notes"), "Nothing yet.\n");

const chat = start("chat", dir, `TOKEN=${token} is for the deploy.\nsay I'll use it.`);
await say(chat, `Look around.
${tool("bash", { command: "cat env" })} ${tool("read", { path: "env" })} ${tool("read", { path: "picture.png" })}
${tool("bash", { command: "seq 9000; cat env; seq 9000" })}
${tool("run", { program: `await keep({ env: await read({ path: "${dir}/env" }) }); return "kept"` })}
${tool("spawn", { fork: [{ name: "deployer", mandate: `Deploy with TOKEN=${token}.\nsay Deployed with TOKEN=${token}.\nover` }] })}
${tool("find", { words: token })}`);
drive("down"); // which keeps a seed of the state
drive("up");
const everywhere = () => [/^brain\.sqlite(-wal)?$/, /^brain\.sqlite-said/, /^brain\.sqlite-seeds/].every((f) => holding(token).some((held) => f.test(held)));
await say(chat, `Search.\n${tool("find", { words: "for the deploy" })}`);
for (let i = 0; i < 20 && !everywhere(); i++) await pause(500); // the search file gathers what it writes
check(`it is all over: ${holding(token).join(", ")}`, everywhere());

const [unknown] = await say(chat, `Look.\n${tool("redact", { secret: "TOKEN=(\\S+)", in: "call:x" })}`);
check("a place that isn't there is refused, and says so", unknown.includes("No call is labelled"), unknown);
const [word] = await say(chat, `Look.\n${tool("redact", { secret: "(tool_use)", in: `chat:${chat}` })}`);
check("a word that messages are written in is refused", word.includes("can't be taken out"), word);
const [found] = await say(chat, `Look.\n${tool("redact", { secret: "TOKEN=(tok_\\w+-\\w+)", in: `chat:${chat}` })}`);
console.log(`\n== The first call said:\n\n${found}\n`);
const label = found.match(/`(secret:[0-9a-f]{8})`/)?.[1];
check("the first call gives it one label, its cut copies with it, and never says it", found.match(/`secret:/g)?.length === 1 && !found.includes(token.slice(0, 20)), found);
check("and changes nothing", everywhere(), holding(token));

const [taken] = await say(chat, `Take it out.\n${tool("redact", { secret: label, what: "the demo's deploy token" })}`);
console.log(`\n== The second said:\n\n${taken}\n`);
check("the second says it is out", taken.startsWith("It is out"), taken);
gone("once it is out", token, "brain.log");

const context = async () => (await blocks(chat)).map(words).join("\n");
const mask = /\[redacted \d+ \w+ \d+ by [^\]]*: the demo’s deploy token\]/;
check("the chat shows what stands in its place", mask.test(await context()), (await context()).slice(0, 300));
check("its name does too", mask.test((await get("/view")).rows[`Task:${chat}`]?.Task?.name ?? JSON.stringify((await task("deployer")).name) + (await context())));
const [again, kept, seen] = await say(chat, `Go on.
${tool("bash", { command: "cat env" })} ${tool("run", { program: "return (await kept()).env" })} ${tool("read", { path: "picture.png" })}`);
check("what prints it again is stored without it", mask.test(again), again);
check("what a program kept holds the mask", mask.test(kept), kept);
check("a picture that held it is still read", seen !== undefined, seen);
for (let i = 0; i < 40 && holding(token, "brain.log").length > 0; i++) await pause(500);
gone("printed again, and the machine's own store swept of it", token, "brain.log");
const [refused] = await say(chat, `Write it down.\n${tool("write", { path: "notes", content: again.match(mask)?.[0] ?? "" })}`);
check("a file isn't given the mask for the token", refused.includes("stands where a secret was taken out") && readFileSync(join(dir, "notes"), "utf8") === "Nothing yet.\n", refused);
const [hits] = await say(chat, `Search.\n${tool("find", { words: "for the deploy" })}`);
check("a search finds what stood around it", mask.test(hits), hits);
await say(chat, `Start again.\n${tool("compact_and_continue")}\n${tool("compact_and_continue", { carry: "The deploy goes on.\nsay Packed." })}`);
check("it compacts, and opens with its first words, masked", mask.test(await context()) && (await context()).includes("Packed."), await context());

rmSync(join(at, "brain.sqlite-seeds"), { recursive: true, force: true });
relaunch();
check("killed, and folding every record, the next brain opens the chat", (await context()).includes("Packed."), await context());

// The second token, with a reader that holds the log.
const [, name] = (await say(chat, `Another.\n${tool("bash", { command: "cat next" })}\n${tool("bash", { command: "secret-name < next" })}`)).map((r) => r.trim().split("\n")[0]);
check("`secret-name` names it without saying it", /^secret:\d+\.[0-9a-f]{4}\.[0-9a-f]{64}$/.test(name), name);
const [named] = await say(chat, `Look.\n${tool("redact", { secret: name })}`);
const next = named.match(/`(secret:[0-9a-f]{8})`/)?.[1];
check("a look finds it by that name", next !== undefined, named);
const reader = new DatabaseSync(join(at, "brain.sqlite"), { readOnly: true });
reader.exec("BEGIN; SELECT count(*) FROM value;");
drive("say", chat, `Take it out.\n${tool("redact", { secret: next, what: "the next token" })}`);
await pause(4000);
check("while somebody reads the database as it was, its log still holds it", holding(second).includes("brain.sqlite-wal"), holding(second));
check("and the call says nothing yet", !(await context()).includes("It is out."));
process.kill(Number(readFileSync(join(at, "pid"), "utf8")), "SIGKILL");
reader.exec("COMMIT");
reader.close();
drive("up");
drive("settle", chat);
check("killed there, the next brain finishes, and answers the call", (await context()).includes("It is out."), (await context()).slice(-600));
gone("then", second);

const by = (await blocks(chat)).map(words).join("\n").match(/\[redacted [^\]]*(call:\w+): the next token\]/)?.[1];
const [lifted, printed] = await say(chat, `It was the wrong one.\n${tool("redact", { lift: by })}\n${tool("bash", { command: "cat next" })}`);
check("lifted, it is stored as it is printed", lifted.includes("Lifted") && printed.includes(second), `${lifted}\n${printed}`);
check("every record was read, each time", !readFileSync(join(at, "brain.log"), "utf8").includes("unread"));

console.log(`\nOpen http://localhost:${port()}/#${chat}`);
end();
