#!/usr/bin/env bash
# A handover waits on nothing that survives it, and gives the candidate its
# own window to open, however long the drain before it was.
#
#   demos/handover-window/run.sh
#
# A throwaway long-lived brain (`dev/serve`, unit harness-hw-demo, port
# 4394, the scripted model, signed out: its own database as its login) is
# relaunched twice onto the commit it runs, by its builds limb
# (`harness-limb relaunch`), whose stages print with the time they began.
#
# 1. A chat's foreground `bash` waits until the unit's main process has
#    changed, that is until the new build has opened, then sleeps 2 more
#    minutes. If the handover waited on it, neither would ever finish.
#    Watch: the brain logs its shutdown within a second of SIGUSR2, the
#    new build opens, and two minutes later the bash's result reaches the
#    chat once (`bash completed` once in the journal; once in the chat, as the call's result).
# 2. A chat's response streams for about 280 s when the handover begins,
#    and the drain waits for it. Once the brain before starts the
#    candidate, the demo stops the candidate's process for 240 s
#    (SIGSTOP, then SIGCONT): a fold as slow as the work brain's under
#    load. Watch: "drained in Ns" (about 280), then "opened" about 250 s
#    later, past the 510 s from the signal the old single window allowed.
#
# Each relaunch rehearses first (a few minutes) and watches the opened
# build for 3 minutes. About 25 minutes, all of it free. The end, or
# Ctrl-C, retires the brain, its unit, its limbs and its state.
set -euo pipefail

repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
cd "$repo"
name=hw-demo port=4394
unit=harness-$name.service
home=${XDG_DATA_HOME:-$HOME/.local/share}/agent-harness
data=$home/$name
units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
state=${XDG_STATE_HOME:-$HOME/.local/state}/harness/limbs
work=$repo/demos/handover-window/.work.ignore
step() { printf '\n== %s\n' "$*"; }
stamp() { while IFS= read -r line; do printf '%s  %s\n' "$(date +%T)" "$line"; done; }

[[ ! -e $data ]] || { echo "$data exists: a run before didn't clean up; retire $name first" >&2; exit 1; }
[[ -z $(ss -Hltn "sport = :$port") ]] || { echo "something already listens on port $port" >&2; exit 1; }

retire() {
    step "retire $name: its unit, its limbs and its state"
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

mkdir -p "$work/ws" ".drive.ignore/$name"
step "serve $name from $(git rev-parse --short=12 HEAD)"
dev/serve "$name" "$port" --model scripted --login "$data/brain.sqlite"
commit=$(git rev-parse HEAD)
act=$data/build/bin/act
limb() { "$data/build/bin/harness-limb" "$@"; }
# `drive settle` and `drive log` read a brain's port from here.
echo "$port" > ".drive.ignore/$name/port"
drive() { node dev/drive.mjs "$1" --brain "$name" "${@:2}"; }
journal() { journalctl --user -u "$unit" --since "$1" --no-pager -o short-iso; }
relaunch() { limb relaunch "$unit" "$commit" 2>&1 | stamp; }
# `act` prints what it did, then `chat TASK`.
chat() { local said; said=$("$act" "$port" chat engineer "$work/ws" "$1"); said=${said##*$'\n'}; echo "${said#chat }"; }

step "1. a relaunch while a foreground bash waits for it to finish"
since=$(date '+%F %T')
main="systemctl --user show -p MainPID --value $unit"
cmd="before=\$($main); while [ \"\$($main)\" = \"\$before\" ]; do sleep 1; done; sleep 120; echo slept past the \"handover\""
chat=$(chat "tool bash $(jq -nc --arg c "$cmd" '{command: $c, timeout_ms: 600000, summary: "outlast the handover"}')")
echo "chat $chat"
until journal "$since" | grep -q "bash dispatched"; do sleep 1; done
relaunch
drive settle "$chat" --timeout 300
step "1. what the brain logged"
journal "$since" | grep -E "SIGUSR2|brain shutting down|harness-brain [0-9a-f]{12}$|fold:|handed over|bash (dispatched|completed)|shut down$" | cut -c1-160
echo "bash completed: $(journal "$since" | grep -c "bash completed") time(s)"
echo "the result in the chat: $(drive log "$chat" --full | grep -c '^  ← slept past the handover') time(s)"

step "2. a long drain, then a slow open"
since=$(date '+%F %T')
chat=$(chat "slow 2000 long 140")
echo "chat $chat"
until journal "$since" | grep -q "request sent"; do sleep 1; done
relaunch &
relaunching=$!
exe=$(readlink -f "$data/build")/bin/harness-brain
old=$($main)
# The candidate opens this small database in a fraction of a second, so
# look often, and stop looking once the relaunch or the brain before ended.
candidate=
until [[ -n $candidate ]]; do
    candidate=$(for c in $(cat /proc/"$old"/task/*/children 2>/dev/null); do
        if [[ $(readlink "/proc/$c/exe") == "$exe" ]]; then echo "$c"; fi; done)
    [[ -n $candidate ]] || { [[ -e /proc/$old ]] && kill -0 "$relaunching" 2>/dev/null; } || break
    sleep 0.02
done
if [[ -n $candidate ]]; then
    kill -STOP "$candidate"
    echo "$(date +%T)  stopped the candidate, process $candidate, for 240 s"
    sleep 240
    kill -CONT "$candidate"
    echo "$(date +%T)  let it go on"
else
    echo "$(date +%T)  the demo never caught the candidate before it opened, so this step shows no slow open: run it again"
fi
wait "$relaunching"
step "2. what the brain logged"
journal "$since" | grep -E "SIGUSR2|brain shutting down|harness-brain [0-9a-f]{12}$|fold:|handed over|responded|shut down$" | cut -c1-160
