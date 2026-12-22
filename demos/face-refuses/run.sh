#!/usr/bin/env bash
# The face answers only its own page. Whoever reaches it can act as Max,
# and a page he has open elsewhere can reach it through his browser, so a
# test brain shows each guard:
#
# 1. It listens on 127.0.0.1 alone: a connection to this machine's own
#    network address is refused.
# 2. It refuses another site's page (the `Origin` check in
#    crates/face-web/src/http.rs). The same probe, an image of the face's
#    icon and a link (the WebSocket a tab holds), runs in a headless
#    Chromium first on the face's own page, where both are answered, then
#    on a page of another site (a stand-in server, reached as localhost
#    while the face is 127.0.0.1), where both are refused.
# 3. It refuses another site's name that DNS points at this machine, whose
#    page a browser takes for the face's own.
#
# Fails if a guard lets the probe through, or the probe fails on the
# face's own page. Runs on the test brain `face-refuses` on the scripted
# model and ends it.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain face-refuses "${@:2}"; }
drive down --wipe
drive up
port=$(cat .drive.ignore/face-refuses/port)
face=http://127.0.0.1:$port

echo "== a connection to this machine's network address, not 127.0.0.1"
addr=$(node -e 'console.log(Object.values(require("node:os").networkInterfaces()).flat().find((i) => i.family === "IPv4" && !i.internal)?.address ?? "")')
[ -n "$addr" ] || { echo "FAIL: this machine has no network address but 127.0.0.1 to try"; exit 1; }
if code=$(curl -s -o /dev/null --max-time 5 -w '%{http_code}' "http://$addr:$port/icon.png"); then
  echo "FAIL: http://$addr:$port/ answered $code; the face should listen on 127.0.0.1 alone"
  exit 1
fi
echo "refused: http://$addr:$port/ (curl: no connection)"

# Another site: one page, from a server of its own, reached as localhost.
site_port=$(mktemp -p .drive.ignore/face-refuses)
node -e '
  const server = require("node:http").createServer((_, res) => res.end("<!doctype html><title>Another site</title><p>Another site"));
  server.listen(0, "127.0.0.1", () => require("node:fs").writeFileSync(process.argv[1], String(server.address().port)));
' "$site_port" &
site=$!
trap 'kill $site' EXIT
until [ -s "$site_port" ]; do sleep 0.1; done
elsewhere=http://localhost:$(cat "$site_port")

# Each answer as `answered` or `refused`: an image loads or errors, a
# WebSocket opens or errors.
probe="(async () => {
  const icon = new Promise((done) => { const i = new Image(); i.onload = () => done('answered'); i.onerror = () => done('refused'); i.src = '$face/icon.png?' + Date.now(); });
  const link = new Promise((done) => { const w = new WebSocket('ws://127.0.0.1:$port/link?replica=00000000000000fe'); w.onopen = () => { w.close(); done('answered'); }; w.onerror = () => done('refused'); });
  return 'from ' + location.origin + ': icon ' + await icon + ', link ' + await link;
})()"

echo "== the probe on the face's own page ($face), then on another site's ($elsewhere)"
out=$(drive page eval "$probe" eval "location.href = '$elsewhere/'" text "Another site" eval "$probe")
echo "$out"
grep -qxF "\"from $face: icon answered, link answered\"" <<<"$out" || { echo "FAIL: the face's own page should be answered"; exit 1; }
grep -qxF "\"from $elsewhere: icon refused, link refused\"" <<<"$out" || { echo "FAIL: another site's page should be refused"; exit 1; }
echo "the face answered its own page and refused another site's"

# A name of another site's that DNS points here: its page's requests are the
# face's own to a browser, and only the name tells them apart.
code=$(curl -s -o /dev/null -w "%{http_code}" -H "Host: another-site.example:$port" "$face/view")
[ "$code" = 403 ] || { echo "FAIL: a rebound name answered $code, not 403"; exit 1; }
echo "refused: the face by another site's name for 127.0.0.1"
drive down --allow 'the face refused "another-site'
