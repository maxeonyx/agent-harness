#!/usr/bin/env bash
# The follower stopping short of main's newest commit (docs/dev-loop.md 3.1).
#
#   demos/follow-step/run.sh
#
# A throwaway brain, follow-step on port 4393 on the scripted model, runs
# this clone's HEAD (committed). Its main is a local repository whose main
# starts at HEAD, with empty commits on top standing in for merged
# changes, and the follower reads GitHub through demos/follow-step/gh,
# which says which of them passed `check` and which CI noted one-way.
# Each tick is dev/follow run by hand, without its hourly limit, waking a
# holder chat made in the brain. Watch:
# - a commit off main, refused with nothing built;
# - main red at its newest commit: the tick holds, naming the failed run,
#   and moves the brain to the newest commit that passed;
# - three more merges, the middle one one-way: a tick moves to the commit
#   before it, bringing the changes before it, and the next deploys it alone,
#   with --one-way;
# - a commit of main older than the running build, other than the build
#   before, refused with nothing built.
# Each relaunch takes the empty commit's build from the store (dev/build),
# building it the first time (an incremental release build), rehearses it
# and watches it for 3 minutes: about 25 minutes in all, more when the
# store lacks HEAD's build. The commits have fixed dates, so a second run
# builds nothing. Ctrl-C, or the end, retires the brain and its state;
# dev/build prunes the builds after a day.
set -euo pipefail

repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
cd "$repo"
name=follow-step port=4393
home=${XDG_DATA_HOME:-$HOME/.local/share}/agent-harness
data=$home/$name
state=${XDG_STATE_HOME:-$HOME/.local/state}/agent-harness/$name
units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
scratch=$repo/demos/follow-step/.scratch.ignore
fake=$scratch/github
unit=harness-$name.service

[[ -z $(git status --porcelain --untracked-files=no) ]] || { echo "commit your changes first: the brain runs HEAD" >&2; exit 1; }
[[ -z $(ss -Hltn "sport = :$port") ]] || { echo "something already listens on port $port" >&2; exit 1; }
[[ ! -e $data ]] || { echo "$data exists: a run before didn't clean up; retire $name first" >&2; exit 1; }
head=$(git rev-parse --short=12 HEAD)

retire() {
    systemctl --user disable --now "$unit" 2>/dev/null || true
    rm -f "$units/$unit"
    systemctl --user daemon-reload
    [[ -z ${builder:-} ]] || git -C "$builder" remote remove "$name"
    rm -rf "$data" "$state" "$scratch"
    echo "retired $name"
}
trap retire EXIT
trap "exit 1" INT TERM

# The stand-in GitHub: main at HEAD.
mkdir -p "$fake"
git clone -q --bare "$repo" "$fake/origin.git"
git -C "$fake/origin.git" update-ref refs/heads/main HEAD
: >"$fake/runs"
git clone -q "$fake/origin.git" "$scratch/work"
# Fixed dates, so each run makes the same commits and finds their builds stored.
work() {
    GIT_AUTHOR_DATE=2026-01-01T00:00:00Z GIT_COMMITTER_DATE=2026-01-01T00:00:00Z \
        git -C "$scratch/work" -c user.name=demo -c user.email=demo@invalid "$@"
}
# Merge the change $1 onto main, its check on main ending $2 (success or failure).
merge() {
    work commit -q --allow-empty -m "Merge branch 'follow-step-$1'"
    work push -q origin HEAD:main
    echo "$(work rev-parse HEAD) $2" >>"$fake/runs"
}

echo "== starting $name on $head"
# The stand-in is the brain's main: the remote named for it in the
# machine's builder clone (dev/build), which relaunch fetches.
builder=$(dev/build fetch)
git -C "$builder" config "remote.$name.url" "$fake/origin.git"
git -C "$builder" config "remote.$name.fetch" "+refs/heads/*:refs/remotes/$name/*"
mkdir -p "$data"
ln -sfn "$(dev/build "$head")" "$data/build"
"$data/build/bin/harness-limb" start "$unit" "$data/build/bin/harness-brain" \
    --db "$data/brain.sqlite" --port "$port" --roles "$data/build/roles" \
    --model scripted --login "$data/brain.sqlite"
until curl -sf --max-time 2 "http://127.0.0.1:$port/view" >/dev/null; do sleep 1; done
limb=$data/build/bin/harness-limb
mkdir -p "$data/holder"
chat=$("$data/build/bin/act" "$port" chat orchestrator "$data/holder" "You hold the deploy loop of $name." 2>/dev/null | awk '/^chat / { print $2 }')

# dev/follow as installed, but with no hour between relaunches.
sed 's/^SPACING=3600$/SPACING=0/' dev/follow >"$scratch/follow"
grep -q '^SPACING=0$' "$scratch/follow" || { echo "dev/follow has no line SPACING=3600 to take out" >&2; exit 1; }
chmod +x "$scratch/follow"
mkdir -p "$fake/bin"
ln -s "$repo/demos/follow-step/gh" "$fake/bin/gh"
# Relaunch by hand onto $1, which must be refused.
refused() {
    local said
    if said=$("$limb" relaunch "$unit" "$1" 2>&1); then
        echo "$said"
        echo "the relaunch onto $1 was not refused" >&2
        exit 1
    fi
    echo "$said"
    grep -q '^refused at rehearsal: ' <<<"$said" || { echo "the relaunch onto $1 was not refused" >&2; exit 1; }
}
tick() {
    echo "== a tick"
    PATH=$fake/bin:$PATH FAKE_GITHUB=$fake FOLLOW_WAKE=$chat "$scratch/follow" "$name" "$port"
    tail -n 1 "$state/deploys.jsonl" | jq -c 'select(.kind == "deploy") | {commit, main, from, args, outcome}'
    echo "$name runs $(curl -s --max-time 5 "http://127.0.0.1:$port/view" | jq -r .rows.harness.Harness.source)"
}

merge 9001 success
merge 9002 failure
# A commit off main: on HEAD, without 9001 and 9002.
work checkout -q -b side "$head"
work commit -q --allow-empty -m "Off main"
work push -q origin side
side=$(work rev-parse --short=12 HEAD)
work checkout -q --detach origin/main
echo "== relaunching onto $side, a commit off main"
refused "$side"

echo "== main: 9001 passed, 9002 (main's newest) failed"
tick

merge 9003 success
merge 9004 success
# CI's note on a one-way commit: the scenario databases the build before refused.
work notes --ref=state-format add -m "scenario.demo: refused by the build before" HEAD
work push -q origin refs/notes/state-format
merge 9005 success
echo "== main: 9003, 9004 (noted one-way) and 9005 merged, all passed"
tick
tick

old=$(git -C "$fake/origin.git" rev-parse --short=12 main~4)
echo "== relaunching onto $old (9001), a commit of main older than the running build"
refused "$old"

echo "== deploys.jsonl"
jq -c '{kind, commit, main, args, outcome, key, reason}' "$state/deploys.jsonl"
