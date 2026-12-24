#!/usr/bin/env bash
# A chat's context is read by entry range. A scripted chat says a few
# things; then:
#   - a new entry costs its own bytes: `?after=` the head before it is the
#     new entries alone, set against the whole context;
#   - ranges join up to the whole: the context read back to front, a few
#     entries at a time with `?before=`, and one `?around=`, equal the
#     whole entry for entry;
#   - a compacted chat resets cleanly: `?after=` its head before the
#     compaction answers its new context whole, marked as a reset;
#   - agent output is never stored: the context, the root's values and the
#     mandate go out no-store, nosniff and sandboxed;
#   - the page reads on: with the chat open, a reply makes the page fetch
#     the context after the head it held, and the root's values only when
#     the system prompt is opened; a compaction then makes the same fetch,
#     answered as a reset, and the log draws the new context afresh.
# Free (scripted), on the test brain `context-range`, about a minute.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain context-range "${@:2}"; }
at=.drive.ignore/context-range
dir=target/context-range-demo
rm -rf "$dir"
mkdir -p "$dir"
fail() { echo "FAIL: $*" >&2; exit 1; }
trap 'drive down' EXIT
drive down --wipe
drive up
port=$(cat "$at/port")
get() { curl -sf "http://127.0.0.1:$port$1"; }
head_of() { get /view | jq -r --arg k "task:$1" '.rows[$k].Task.head'; }

chat=$(drive chat chat "$dir" 'say One.')
drive settle "$chat" >/dev/null
for n in Two Three Four; do
  drive say "$chat" "say $n." >/dev/null
  drive settle "$chat" >/dev/null
done
before=$(head_of "$chat")
drive say "$chat" 'say Five.' >/dev/null
drive settle "$chat" >/dev/null
now=$(head_of "$chat")

echo "== a new entry costs its own bytes"
whole=$(get "/context/$now?after=")
after=$(get "/context/$now?after=$before")
n=$(jq '.length' <<<"$whole")
echo "  the whole context: $n entries, $(wc -c <<<"$whole") bytes"
echo "  after the head before the reply: $(jq '.entries | length' <<<"$after") entries, $(wc -c <<<"$after") bytes: $(jq -c '{at, length, reset}' <<<"$after")"
jq -e --argjson w "$whole" '.reset == false and .entries == $w.entries[.at:]' <<<"$after" >/dev/null \
  || fail "?after=$before is not the whole context's entries after it"
own=$(jq -c --argjson a "$(jq '.at' <<<"$after")" '.entries[$a:]' <<<"$whole" | wc -c)
echo "  those entries alone, cut from the whole: $own bytes"

echo "== ranges join up to the whole"
pages=0 joined='[]' from=$now
pieces=$(get "/context/$now?limit=2")
while :; do
  pages=$((pages + 1))
  joined=$(jq -c --argjson p "$pieces" '$p.entries + .' <<<"$joined")
  [ "$(jq '.at' <<<"$pieces")" -gt 0 ] || break
  from=$(jq -r '.entries[0].id' <<<"$pieces")
  pieces=$(get "/context/$now?before=$from&limit=2")
done
jq -e --argjson j "$joined" '.entries == $j' <<<"$whole" >/dev/null || fail "the pages read back with ?before= do not join up to the whole"
echo "  $pages pages of 2, read back to front with ?before=, equal the whole's $n entries"
mid=$(jq -r '.entries[3].id' <<<"$whole")
around=$(get "/context/$now?around=$mid&limit=3")
jq -e --argjson w "$whole" '.at == 2 and .entries == $w.entries[2:5]' <<<"$around" >/dev/null || fail "?around= entry 3 is not entries 2 to 4"
echo "  ?around= entry 3, limit 3: entries 2 to 4"
code=$(curl -s -o /dev/null -w "%{http_code}" "http://127.0.0.1:$port/context/$now?after=$before&before=$before")
[ "$code" = 400 ] || fail "a range with two entries to count from answered $code, not 400"
echo "  two entries to count from: 400, $(curl -s "http://127.0.0.1:$port/context/$now?after=$before&before=$before" | cut -c1-90)…"

