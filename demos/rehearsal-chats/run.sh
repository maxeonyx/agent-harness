#!/usr/bin/env bash
# A relaunch's rehearsal opens the new build's page at each live chat, and
# refuses a build that breaks one: #360's stranded `st`, which threw only
# when a chat drawing a `read` of a .md file was open, so a page that
# loaded the map alone never showed it.
#
#   demos/rehearsal-chats/run.sh
#
# A throwaway long-lived brain (`dev/serve`, unit harness-rc-demo, port
# 4396, the scripted model, signed out: its own database as its login)
# runs this clone's HEAD, from a scratch upstream whose main is HEAD
# (demos/scratch-upstream.sh). It has three live chats: one `read`s
# notes.md and replies, two only reply. Its builds limb
# (`harness-limb relaunch`) prints each stage with the time it began.
#
# 1. Onto a commit on top of HEAD that puts #316's line back in log.js:
#    refused at rehearsal. Watch: "opening each of its 3 live chats", then
#    "page is bad", naming the chat that reads notes.md, `st is not
#    defined`, and the page error its brain logged with log.js's line.
# 2. Onto HEAD itself, the build it runs: the rehearsal opens the same
#    three chats and finds nothing ("no exception, page error or control
#    without a name"), and the build opens and is watched for 3 minutes.
#
# About 8 minutes, all of it free: one release build of the commit in 1
# (HEAD's too unless stored), two rehearsals, one 3-minute watch. The end,
# or Ctrl-C, retires the brain, its unit, its limbs and its state.
set -euo pipefail

repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
cd "$repo"
name=rc-demo port=4396
unit=harness-$name.service
home=${XDG_DATA_HOME:-$HOME/.local/share}/agent-harness
data=$home/$name
units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
state=${XDG_STATE_HOME:-$HOME/.local/state}/harness/limbs
work=$repo/demos/rehearsal-chats/.work.ignore
step() { printf '\n== %s\n' "$*"; }
stamp() { while IFS= read -r line; do printf '%s  %s\n' "$(date +%T)" "$line"; done; }

[[ ! -e $data ]] || { echo "$data exists: a run before didn't clean up; retire $name first" >&2; exit 1; }
[[ -z $(ss -Hltn "sport = :$port") ]] || { echo "something already listens on port $port" >&2; exit 1; }

builder=
retire() {
    step "retire $name: its unit, its limbs and its state"
    [[ -z $builder ]] || scratch_end
    # Its limbs outlive the brain, as any brain's do: each is
    # `harness-limb serve|attach REPLICA.…`, REPLICA the brain's own.
    local replica=
    [[ -f $data/brain.sqlite ]] && replica=$(sqlite3 -readonly "$data/brain.sqlite" "SELECT replica FROM meta")
    if [[ -e $units/$unit ]]; then systemctl --user disable --now --quiet "$unit"; fi
    if [[ -n $replica ]]; then
        for pid in $(ps -eo pid=,args= | awk -v r="$replica." '$2 ~ /harness-limb$/ && index($4, r) == 1 {print $1}'); do
            kill "$pid" || echo "limb process $pid had already ended"
        done
        rm -rf "$state/$replica".*
    fi
    rm -f "$units/$unit"
    systemctl --user daemon-reload
    rm -rf "$data" "$work" ".drive.ignore/$name"
}
trap retire EXIT
trap "exit 1" INT TERM

rm -rf "$work"
mkdir -p "$work/ws" ".drive.ignore/$name"
printf '# Notes\n\nThe kettle is on.\n' >"$work/ws/notes.md"
source demos/scratch-upstream.sh
scratch_upstream
base=$(git -C "$work/clone" rev-parse --short=12 HEAD)

step "serve $name from $base"
"$work/clone/dev/serve" "$name" "$port" --model scripted --login "$data/brain.sqlite"
act=$data/build/bin/act
limb() { "$data/build/bin/harness-limb" "$@"; }
# `drive settle` reads a brain's port from here.
echo "$port" >".drive.ignore/$name/port"
drive() { node dev/drive.mjs "$1" --brain "$name" "${@:2}"; }
# Relaunch onto $1, printing each stage with its time; fail unless what it
# said has $2. A refused relaunch exits non-zero, which step 1 wants.
relaunch() {
    local ended=0
    limb relaunch "$unit" "$1" 2>&1 | stamp | tee "$work/said" || ended=$?
    grep -q -F -- "$2" "$work/said" || { echo "the relaunch (exit $ended) never said: $2" >&2; exit 1; }
}
# `act` prints what it did, then `chat TASK`.
chat() { local said; said=$("$act" "$port" chat chat "$work/ws" "$1"); said=${said##*$'\n'}; echo "${said#chat }"; }

step "three live chats"
for words in $'tool read {"path":"notes.md"}\nsay The notes say the kettle is on.' 'say Hello.' 'say Hello again.'; do
    chat=$(chat "$words")
    drive settle "$chat" --timeout 120
done

step "1. onto a build carrying #360's bug: refused at rehearsal"
git -C "$work/clone" checkout -q --detach "$base"
sed -i 's|^    \$(".line", r.row).insertBefore(open, \$(".st", r.row));$|    $(".line", r.row).insertBefore(open, st);|' \
    "$work/clone/crates/face-web/src/page/log.js"
git -C "$work/clone" diff --stat
git -C "$work/clone" commit -q -am "demo: #316's stranded st, which #360 fixed"
bug=$(git -C "$work/clone" rev-parse --short=12 HEAD)
git -C "$work/clone" push -q origin "HEAD:refs/heads/demo-$bug"
relaunch "$bug" "$bug's page is bad"
grep -q -F "st is not defined" "$work/said" || { echo "the refusal does not name st" >&2; exit 1; }

step "2. onto the build it runs: the same chats pass, and it opens"
relaunch "$base" "no exception, page error or control without a name"
grep -q "^[0-9:]*  opened: " "$work/said" || { echo "$base did not open" >&2; exit 1; }
