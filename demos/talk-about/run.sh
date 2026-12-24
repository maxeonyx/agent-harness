#!/usr/bin/env bash
# Talking about the pictures on a chat's page while one fills the window
# (page/closeup.js), on a fresh test brain (scripted, free), with a dictation
# this feeds (mic.js). A chat presents three pictures. He opens the first and
# talks; he moves to the second in the middle of a sentence, whose end comes
# late, and that sentence stays with the first; a word of it is then
# corrected, and changes there. He closes the view and says one thing more.
# Prints what the agent was given, and fails if any of it is on the wrong
# picture. Its frames are in demos/talk-about/shots.ignore. A page an agent
# built opens the same way, from `pages.` beside the harness's own name, which
# a test brain has not.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain talk-about "${@:2}"; }
shots=$PWD/demos/talk-about/shots.ignore
wd=$PWD/.drive.ignore/talk-about/wd
drive down --wipe
drive up
mkdir -p "$shots" "$wd"

chat=$(drive chat chat "$wd" "hello")
drive settle "$chat" >/dev/null
# Three pictures: this brain's own page.
drive page sleep 2000 shot "$wd/map.png" open "$chat" sleep 1500 shot "$wd/chat.png" >/dev/null
drive page --size phone open "$chat" sleep 1500 shot "$wd/phone.png" >/dev/null
drive say "$chat" "$(for f in map chat phone; do printf 'tool read {"path":"%s"}\n' "$wd/$f.png"; done)" >/dev/null
drive settle "$chat" >/dev/null
mapfile -t calls < <(drive log "$chat" --full | grep -o '\[call:[0-9a-f]*\]' | tr -d '[]')
body=$(printf '# Three looks\n\n![The map](%s)\n\n![A chat](%s)\n\n![On the phone](%s)\n' "${calls[@]:0:3}")
drive say "$chat" "tool write $(jq -cn --arg body "$body" '{path: "page:staged", content: $body}')
tool present {}" >/dev/null
drive settle "$chat" >/dev/null

mic=$(jq -Rs '{source: .}' demos/talk-about/mic.js)
drive page cdp Page.addScriptToEvaluateOnNewDocument "$mic" cdp Page.reload '{}' sleep 2000 \
  open "$chat" wait ".sheet .picture" sleep 1500 \
  click ".sheet .picture a" sleep 400 click ".closeup ~ .compose .mic" sleep 1000 \
  eval 'hear("The map is grate. I would make the")' sleep 300 shot "$shots/1-first.png" \
  click ".closeup .next" sleep 300 \
  eval 'hear("The map is grate. I would make the dots bigger.")' sleep 1200 \
  eval 'hear("The map is great. I would make the dots bigger. This one is fine as it is.")' sleep 300 shot "$shots/2-moved-on.png" \
  click ".closeup .x" sleep 1200 \
  eval 'hear("The map is great. I would make the dots bigger. This one is fine as it is. That is all.")' sleep 300 shot "$shots/3-closed.png" \
  click ".compose .send" sleep 1500 click ".compose .send" sleep 2000 shot "$shots/4-sent.png" >/dev/null
drive settle "$chat" >/dev/null

given=$(drive log "$chat" --full | grep -A1 '^harness: \[harness\] \(Max said this\|And this\)' | grep -v '^--')
want='harness: [harness] Max said this with “The map” filling his window, picture 1 of 3 on the page he was reading:
max: The map is great. I would make the dots bigger.
harness: [harness] And this with “A chat” filling his window, picture 2 of 3 on the page he was reading:
max: This one is fine as it is.
harness: [harness] And this back in the chat, with nothing open over it:
max: That is all.'
echo "$given"
[ "$given" = "$want" ] || { echo "not what he said on each"; exit 1; }