echo "== a compacted chat resets cleanly"
compacting=$(drive chat chat "$dir" 'tool bash {"command": "echo step one"}
tool compact_and_continue {"carry": "Step one done.\nsay Step one is done."}')
drive settle "$compacting" >/dev/null
old=$(get "/context/$compacting?after=" | jq -r '.entries | map(select(.by // [] | any(.by == "compacted"))) | .[0].by | map(select(.by == "compacted")) | .[0].from')
[ "$old" != null ] || fail "chat $compacting did not compact"
new=$(head_of "$compacting")
reset=$(get "/context/$new?after=$old")
echo "  ?after= the head it compacted away from: $(jq -c '{at, length, reset, entries: (.entries | length)}' <<<"$reset")"
jq -e --argjson w "$(get "/context/$new?after=")" '.reset and .at == 0 and .entries == $w.entries' <<<"$reset" >/dev/null \
  || fail "?after= a head the compaction left is not the new context whole, marked reset"

echo "== agent output is never stored"
system=$(jq -r '.entries[0].system.value' <<<"$whole")
value=$(get /view | jq -r --arg k "task:$chat" '.rows[$k].Task.mandate')
for path in "/context/$now?after=$before" "/value/$system" "/mandate/$chat/$value"; do
  headers=$(curl -s -D - -o /dev/null "http://127.0.0.1:$port$path" | tr -d '\r')
  for want in "Cache-Control: no-store" "X-Content-Type-Options: nosniff" "Content-Security-Policy: sandbox"; do
    grep -qi "^$want$" <<<"$headers" || fail "$path lacks $want"
  done
  echo "  $path: no-store, nosniff, sandbox"
done

echo "== the page reads on from the head it holds"
drive page open "$chat" text "Five." \
  eval 'performance.clearResourceTimings(); "cleared"' \
  type ".compose textarea" "say Six." key Enter sleep 500 key Enter text "Six." reply sleep 1000 \
  eval 'JSON.stringify(performance.getEntriesByType("resource").filter((r) => /\/(context|value)\//.test(r.name)).map((r) => [new URL(r.name).pathname + new URL(r.name).search, r.encodedBodySize]))' \
  click ".log .fold .head" wait ".log .fold .section" \
  eval 'JSON.stringify(performance.getEntriesByType("resource").filter((r) => /\/value\//.test(r.name)).map((r) => [new URL(r.name).pathname, r.encodedBodySize]))' \
  eval 'performance.clearResourceTimings(); "cleared"' \
  type ".compose textarea" 'tool compact_and_continue {"carry": "Kept.\nsay Seven."}' key Enter sleep 500 key Enter text "Seven." reply wait ".log .divider" \
  eval 'JSON.stringify({ fetched: performance.getEntriesByType("resource").filter((r) => /\/context\//.test(r.name)).map((r) => new URL(r.name).search), divider: document.querySelector(".log .divider")?.textContent, drawn: document.querySelectorAll(".log .chunk").length })' \
  | grep '^"' | tee "$at/fetched.txt"
fetched=$(sed -n 2p "$at/fetched.txt" | jq -r 'fromjson | .[] | .[0]')
grep -q "?after=" <<<"$fetched" || fail "the page fetched no ?after= range on the reply"
grep -qv "?after=" <<<"$fetched" && fail "the page fetched more than ranges after what it held: $fetched"
[ "$(sed -n 3p "$at/fetched.txt" | jq 'fromjson | length')" -ge 2 ] || fail "opening the system prompt fetched no values"
echo "  on the reply the page fetched only ranges after what it held, and the root's values when opened"
compacted=$(sed -n 5p "$at/fetched.txt" | jq -c 'fromjson')
echo "  compacted while open: $compacted"
jq -e '(.fetched | length) > 0 and all(.fetched[]; test("[?&]limit=[0-9]+&")) and (.divider | test("Compacted"))' <<<"$compacted" >/dev/null \
  || fail "a compaction while the chat was open read a context without a limit, or drew no divider"
echo "PASS"
