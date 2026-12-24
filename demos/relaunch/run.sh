#!/usr/bin/env bash
# A deploy hands over with no gap, and a broken build bricks nothing.
#
# A throwaway long-lived brain (`dev/serve`, port 4392, scripted and signed
# out, with one live chat) runs this clone's HEAD. It is relaunched as
# `dev/follow` does it, onto commits made on top of HEAD, while curl asks
# for its page every 200 ms:
#   1. a commit off its main, and a good build with a flag no build knows:
#      refused, with the brain never stopped;
#   2. a build whose page breaks drawing a chat: refused at rehearsal,
#      naming the error;
#   3. a build whose records the running one can't read back: refused as
#      one-way;
#   4. a build whose gate fails only on the live database: the build before
#      runs again;
#   5. a build whose brain dies 20 s after it opens: the harness goes back;
#   6. the good build with a new flag: opened, and no request failed.
# It stops at the first step that ends otherwise. The end, or Ctrl-C,
# retires the brain, its unit, its limbs and its state.
#
# The commits have a fixed author and date, so a second run on the same
# HEAD finds their builds in the store (dev/build) and builds nothing.
set -euo pipefail
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
cd "$repo"
name=relaunch-demo port=${PORT:-4392}
unit=harness-$name.service
data=${XDG_DATA_HOME:-$HOME/.local/share}/agent-harness/$name
units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
limbs=${XDG_STATE_HOME:-$HOME/.local/state}/harness/limbs
work=$repo/demos/relaunch/.work.ignore
export GIT_AUTHOR_NAME=demo GIT_AUTHOR_EMAIL=demo@localhost GIT_AUTHOR_DATE=2026-01-01T00:00:00Z
export GIT_COMMITTER_NAME=demo GIT_COMMITTER_EMAIL=demo@localhost GIT_COMMITTER_DATE=2026-01-01T00:00:00Z
step() { printf '\n== %s  %s\n' "$(date +%T)" "$*"; }
die() { echo "FAILED: $*" >&2; exit 1; }

[[ ! -e $data ]] || die "$data exists: a run before didn't clean up"
[[ -z $(ss -Hltn "sport = :$port") ]] || die "something listens on port $port"

builder='' asking=''
retire() {
    step "retire $name"
    [[ -z $asking ]] || kill "$asking" || true
    [[ -z $builder ]] || git -C "$builder" remote remove "$name"
    [[ ! -e $units/$unit ]] || systemctl --user disable --now --quiet "$unit"
    # Its limbs outlive it: each is `harness-limb serve|attach REPLICA.…`.
    if [[ -f $data/brain.sqlite ]]; then
        local replica pid
        replica=$(sqlite3 -readonly "$data/brain.sqlite" "SELECT replica FROM meta")
        for pid in $(ps -eo pid=,args= | awk -v r="$replica." '$2 ~ /harness-limb$/ && index($4, r) == 1 {print $1}'); do
            kill "$pid" || true
        done
        rm -rf "$limbs/$replica".*
    fi
    rm -rf "${units:?}/$unit" "$data" "$work"
    systemctl --user daemon-reload
}
trap retire EXIT
trap "exit 1" INT TERM

# An upstream of its own whose main is HEAD. The machine's builder clone
# (dev/build) gets a remote named for the brain, which a relaunch reads the
# brain's main from.
rm -rf "$work"
mkdir -p "$work/ws"
git init -q --bare "$work/upstream.git"
git push -q "$work/upstream.git" HEAD:refs/heads/main
git clone -q "$work/upstream.git" "$work/clone"
builder=$(dev/build fetch)
git -C "$builder" config "remote.$name.url" "$work/upstream.git"
git -C "$builder" config "remote.$name.fetch" "+refs/heads/*:refs/remotes/$name/*"

# Push to a branch of its own a commit on top of $1 with the message $2,
# with the sed script $4 run on the file $3 if one is given: the commit.
variant() {
    git -C "$work/clone" checkout -q --detach "$1"
    if [[ -n ${3:-} ]]; then
        sed -i "$4" "$work/clone/$3"
        ! git -C "$work/clone" diff --quiet || die "$2: the edit changes nothing in $3"
    fi
    git -C "$work/clone" commit -q --allow-empty -am "$2"
    local commit
    commit=$(git -C "$work/clone" rev-parse --short=12 HEAD)
    git -C "$work/clone" push -q origin "HEAD:refs/heads/demo-$commit"
    echo "$commit"
}

