#!/usr/bin/env bash
# What a task's row weighs while it works, when its mandate is long. One
# chat on the scripted model, whose mandate is three short steps and 60 kB
# of notes holding the word "quokkaburra" and nothing else of it: it runs
# two `sleep 1` calls and says it is done. A tab's link is recorded
# meanwhile, and every Step that sets the chat's row is weighed: each must
# be under 10 kB, as its mandate is not on the row (the row names its value,
# `/mandate/<id>/<value>` serves it, never stored) and its legs are a row
# of their own, sent when one begins. Its last reply reports the plan's
# 5-hour window 90% used, which sets the usage row alone (under 1 kB, the
# harness row not resent), over the brain's cap of 50%, so a second chat,
# whose mandate holds "numbatnoodle", waits unread. Then `/find` finds both
# words, and in one page the first chat's hover and find show its mandate;
# Max edits its first message to one holding "wombatwhistle", and its hover
# shows the new mandate, and the unread chat's card shows its own. It runs
# on the test brain `lean-rows` and leaves it running.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain lean-rows "${@:2}"; }
at=.drive.ignore/lean-rows
drive down --wipe
drive up --cap 50/
mkdir -p "$at/dir"
port=$(cat "$at/port")
fails=0
fail() { echo "FAIL $*"; fails=$((fails + 1)); }

notes=$(for i in $(seq 600); do echo "note $i: the quokkaburra is a bird of this mandate alone, and these notes are only to make it long."; done)
node -e '
  const ws = new WebSocket(`ws://127.0.0.1:${process.argv[1]}/link?replica=${"ab".repeat(8)}`), out = [];
  ws.onmessage = (m) => { if (m.data) out.push(String(m.data)); };
  setTimeout(() => { ws.close(); require("fs").writeFileSync(process.argv[2], out.join("\n") + "\n"); }, 12000);
