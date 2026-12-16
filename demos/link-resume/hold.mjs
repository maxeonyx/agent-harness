#!/usr/bin/env node
// What a brain answers to a link's first frame, on a throwaway brain.
//
//   node demos/link-resume/hold.mjs [--brain NAME]
//
// Starts the brain NAME (default `link-resume`) with `dev/drive.mjs up`, on
// the scripted model, with two chats on it, and links to it as a tab does:
//
// - no `&hold`: a whole View;
// - `&hold` and an empty Hold (a cold tab): a Step setting every row, with
//   the tab's standing, removing nothing;
// - `&hold` and a Hold naming rows this brain never had (another brain's
//   task, its legs, a draft) beside a row it has with the wrong digest: a
//   Step setting every row, with those three keys gone;
// - `&hold` and a first frame that is not a Hold (words, a record, a
//   binary frame): the link ends, and the brain's log names why;
// - `&hold` and no first frame, as from a phone that dropped after the
//   handshake: the brain ends the link after 8 s, and its log says so.
//
// The brain is left running; `node dev/drive.mjs down --brain NAME` ends it.
// A page resuming from the rows it holds is `demos/app-perf/measure.mjs
// --only relink`.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const repo = path.resolve(path.dirname(new URL(import.meta.url).pathname), "../..");
const args = process.argv.slice(2);
const name = args.includes("--brain") ? args[args.indexOf("--brain") + 1] : "link-resume";
const drive = (...a) => execFileSync("node", [path.join(repo, "dev/drive.mjs"), ...a, "--brain", name], { encoding: "utf8" });
drive("up");
const port = fs.readFileSync(path.join(repo, ".drive.ignore", name, "port"), "utf8").trim();
const logFile = path.join(repo, ".drive.ignore", name, "brain.log");
const work = path.join(repo, ".drive.ignore", name, "work");
fs.mkdirSync(work, { recursive: true });
for (const i of [1, 2]) drive("chat", "engineer", work, `Chat ${i}: a row for the Hold to name.`);

const replica = () => [...crypto.getRandomValues(new Uint8Array(8))].map((b) => b.toString(16).padStart(2, "0")).join("");
// The link's first rows, or "ended" if it closed first.
function link(query, first) {
  return new Promise((ok, no) => {
    const ws = new WebSocket(`ws://127.0.0.1:${port}/link?replica=${replica()}${query}`);
    const timer = setTimeout(() => { ws.close(); no(new Error(`no answer on /link?…${query} in 10 s`)); }, 10_000);
    ws.onopen = () => { if (first !== undefined) ws.send(first); };
    ws.onmessage = (m) => { if (!m.data) return; clearTimeout(timer); ws.close(); ok(JSON.parse(m.data)); };
    ws.onclose = () => { clearTimeout(timer); ok("ended"); };
  });
}

const failures = [];
const check = (what, ok, saw) => { console.log(`${ok ? "ok  " : "FAIL"} ${what}: ${saw}`); if (!ok) failures.push(what); };
const keys = (d) => d.Step.set.map(([k]) => k).sort();

const view = await link("");
const rows = Object.keys(view.View?.rows ?? {}).sort();
check("no &hold gets a whole View", view.View !== undefined && rows.length >= 4, view.View ? `a View of ${rows.length} rows (${rows.join(", ")})` : JSON.stringify(view).slice(0, 80));

const cold = await link("&hold", "{}");
check("an empty Hold gets a Step of every row, with standing", cold.Step && keys(cold).join() === rows.join() && cold.Step.gone.length === 0 && cold.Step.standing !== null,
  cold.Step ? `sets ${cold.Step.set.length}, gone ${cold.Step.gone.length}, standing ${JSON.stringify(cold.Step.standing)}` : JSON.stringify(cold).slice(0, 80));

const foreign = ["task:00000000deadbeef.1.0", "legs:00000000deadbeef.1.0", "draft:00000000deadbeef.2.0"];
const hold = Object.fromEntries([...foreign.map((k) => [k, "0123456789abcdef"]), [rows[0], "0000000000000000"]]);
const other = await link("&hold", JSON.stringify(hold));
check("rows this brain never had are gone; a wrong digest is set", other.Step && other.Step.gone.sort().join() === [...foreign].sort().join() && keys(other).join() === rows.join(),
  other.Step ? `sets ${other.Step.set.length}, gone [${other.Step.gone.join(", ")}]` : JSON.stringify(other).slice(0, 80));

const before = fs.readFileSync(logFile, "utf8").length;
for (const [what, first] of [["words", "not a hold"], ["a record", JSON.stringify({ Record: {} })], ["a binary frame", new Uint8Array([1, 2, 3])]]) {
  const got = await link("&hold", first);
  check(`${what} as the first frame ends the link`, got === "ended", got === "ended" ? "ended" : JSON.stringify(got).slice(0, 80));
}
const waited = Date.now();
const silent = await link("&hold");
check("no first frame ends the link", silent === "ended", silent === "ended" ? `ended after ${((Date.now() - waited) / 1000).toFixed(1)} s` : JSON.stringify(silent).slice(0, 80));
const said = fs.readFileSync(logFile, "utf8").slice(before).split("\n").filter((l) => l.includes("resuming link"));
check("the brain's log names each", said.length === 4, `\n  ${said.join("\n  ")}`);

process.exit(failures.length ? 1 : 0);
