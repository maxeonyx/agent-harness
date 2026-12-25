#!/usr/bin/env bash
# What Max and an agent say after its page. A scripted chat presents a long
# page, he asks something from it, and the agent answers with `message` to
# `max` and works on:
#   (a) from the page's end, his words stay in view below the page, and the
#       answer comes into view below them;
#   (b) from mid-page, in a small window and with four of them, the page
#       stays where it was under his eyes, a press of "N new" takes him to
#       them, and he can still scroll to the page's last line;
#   (c) after a compaction they are still there; his next page takes their
#       place, and the history above has them.
# Prints each measure, screenshots into $SHOTS (default
# demos/told/shots.ignore), and fails if one is wrong. Runs on the test brain
# `told` (dev/drive.mjs) on the scripted model, and ends it.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain told "${@:2}"; }
shots=${SHOTS:-demos/told/shots.ignore}
dir=target/told-demo
mkdir -p "$shots" "$dir"
drive up
trap 'drive down --wipe' EXIT

body=$(for n in $(seq 1 14); do printf '## Section %s\n\nParagraph %s of the page: what the agent found, said at enough length that each section takes a few lines on a phone and a couple on a desktop, so the page runs past one screen.\n\n' "$n" "$n"; done)
page="tool write $(jq -cn --arg body "$body" '{path: "page:staged", content: $body}')
tool present {}"
tell() { echo "tool message $(jq -cn --arg words "$1" '{to: "max", words: $words, summary: "answer Max"}')"; }
work='tool bash {"command": "sleep 5", "summary": "go on with the rest"}'
chat() { local c; c=$(drive chat chat "$dir" "$page"); drive settle "$c" --timeout 120 >/dev/null; echo "$c"; }
a=$(chat) b=$(chat)

failed=0
check() { if [[ $(grep -oP "^\"\Q$1\E \K[^\"]*" <<<"$3") == "$2" ]]; then echo "ok   $1: $2"; else echo "FAIL $1, not $2: $(grep "$1" <<<"$3" || true)"; failed=1; fi; }
IFS=$'\n'; set -f
view='const v = document.querySelector(".scroll"), r = (e) => e.getBoundingClientRect(), told = [...document.querySelectorAll(".told > :not(.said)")], his = [...document.querySelectorAll(".told > .said")];'
m() { printf '%s\n' eval "(() => { $view return \"$1 \" + ($2); })()"; }
inview='told.length > 0 && r(told.at(-1)).bottom <= r(v).bottom && r(told.at(-1)).top >= r(v).top'

out=$(drive page --timeout 60 open "$a" wait ".sheet h2" sleep 1500 \
  eval "(() => { $view v.scrollTop = v.scrollHeight; return 'end'; })()" \
  type textarea "$(tell 'Yes, I can use `sudo` here, so I raised the limit myself.') $work
${page/Paragraph 1 of/The new version of}" click .send sleep 900 click .send sleep 700 $(m "(a) his words" 'his.length === 1 && r(his[0]).top < r(v).bottom && r(his[0]).bottom > r(v).top') \
  sleep 2300 shot "$shots/a-end.png" $(m "(a) in view" "$inview") \
  reply sleep 1500 $(m "(c) next page" 'told.length + his.length') $(m "(c) in the history" '[...document.querySelectorAll(".log .prose")].filter((e) => e.textContent.includes("raised the limit")).length'))
check "(a) his words" true "$out"
check "(a) in view" true "$out"
check "(c) next page" 0 "$out"
check "(c) in the history" 1 "$out"

four=$(for n in 1 2 3 4; do tell "Answer $n: said in a line or two, while the rest of the work goes on, for him to read without the page."; done | tr '\n' ' ')
mid='[...document.querySelectorAll(".sheet h2")].find((e) => e.textContent === "Section 6")'
out=$(drive page --timeout 60 --size 900x480 open "$b" wait ".sheet h2" sleep 1500 \
  type textarea "$four $work
tool compact_and_continue $(jq -cn '{carry: "tool bash {\"command\": \"sleep 9\"}", summary: "Compact"}')" click .send sleep 900 \
  eval "(() => { $view v.scrollTop += r($mid).top - r(v).top - 100; return 'mid'; })()" \
  click .send sleep 3000 $(m "(b) moved" "Math.round(r($mid).top - r(v).top - 100) + 0") shot "$shots/b-mid.png" \
  click .news sleep 1500 $(m "(b) pressed" "$inview") shot "$shots/b-pressed.png" sleep 5000 $(m "(c) compacted" 'told.length') \
  eval "(() => { $view const l = document.querySelector('.sheet').lastElementChild; v.scrollTop += r(l).bottom - r(v).bottom + 20; return 'last'; })()" sleep 500 \
  $(m "(b) last line" 'r(document.querySelector(".sheet").lastElementChild).bottom < r(v).bottom') shot "$shots/b-last.png")
check "(b) moved" 0 "$out"
check "(b) pressed" true "$out"
check "(c) compacted" 4 "$out"
check "(b) last line" true "$out"
exit $failed
