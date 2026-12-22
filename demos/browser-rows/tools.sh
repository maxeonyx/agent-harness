#!/usr/bin/env bash
# The browser's tools on the scripted model, free: called one at a time,
# then from programs, on the members page (site.mjs). Shows a menu's items
# coming back with their refs, an ambiguous selector refused, a question
# nobody said how to answer failing its call, and a program's clicks told
# whether or not it returned them. Then, on the same brain, a tool from
# before (`browser`) run by a chat of a build before, if BEFORE=DIR names one.
#
#   [HARNESS_BUILD=DIR] [BEFORE=DIR] demos/browser-rows/tools.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
brain=browser-tools
drive() { node dev/drive.mjs "$1" --brain "$brain" "${@:2}"; }
port=${SITE_PORT:-4783}
mkdir -p target
node demos/browser-rows/site.mjs "$port" > "target/$brain-site.log" 2>&1 &
site=$!
trap 'kill $site; drive down' EXIT
script() {
  PORT=$port node --input-type=module -e '
import { readFileSync } from "node:fs";
for (const line of readFileSync(0, "utf8").trim().split(/\n(?=> )/)) {
  const calls = line.slice(2).split(/\n(?=& )/).map((c) => c.replace(/^& /, ""));
  console.log(calls.map((c) => {
    const [, name, rest] = /^(\w+)\s*([^]*)$/.exec(c);
    if (name === "say") return `say ${rest}`;
    const input = ["run", "browser"].includes(name) ? { [name === "run" ? "program" : "script"]: rest } : JSON.parse(rest.replace("PORT", process.env.PORT));
    return `tool ${name} ${JSON.stringify({ ...input, summary: name })}`;
  }).join(" "));
}'
}
drive down --wipe
drive up
echo "== the tools, directly and in programs"
chat=$(drive chat browser - "$(script <<'S'
> tab {"url":"http://127.0.0.1:PORT/","background":"members"}
& look {"tab":"members"}
> click {"tab":"members","element":"@8"}
> click {"tab":"members","element":"#remove"}
> click {"tab":"members","element":"#no"}
> click {"tab":"members","element":".save"}
> fill {"tab":"members","element":"@6","text":"Teams"}
> run for (const [seats, plan, save] of [["@5", "@6", "@7"], ["@13", "@14", "@15"]]) {
  await fill({ tab: "members", element: seats, text: "5" });
  await fill({ tab: "members", element: plan, text: "Team" });
  await click({ tab: "members", element: save });
}
return "saved both";
> run const tab = "members";
await Promise.all([fill({ tab, element: "@17", text: "5" }), fill({ tab, element: "@18", text: "Team" }), click({ tab, element: "@19" })]);
const rows = await evaluate({ tab, script: "[...document.querySelectorAll('tbody tr')].map((r) => [r.cells[0].textContent, r.querySelector('input').value])" });
await screenshot({ tab });
return rows.filter(([, seats]) => seats === "5");
> run const tab = "members";
await click({ tab, element: "@56" });
await click({ tab, element: "#archive" });
return "archived";
> run const tab = "members";
await click({ tab, element: "@56" });
await click({ tab, element: "#archive", accept: true });
await wait_for({ tab, script: "document.body.innerText.includes('(archived)')" });
return "archived";
> tabs {}
& press {"tab":"members","key":"Tab"}
& goto {"tab":"members","url":"http://127.0.0.1:PORT/"}
> stop {"call":"members"}
> say Done.
S
)")
drive settle "$chat" --timeout 300
drive log "$chat" --full
if [ -n "${BEFORE:-}" ]; then
  echo "== a chat begun on the build before"
  drive down --wipe
  HARNESS_BUILD=$BEFORE drive up
  old=$(drive chat browser - "$(script <<'S'
> tab {"url":"http://127.0.0.1:PORT/","background":"members"}
& browser const t = tab("members"); t.waitFor("table"); t.click("tbody tr:nth-child(2) .more"); return "menu open";
> say Waiting.
S
)")
  drive settle "$old"
  drive up
  drive say "$old" "$(script <<'S'
> browser const t = tab("members"); t.accept(); t.click("#archive"); return t.look("#said") + tabs().length;
> page {"tab":"members","script":"return document.title"}
> screenshot {"tab":"members"}
> stop {"call":"members"}
> say Done.
S
)"
  drive settle "$old"
  drive log "$old" --full | sed -n '/Waiting/,$p'
fi
echo "== the server's log"
cat "target/$brain-site.log"
