#!/usr/bin/env bash
# Dictation keeps its first words on a slow connection: a phone-sized page
# whose microphone plays demos/dictation-head/sample.wav, on a network with 1.5 s of
# latency (DevTools' network emulation), so the dictation socket opens well
# after the microphone does, as it can on Max's phone through the tunnel.
# The box must start with the recording's first words, "This is the
# harness's own compose box"; it fails, printing what the box holds, if
# they are lost. Uses the dictation endpoint on the machine's login.
set -euo pipefail
cd "$(dirname "$0")/../.."
B=(--brain dictation-head)
node dev/drive.mjs down "${B[@]}" --wipe
node dev/drive.mjs up "${B[@]}"
dir=$PWD/.drive.ignore/dictation-head/wd
mkdir -p "$dir"
chat=$(node dev/drive.mjs chat "${B[@]}" chat "$dir" "hello")
node dev/drive.mjs settle "${B[@]}" "$chat"
box='document.querySelector(".compose textarea").value'
# A real tap on a point of its blob's microphone's edge, as the tap areas'
# probe finds it.
read -r x y < <(node dev/drive.mjs page "${B[@]}" --size phone open "$chat" sleep 2500 eval "$(cat demos/loop-face/probe.js)" | grep '^"' | jq -r 'fromjson | .balls.max.in | "\(.[0]) \(.[1])"')
mic=(cdp Input.dispatchTouchEvent "{\"type\":\"touchStart\",\"touchPoints\":[{\"x\":$x,\"y\":$y}]}" cdp Input.dispatchTouchEvent '{"type":"touchEnd","touchPoints":[]}')
node dev/drive.mjs page "${B[@]}" --size phone --mic demos/dictation-head/sample.wav open "$chat" sleep 2500 \
  cdp Network.enable '{}' \
  cdp Network.emulateNetworkConditions '{"offline":false,"latency":1500,"downloadThroughput":-1,"uploadThroughput":-1}' \
  "${mic[@]}" sleep 20000 "${mic[@]}" sleep 3000 \
  eval "(() => { const v = $box; if (!/^this is the harness/i.test(v)) throw new Error(\"the start was lost: \" + JSON.stringify(v)); return v; })()"
node dev/drive.mjs down "${B[@]}"
