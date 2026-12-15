#!/usr/bin/env bash
# What the chat shows of a Stop, at once, and Edit's box. On the scripted
# model, a chat streams a slow reply and Max presses Stop mid-stream: the
# reply stays in the log as far as it got, marked Stopped. He asks for
# `sleep 60` and presses Stop mid-call: the call's row says Stopped at
# once, in grey, not red. He writes again, and once the agent has read the
# cut call its row still says Stopped, not Failed. Then he presses Edit on
# his last message: from the press until 2 s after, every frame has his
# message as the box's text, nothing staged above it, and Send neither
# greyed nor "changed on another device". It prints each check, leaves
# screenshots in .drive.ignore/stop-marks/ (desktop and phone after each
# Stop, the box 100 ms and 1 s after Edit), fails if any check failed, and
# leaves the brain `stop-marks` running.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain stop-marks "${@:2}"; }
at=$PWD/.drive.ignore/stop-marks
drive down --wipe
drive up
mkdir -p "$at"
# Stop is a ball of the chat's blob: what its tap does, by the page's own modules.
stop='(async () => { const src = document.querySelector("script[type=module]").src;
  const [a, m, tab] = await Promise.all(["actions.js", "map.js", "tab.js"].map((f) => import(new URL(f, src))));
  return `stop: ${await tab.act(a.controlsOf(m.byId[location.hash.slice(1)]).find((c) => c.label === "Stop").facts) || "sent"}`; })()'
failed=0
# Each check is an eval printing `"name: what it saw"`; it passes when
# what it saw is `want`.
check() {
  local line
  line=$(echo "$1" | grep -o "\"$2: [^\"]*\"" | tr -d '"')
  if [ "$line" = "$2: $3" ]; then echo "ok    $line"; else echo "FAIL  ${line:-$2: no answer} (want $3)"; failed=1; fi
}
# The status on the last call's row, and whether it draws red.
row='(() => { const s = [...document.querySelectorAll(".log .fold .st")].at(-1); return `row: ${s?.textContent} ${s?.classList.contains("bad") ? "red" : "quiet"}`; })()'
cut='`reply: ${document.querySelector(".log").innerText.includes("Line 3 of 30") ? "kept" : "gone"}`'

echo "== mid-stream: Stop while the reply streams"
out=$(drive page chat chat "slow 300 long 30" sleep 6000 eval "$stop" sleep 1200 \
  shot "$at/1-stopped-mid-stream.png" eval "$cut")
id=$(echo "$out" | sed -n 's/^chat //p')
check "$out" reply kept
check "$(drive page --size phone open "$id" sleep 1500 shot "$at/2-stopped-mid-stream-phone.png" eval "$cut")" reply kept

echo "== mid-call: Stop while \`sleep 60\` runs"
drive say "$id" 'tool bash {"command":"echo started; sleep 60","summary":"Sleep a minute"}'
out=$(drive page open "$id" sleep 3000 eval "$stop" sleep 1200 shot "$at/3-stopped-mid-call.png" eval "$row")
check "$out" row "Stopped quiet"
check "$(drive page --size phone open "$id" sleep 1500 shot "$at/4-stopped-mid-call-phone.png" eval "$row")" row "Stopped quiet"

echo "== after the agent reads the cut call: Max writes again from the page"
check "$(drive page open "$id" type '.compose textarea' 'say carrying on' click '.compose .go.send' click '.compose .go.send' \
  reply sleep 1000 shot "$at/5-read.png" eval "$row")" row "Stopped quiet"

echo "== Edit on his last message"
# Every frame from the press: what the box holds, what is staged, and Send.
watch='window.frames_ = []; addEventListener("click", () => requestAnimationFrame(function look() { const s = document.querySelector(".compose .send"); frames_.push(JSON.stringify([document.querySelector(".compose textarea")?.value, document.querySelectorAll(".compose .parts .part").length, s.disabled, s.title])); if (frames_.length < 600) requestAnimationFrame(look); }), { capture: true, once: true }); "watching"'
seen='`edit: ${[...new Set(frames_)].map((f) => JSON.parse(f)).filter(([text, staged, greyed, tip]) => text !== "say carrying on" || staged > 0 || greyed || /another device/.test(tip)).map(JSON.stringify).join(" ").replaceAll("\"", "'"'"'") || "clean"}`'
out=$(drive page open "$id" sleep 1500 eval "$watch" click '[title^="Edit this message"] @last' \
  sleep 100 shot "$at/6-edit-100ms.png" sleep 900 shot "$at/7-edit-1s.png" sleep 1000 eval "$seen")
check "$out" edit clean

echo "screenshots in $at; end it with: node dev/drive.mjs down --brain stop-marks"
exit $failed
