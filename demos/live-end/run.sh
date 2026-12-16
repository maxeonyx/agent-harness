#!/usr/bin/env bash
# Does a chat keep to its live end while a reply streams (500 lines, one
# every 120 ms) and its view shrinks from below? On a phone: its keyboard
# opening (844 → 520 px tall), closing again, and the entry box growing six
# lines; on a desktop: the window shrinking (1080 → 700 px). Prints the gap
# below the view at each step, and fails unless every gap is 0. Takes the
# brain `live-end` down at the end.
set -euo pipefail
cd "$(dirname "$0")/../.."
B=live-end
drive() { node dev/drive.mjs "$1" --brain $B "${@:2}"; }
drive down --wipe >/dev/null 2>&1 || true
drive up >/dev/null
trap 'drive down >/dev/null' EXIT
mkdir -p .drive.ignore/$B/wd
gap='(() => { const s = document.querySelector("#panel .scroll"); return `gap ${Math.round(s.scrollHeight - s.scrollTop - s.clientHeight)} of ${s.scrollHeight}, view ${s.clientHeight}`; })()'
grow='(() => { const b = document.querySelector("#panel .compose textarea"); b.focus(); b.value = "one\ntwo\nthree\nfour\nfive\nsix"; b.dispatchEvent(new Event("input", { bubbles: true })); return "typed six lines"; })()'
phone() { echo "{\"width\":390,\"height\":$1,\"deviceScaleFactor\":2,\"mobile\":true}"; }
c=$(drive chat chat .drive.ignore/$B/wd "slow 120 long 500")
out=$(drive page --size phone --timeout 120 open "$c" text "Line 30 of" sleep 1500 eval "$gap" \
  cdp Emulation.setDeviceMetricsOverride "$(phone 520)" sleep 3000 eval "$gap" \
  cdp Emulation.setDeviceMetricsOverride "$(phone 844)" sleep 3000 eval "$gap" \
  eval "$grow" sleep 3000 eval "$gap" 2>&1 | grep "^\"gap")
c=$(drive chat chat .drive.ignore/$B/wd "slow 120 long 500")
out+=$'\n'$(drive page --timeout 120 open "$c" text "Line 30 of" sleep 1500 eval "$gap" \
  cdp Emulation.setDeviceMetricsOverride '{"width":1920,"height":700,"deviceScaleFactor":1,"mobile":false}' sleep 3000 eval "$gap" 2>&1 | grep "^\"gap")
paste -d' ' <(printf '%s\n' "phone:" "keyboard open:" "keyboard closed:" "six lines typed:" "desktop:" "window shrunk:") <(echo "$out")
[ "$(grep -c '^"gap 0 ' <<<"$out")" = 6 ]
