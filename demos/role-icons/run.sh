#!/usr/bin/env bash
# Each blob's centre shows its role's icon, not its letter.
#
# First the sheet (sheet.mjs, which says what it checks): every role's blob
# at the chat's size and a map node's, in five states, from blobs.js at
# the merge base with origin/main beside the working tree's, each checked
# by the atlas cell its centres are drawn from. Before the icons (main at
# a332ae8) the check fails.
#
# Then the map, on the scripted test brain `role-icons`: a chat of each
# role in roles/, the engineer running a long `bash` (blue, the gear), the
# others, each named for its role, waiting on Max (orange, the
# microphone); and a chat that has started a designer and a max-advocate,
# which wait on words. A screenshot of the map, framed to show every node,
# goes to shots.ignore/map.png, and the page's own blobs are read: every
# task whose role has an icon shows it. Fails if either check does. Takes
# the brain down at the end.
set -euo pipefail
cd "$(dirname "$0")/../.."
here=demos/role-icons
shots=$here/shots.ignore
mkdir -p "$shots"
status=0
node "$here/sheet.mjs" --out "$shots" || status=1

drive() { node dev/drive.mjs "$1" --brain role-icons "${@:2}"; }
at=.drive.ignore/role-icons
drive down --wipe >/dev/null 2>&1 || true
drive up
trap 'drive down >/dev/null 2>&1 || true' EXIT
mkdir -p "$at/w"
wait_on_words='tool wait {"summary":"wait for words"}'
drive chat engineer "$PWD/$at/w" 'tool bash {"command":"sleep 300","summary":"build it"}' >/dev/null
for role in chat orchestrator designer; do drive chat "$role" "$PWD/$at/w" "say $role here." >/dev/null; done
for role in max-advocate browser browser-max browser-kibra; do drive chat "$role" - "say $role here." >/dev/null; done
drive chat chat "$PWD/$at/w" "tool spawn {\"summary\":\"design and ask\",\"start\":{\"designer\":[{\"name\":\"model\",\"mandate\":$(jq -Rn --arg s "$wait_on_words" '$s')}],\"max-advocate\":[{\"name\":\"advocate\",\"mandate\":$(jq -Rn --arg s "$wait_on_words" '$s')}]}}" >/dev/null
sleep 4

# The page's own modules, as it loaded them.
at='const at = (f) => performance.getEntriesByType("resource").map((e) => e.name).find((n) => n.endsWith("/" + f));'
# Every node in view, as big as fits.
frame="(async () => { $at"'
  const [{ positions }, { glide }] = await Promise.all(["map.js", "camera.js"].map((f) => import(at(f))));
  const bs = [...positions.values()], x0 = Math.min(...bs.map((b) => b.x)), x1 = Math.max(...bs.map((b) => b.x + b.w));
  const y0 = Math.min(...bs.map((b) => b.y)), y1 = Math.max(...bs.map((b) => b.y + b.h)), W = innerWidth, H = innerHeight;
  const k = Math.min(2.5, W * .9 / (x1 - x0), H * .7 / (y1 - y0));
  await glide({ k, x: W / 2 - k * (x0 + x1) / 2, y: H / 2 - k * (y0 + y1) / 2 }, { T: 1 });
  return k.toFixed(2);
})()'
check="(async () => { $at"'
  const [{ sessions }, { ROLE }, { byId }] = await Promise.all(["draw.js", "blobs.js", "map.js"].map((f) => import(at(f))));
  const shown = [...sessions].map(([id, s]) => [byId[id]?.role, s.mark ?? s.letter]);
  const wrong = shown.filter(([role, mark]) => ROLE !== undefined && Object.hasOwn(ROLE, role) ? mark !== role : true);
  return `${wrong.length ? "FAIL" : "PASS"}: ${shown.map(([r, m]) => `${r} shows ${m}`).join(", ")}`;
})()'
out=$(drive page --size 2200x700@2 sleep 4000 eval "$frame" sleep 1500 shot "$PWD/$shots/map.png" eval "$check")
echo "$out" | grep -E "PASS|FAIL" || { echo "$out"; status=1; }
echo "$out" | grep -q "PASS:" || status=1
echo "map: $shots/map.png"
exit $status
