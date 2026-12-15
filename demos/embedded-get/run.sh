#!/usr/bin/env bash
# What an agent's markdown embeds changes nothing. Max's page renders an
# agent's markdown, `<img>` included, and an image is a GET his browser
# sends as the page. A scripted agent writes
#   <img src="/report?tab=agent&doing=agent-chosen&error=AGENT-CHOSE-THIS-TEXT">
#   <img src="/login">
# and the page shows it in a real Chromium. The first would put the
# agent's words in the brain's log as a page error; the second would
# begin a sign-in, forgetting any Max had begun. Every GET only reads, so
# neither does anything: the log has no such page error, and the brain,
# signed out on an empty login database, has begun no sign-in. Then the
# page's Sign in form is submitted, which posts `/login` from a new tab,
# and a sign-in is begun: the page's own path still works. (A brain whose
# every role is scripted never waits for a sign-in, so the button stays
# hidden; the demo submits its form as a click on it would.) Fails if the agent's images
# did anything, or the click did not. Free (scripted model), about 1 min;
# it leaves the brain up: `node dev/drive.mjs down --brain embedded-get`.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain embedded-get "${@:2}"; }
at() { TZ=Pacific/Auckland date +%T; }
dir=$PWD/.drive.ignore/embedded-get
drive down --wipe >/dev/null
mkdir -p "$dir/work"
login=$dir/login.db
rm -f "$login"
drive up --login "$login"
begun() { sqlite3 -readonly "$login" "SELECT count(*) FROM login WHERE verifier IS NOT NULL" 2>/dev/null || echo 0; }

chat=$(drive chat orchestrator "$dir/work" 'say An agent writes: <img src="/report?tab=agent&doing=agent-chosen&error=AGENT-CHOSE-THIS-TEXT"> <img src="/login">')
drive settle "$chat" >/dev/null
echo "== $(at) Max opens chat $chat, whose reply embeds the two images"
drive page open "$chat" text "An agent writes" sleep 3000 >/dev/null

failed=0
echo "== $(at) the brain's log, for the agent's words:"
grep -n "AGENT-CHOSE" "$dir/brain.log" || true
if grep -q "while agent-chosen: AGENT-CHOSE-THIS-TEXT" "$dir/brain.log"; then
  echo "FAIL: the agent's <img> wrote its words into the log as a page error"; failed=1
fi
echo "== $(at) sign-ins begun after the images: $(begun)"
if [ "$(begun)" != 0 ]; then echo "FAIL: the agent's <img> began a sign-in"; failed=1; fi

echo "== $(at) the page's Sign in form is submitted"
drive page eval 'document.querySelector("#usage .sign-in").requestSubmit()' wait ".sign-in-box" sleep 2000 >/dev/null
echo "== $(at) sign-ins begun after the click: $(begun)"
if [ "$(begun)" != 1 ]; then echo "FAIL: Sign in began no sign-in"; failed=1; fi

[ $failed = 0 ] && echo "PASS: the agent's images changed nothing, and Sign in still begins a sign-in"
exit $failed
