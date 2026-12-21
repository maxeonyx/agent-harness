#!/usr/bin/env bash
# A relaunch that leaves the fold alone opens from the seed the build
# before wrote, by fold id; one that changes the fold folds every record.
#
#   demos/fold-id/run.sh
#
# A throwaway long-lived brain (`dev/serve`, unit harness-fold-demo, port
# 4395, the scripted model, signed out: its own database as its login)
# runs this clone's HEAD, from a scratch clone of a scratch upstream whose
# main is that commit (demos/scratch-upstream.sh). A scripted chat gives it
# some records. Then its builds limb (`harness-limb relaunch`) relaunches
# it twice, each onto a commit made on top of main and merged into it:
#
# 1. one that changes only the page (a comment in base.js). Watch: the
#    candidate's `fold:` line says it opened from the seed of the same
#    fold id the brain before wrote its seeds with, folding only the
#    records after it, and the rehearsal's `--check` on the copy compares
#    that seed with a full fold;
# 2. one that changes `crates/core` (a comment in build.rs). Watch: a new
#    fold id, and the candidate folds every record, with no seed of it.
#
# Each relaunch rehearses (a few minutes) and watches the opened build for
# 3 minutes, and each new commit takes a release build from the store
# (dev/build). About 15 minutes after the builds, all of it free. The end,
# or Ctrl-C, retires the brain, its unit, its limbs and its state.
set -euo pipefail

repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
cd "$repo"
name=fold-demo port=4395
unit=harness-$name.service
home=${XDG_DATA_HOME:-$HOME/.local/share}/agent-harness
data=$home/$name
units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
state=${XDG_STATE_HOME:-$HOME/.local/state}/harness/limbs
work=$repo/demos/fold-id/.work.ignore
step() { printf '\n== %s\n' "$*"; }
stamp() { while IFS= read -r line; do printf '%s  %s\n' "$(date +%T)" "$line"; done; }
source "$repo/demos/scratch-upstream.sh"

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
    [[ -z ${builder:-} ]] || scratch_end
    rm -rf "$data" "$work" ".drive.ignore/$name"
}
trap retire EXIT
trap "exit 1" INT TERM

mkdir -p "$work/ws" ".drive.ignore/$name"
scratch_upstream
base=$(git -C "$work/clone" rev-parse --short=12 HEAD)
step "serve $name from $base"
"$work/clone/dev/serve" "$name" "$port" --model scripted --login "$data/brain.sqlite"
# `drive settle` reads a brain's port from here.
echo "$port" > ".drive.ignore/$name/port"
drive() { node dev/drive.mjs "$1" --brain "$name" "${@:2}"; }
journal() { journalctl --user -u "$unit" --since "$1" --no-pager -o short-iso; }
cp "$data/build/bin/act" "$work/act"
cp "$data/build/bin/harness-limb" "$work/harness-limb"

# Commit on top of main the change the sed script $2 makes to the file $1,
# with the message $3, and make it main; print the commit.
merge() {
    git -C "$work/clone" checkout -q main
    sed -i "$2" "$work/clone/$1"
    git -C "$work/clone" commit -q -am "$3"
    git -C "$work/clone" push -q origin main
    git -C "$work/clone" rev-parse --short=12 HEAD
}
# Relaunch onto $1 with the running build's limb, and print what the
# rehearsal's check and the candidate said of their folds.
relaunch() {
    local since
    since=$(date '+%F %T')
    "$work/harness-limb" relaunch "$unit" "$1" 2>&1 | stamp | cut -c1-220
    step "what the brain's unit logged of its folds"
    journal "$since" | grep -E "harness-brain [0-9a-f]{12}$|fold:" | cut -c1-220
}

step "some records: a scripted chat"
for words in "hello" "tool bash {\"command\": \"echo some records\", \"summary\": \"say something\"}"; do
    chat=$("$work/act" "$port" chat engineer "$work/ws" "$words")
    drive settle "${chat##* }" --timeout 120 >/dev/null
done
echo "records: $(sqlite3 -readonly "$data/brain.sqlite" "SELECT count(*) FROM record")"
echo "seeds: $(sqlite3 -readonly "$data/brain.sqlite" "SELECT group_concat(n || ' of ' || build, ', ') FROM seed")"

step "1. onto a commit that changes only the page"
page=$(merge crates/face-web/src/page/base.js '$a // demo: a page-only change' "demo: a page-only change")
relaunch "$page"

step "2. onto a commit that changes crates/core"
core=$(merge crates/core/src/build.rs '$a // demo: a change to the fold' "demo: a change to the fold")
relaunch "$core"
echo "seeds: $(sqlite3 -readonly "$data/brain.sqlite" "SELECT group_concat(n || ' of ' || build, ', ') FROM seed")"