# Relaunch onto $1, which must say $2 and leave the brain running $3; the
# rest is the relaunch's own.
relaunch() {
    "$data/build/bin/harness-limb" relaunch "$unit" "$1" "${@:4}" 2>&1 |
        while IFS= read -r line; do echo "$(date +%T)  $line"; done | tee "$work/said" || true
    grep -qF -- "$2" "$work/said" || die "it never said: $2"
    local exe
    exe=$(readlink -f "/proc/$(systemctl --user show -p MainPID --value "$unit")/exe")
    [[ $exe == */"$3"/bin/* ]] || die "$unit runs $exe, not $3"
}

base=$(git rev-parse --short=12 HEAD)
step "serve $base, with a live chat"
dev/serve "$name" "$port" --model scripted --login "$data/login.sqlite"
"$data/build/bin/act" "$port" chat chat "$work/ws" "say Hello."
while sleep 0.2; do
    curl -s -o /dev/null -m 5 -w '%{http_code} %{time_total}s\n' "http://127.0.0.1:$port/" || true
done >"$work/requests" &
asking=$!

flags=(-- --db "$data/brain.sqlite" --port "$port" --roles "$data/build/roles" --login "$data/login.sqlite" --model scripted)

step "1. a commit off main, then a flag no build knows"
off=$(variant "$base" "demo: off main")
good=$(variant "$base" "demo: a good build")
git -C "$work/clone" push -q origin "$good:refs/heads/main"
relaunch "$off" "$off is not on main" "$base"
relaunch "$good" "refused at rehearsal: " "$base" "${flags[@]}" --no-such-flag

step "2. a page that breaks drawing a chat"
page=$(variant "$good" "demo: a page that breaks drawing a chat" crates/face-web/src/page/log.js \
    's|^function drawEntry(.*{$|&\n  throw new Error("demo: drawEntry breaks");|')
relaunch "$page" "demo: drawEntry breaks" "$base"

step "3. records the running build can't read"
oneway=$(variant "$good" "demo: Launched's build renamed" crates/core/src/build.rs \
    's|^    pub build: BuildId,$|    #[serde(rename = "build_id", alias = "build")]\n&|')
relaunch "$oneway" "this relaunch would be one-way" "$base"

step "4. a gate that fails only on the live database"
live=$(variant "$good" "demo: a gate that fails live" crates/brain/src/main.rs \
    's|^        None => {$|&\n            return Err("gate: decide: the demo build fails live".into());|')
relaunch "$live" "failed its gate: $live did not open" "$base"
[[ $(sqlite3 -readonly "$data/brain.sqlite" "select count(*) from record where record like '%$live%'") == 0 ]] ||
    die "$live wrote to the database"

step "5. a brain that dies 20 s after it opens"
dies=$(variant "$good" "demo: a brain that dies" crates/brain/src/main.rs \
    's|^            install(&db)?;$|&\n            thread::spawn(\|\| {\n                thread::sleep(Duration::from_secs(20));\n                std::process::exit(3);\n            });|')
relaunch "$dies" "went back: $dies opened, then" "$base"

step "6. the good build, with --cap 95/95"
wc -l <"$work/requests" >"$work/before"
relaunch "$good" "opened: $unit runs $good" "$good" "${flags[@]}" --cap 95/95
grep -q '"--cap" "95/95"' "$units/$unit" || die "the unit's file lacks the new flag"
tail -n "+$(($(cat "$work/before") + 1))" "$work/requests" >"$work/asked"
echo "$(wc -l <"$work/asked") requests during it, by status:"
cut -d' ' -f1 "$work/asked" | sort | uniq -c
! grep -qv '^200 ' "$work/asked" || die "a request failed"
echo "the slowest: $(cut -d' ' -f2 "$work/asked" | sort -g | tail -1)"