' "$port" "$at/link.jsonl" &
recorder=$!
sleep 1
chat=$(drive chat chat "$PWD/$at/dir" "tool bash {\"command\": \"sleep 1\"}
tool bash {\"command\": \"sleep 1\"}
used 90/10 say Done.
$notes")
drive settle "$chat" >/dev/null
wait "$recorder"

echo "== the link while it worked: each Step that set task:$chat"
node -e '
  const [file, chat] = process.argv.slice(1);
  const lines = require("fs").readFileSync(file, "utf8").trim().split("\n");
  const view = lines.find((l) => l.startsWith("{\"View\""));
  console.log(`  the View: ${(view.length / 1e3).toFixed(1)} kB`);
  const steps = lines.filter((l) => l.startsWith("{\"Step\"")).map((l) => ({ bytes: l.length, keys: JSON.parse(l).Step.set.map(([k]) => k) }))
    .filter((s) => s.keys.includes(`task:${chat}`));
  for (const s of steps) console.log(`  ${(s.bytes / 1e3).toFixed(1)} kB: ${s.keys.join(", ")}`);
  const heaviest = Math.max(...steps.map((s) => s.bytes));
  if (steps.length < 3) { console.log(`FAIL only ${steps.length} Steps set its row`); process.exit(1); }
  if (heaviest > 10e3) { console.log(`FAIL the heaviest weighs ${(heaviest / 1e3).toFixed(1)} kB: budget 10 kB`); process.exit(1); }
  console.log(`  the heaviest ${(heaviest / 1e3).toFixed(1)} kB: within 10 kB`);
' "$at/link.jsonl" "$chat" || fails=$((fails + 1))

echo "== its last reply's usage reading: the usage row alone, under 1 kB; the harness row never resent"
node -e '
  const lines = require("fs").readFileSync(process.argv[1], "utf8").trim().split("\n");
  const sets = lines.filter((l) => l.startsWith("{\"Step\"")).flatMap((l) => JSON.parse(l).Step.set);
  const usage = sets.filter(([k]) => k === "usage").map(([, row]) => JSON.stringify(row).length);
  const harness = sets.filter(([k]) => k === "harness").length;
  console.log(`  usage rows sent: ${usage.map((b) => `${b} B`).join(", ") || "none"}; harness rows resent: ${harness}`);
  if (!usage.length) { console.log("FAIL no Step set the usage row"); process.exit(1); }
  if (Math.max(...usage) >= 1000) { console.log("FAIL a usage row weighs 1 kB or more"); process.exit(1); }
  if (harness) { console.log("FAIL a usage reading resent the harness row"); process.exit(1); }
' "$at/link.jsonl" || fails=$((fails + 1))

mandate_of() { curl -s "http://127.0.0.1:$port/view" | jq -r --arg k "task:$1" '.rows[$k].Task.mandate'; }
echo "== its row names its mandate's value; /mandate/$chat/<value> serves it"
value=$(mandate_of "$chat")
echo "  the value: $value"
curl -s -D "$at/mandate.headers" -o "$at/mandate.txt" "http://127.0.0.1:$port/mandate/$chat/$value"
head -1 "$at/mandate.headers"; grep -i "^cache-control" "$at/mandate.headers" || true
echo "  $(wc -c <"$at/mandate.txt") bytes, its first line: $(head -1 "$at/mandate.txt")"
grep -q quokkaburra "$at/mandate.txt" || fail "/mandate/$chat/$value does not hold the mandate"
grep -qi "^cache-control: no-store" "$at/mandate.headers" || fail "/mandate/$chat/$value may be stored, and it is agent output"

echo "== a second chat, held unread by the cap"
unread=$(drive chat chat "$PWD/$at/dir" "say The numbatnoodle is this chat's alone.")
sleep 2
curl -s "http://127.0.0.1:$port/view" | jq -c --arg k "task:$unread" '.rows[$k].Task | {name, head, waiting: (.waiting | tostring | .[0:120])}'

for word in quokkaburra numbatnoodle; do
  echo "== /find?q=$word"
  curl -s "http://127.0.0.1:$port/find?q=$word" | jq -c '.[] | {task, entry, snippet: .snippet.match}'
done
curl -s "http://127.0.0.1:$port/find?q=quokkaburra" | jq -e --arg c "$chat" 'any(.[]; .task == $c)' >/dev/null || fail "/find does not find the first chat's mandate's word"
curl -s "http://127.0.0.1:$port/find?q=numbatnoodle" | jq -e --arg c "$unread" 'any(.[]; .task == $c)' >/dev/null || fail "/find does not find the unread chat's mandate's word"

echo "== the page: the chat's hover and find; Max edits its first message; its hover again; the unread chat's card"
tipped='(async () => { for (let i = 0; i < 50 && !/WORD/.test(document.querySelector("#tip .m")?.innerText); i++) await new Promise((r) => setTimeout(r, 100)); return document.querySelector("#tip .m")?.innerText; })()'
shown=$(flock "$HOME/agent-harness-workspace/ui-feedback/chromium.ignore.lock" node dev/drive.mjs page --brain lean-rows \
  hover "a[href=\"#$chat\"]" wait "#tip .m" eval "document.querySelector('#tip .m').innerText" \
  key Escape key / type "#find" quokkaburra wait "#found .hit" eval "document.querySelector('#found').innerText" key Escape \
  open "$chat" click ".mv[title^=\"Edit this message\"]" \
  eval "(b => { b.value = ''; b.dispatchEvent(new Event('input', { bubbles: true })); return 'cleared'; })(document.querySelector('.box textarea'))" \
  type ".box textarea" "say The wombatwhistle replaced it." key Enter key Enter sleep 2000 key Escape \
  hover "a[href=\"#$unread\"]" hover "a[href=\"#$chat\"]" wait "#tip .m" eval "${tipped//WORD/wombatwhistle}" \
  open "$unread" text numbatnoodle eval "'the unread card: ' + [...document.querySelectorAll('.entry')].map((e) => e.innerText).find((x) => /numbatnoodle/.test(x))?.slice(0, 80)" 2>&1 | grep '^"') || true
echo "$shown"
[ "$(grep -c quokkaburra <<<"$shown")" = 2 ] || fail "the hover and find do not both show the mandate"
grep -q wombatwhistle <<<"$shown" || fail "after the edit, the hover does not show the new mandate"
grep -q "unread card: .*numbatnoodle" <<<"$shown" || fail "the unread chat's card does not show its mandate"
edited=$(mandate_of "$chat")
echo "== after the edit its row names $edited"
curl -s "http://127.0.0.1:$port/mandate/$chat/$edited" | grep -q wombatwhistle || fail "/mandate/$chat/$edited does not hold the edited mandate"
code=$(curl -s -o /dev/null -w "%{http_code}" "http://127.0.0.1:$port/mandate/$chat/$value")
echo "  the old value's URL: $code"
[ "$code" = 404 ] || fail "/mandate/$chat/$value still serves the replaced mandate"

echo
echo "Open http://localhost:$port/#$chat; end it with: node dev/drive.mjs down --brain lean-rows"
[ "$fails" = 0 ] && echo PASS || { echo "$fails failed"; exit 1; }
