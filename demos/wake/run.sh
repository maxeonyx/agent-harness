#!/usr/bin/env bash
# An agent is woken later by `wake`. A scripted chat sets a wake 6 s ahead
# and ends its turn on Max; the wake falls due and wakes it with its `why`.
# It sets one an hour ahead and cancels it with `stop`. It sets one 15 s
# ahead, and the brain goes down before it is due and comes back after: the
# wake fires once, at open, saying when it fell due. A time without its
# offset is refused, saying why. Free (scripted model), about 1 min; it
# leaves the brain up: `node dev/drive.mjs down --brain wake`.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain wake "${@:2}"; }
at() { TZ=Pacific/Auckland date '+%T %Z'; }
label() { drive log "$chat" | grep -o 'Your wake `call-[0-9a-f]*`' | tail -1 | grep -o 'call-[0-9a-f]*'; }
woken() { drive log "$chat" | grep -E '^harness: \[harness\] Your wake' | tail -1; drive log "$chat" | tail -2; }
dues() { drive log "$chat" | awk -v w=": $1" '/^harness: \[harness\] Your wake set at / && substr($0, length($0) - length(w) + 1) == w { n++ } END { print n + 0 }'; }
drive down --wipe >/dev/null
drive up
repo=$PWD/.drive.ignore/wake/repo
demos/brain/scratch.sh "$repo" >/dev/null

echo "== $(at) the chat sets a wake 6 s ahead and ends its turn on Max"
chat=$(drive chat engineer "$repo" 'tool wake {"after": "6s", "why": "check the kettle", "summary": "wake in 6 s"}
say Waiting for the kettle.')
echo "$chat" > .drive.ignore/wake/chat
drive settle "$chat" >/dev/null
drive log "$chat" | tail -3
until [ "$(dues 'check the kettle')" -ge 1 ]; do sleep 1; done
drive settle "$chat" >/dev/null
echo "== $(at) it fell due and woke the chat"
woken

echo "== $(at) the chat sets a wake an hour ahead, then stops it by its label"
drive say "$chat" 'tool wake {"after": "1h", "why": "never needed", "summary": "wake in an hour"}
say Set.'
drive settle "$chat" >/dev/null
hour=$(label)
drive log "$chat" | tail -3
drive say "$chat" "tool stop {\"call\": \"$hour\", \"summary\": \"cancel the wake\"}
say Cancelled."
until drive log "$chat" | grep -q "\`$hour\` was stopped"; do sleep 1; done
drive settle "$chat" >/dev/null
woken

echo "== $(at) a time without its offset is refused"
drive say "$chat" 'tool wake {"at": "2026-12-18 15:00", "why": "tea", "summary": "wake at three"}
say Noted.'
drive settle "$chat" >/dev/null
drive log "$chat" | grep -o 'No wake set: .*' | tail -1

echo "== $(at) the chat sets a wake 15 s ahead; the brain goes down before it is due"
drive say "$chat" 'tool wake {"after": "15s", "why": "carry on after the restart", "summary": "wake in 15 s"}
say See you after the restart.'
drive settle "$chat" >/dev/null
drive log "$chat" | tail -2
drive down >/dev/null
echo "== $(at) the brain is down; it stays down past the wake's time"
sleep 25
drive up
until [ "$(dues 'carry on after the restart')" -ge 1 ]; do sleep 1; done
drive settle "$chat" >/dev/null
echo "== $(at) the brain is back: the wake fired at open"
woken
sleep 5
n=$(dues 'carry on after the restart')
echo "== $(at) it fired $n time(s)"
[ "$n" = 1 ] || { echo "FAIL: the wake fired $n times" >&2; exit 1; }
[ "$(dues 'never needed')" = 0 ] || { echo "FAIL: a cancelled wake fired" >&2; exit 1; }
