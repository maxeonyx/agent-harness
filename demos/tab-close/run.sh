#!/usr/bin/env bash
# An agent's own tab, and the popup it opens, on the scripted model in the
# `browser` role (a Chromium the limb launches). The agent opens a tab, the
# page opens a popup, `tabs()` lists both, and the agent stops its tab. The
# popup is listed as the agent's ("yours"), since its tab opened it, and
# the `tab` call's result is a plain success, "Closed the tab `t` …". It
# prints the chat's log. Arguments are `drive up`'s: `--limbs DIR` runs the
# harness-limb in DIR, to show an older build's behaviour. Free, about 30 s.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain tab-close "${@:2}"; }
trap 'drive down' EXIT
drive down --wipe >/dev/null
drive up "$@" >/dev/null
page='data:text/html,<title>Opener</title>'
script=$(
  cat <<EOF
tool background {"name":"t","tool":"tab","input":{"url":"$page"},"summary":"Open a tab"}
tool browser {"script":"for (let i = 0; i < 1e8 && !tabs().some(t => t.tab == 't'); i++); return 'open'","summary":"Wait for the tab"}
tool page {"tab":"t","script":"window.open().document.title = 'Popup'; return 'opened'","summary":"Open a popup"}
tool page {"tab":"t","script":"return document.title","summary":"Read the opener"}
tool browser {"script":"return tabs().map(t => t.tab + ' ' + t.url + ' ' + t.title + ': ' + t.whose)","summary":"List the tabs"}
tool stop {"call":"t","summary":"Close the tab"}
tool wait {"summary":"Wait for the tab's call"}
say done
EOF
)
chat=$(drive chat browser - "$script")
drive settle "$chat" --timeout 60 >/dev/null || true
drive log "$chat" --full | sed -n "/→ background/,\$p"
