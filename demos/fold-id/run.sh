#!/usr/bin/env bash
# A build that folds as the build before it did opens from that build's
# seed; one whose fold differs in any way folds every record.
#
#   demos/fold-id/run.sh
#
# Three builds of this clone's HEAD, made here in a scratch clone: HEAD
# itself, HEAD with a comment more in the page, and HEAD with a comment more
# in `crates/core`. One test brain (scripted model) runs each in turn on the
# same database:
#
# 1. HEAD, given a chat. It keeps a seed as it stops.
# 2. The page's: it opens from HEAD's seed, folding nothing, though it is
#    another build. The chat goes on, and an audit says its state is what
#    its records give.
# 3. HEAD again: it opens from the page build's seed, so going back is as
#    quick.
# 4. The core's: another fold, so it folds every record. HEAD is what going
#    back would start, so HEAD's seed is kept by the fold ID HEAD says, and
#    no other. HEAD's audit compares nothing, rather than call that old seed
#    the state's.
# 5. HEAD again: it opens from that seed, and folds only the records since.
# 6. The core's again, over a build that never says its fold: it goes on
#    at once, says so after 60 s, and deletes no other fold's seed.
#
# From 2 on each starts as a relaunch starts it (`--candidate`), so the brain
# itself makes the links `build` and `previous` beside its database, and
# reads the way back's fold through `previous`.
#
# About 10 minutes, nearly all of it the three builds (debug, through the
# machine's compiler cache). It uses no build store and no installed brain.
set -euo pipefail

repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
cd "$repo"
work=$repo/demos/fold-id/.work.ignore
at=.drive.ignore/fold-id
drive() { node dev/drive.mjs "$1" --brain fold-id "${@:2}"; }
fail() { echo "FAIL: $*"; exit 1; }
trap 'drive down --wipe >/dev/null; rm -rf "$work"' EXIT
rm -rf "$work"
mkdir -p "$work/dir"
git clone -q "$repo" "$work/clone"

# The build of the scratch clone's tree as it is, in $work/$1.
# Lightly optimised: without, a brain takes over a minute to open its roles.
build() {
    echo "building $1"
    (cd "$work/clone" && CARGO_PROFILE_DEV_OPT_LEVEL=1 nice -n 19 cargo build -q --locked --workspace --bins --example act)
    mkdir -p "$work/$1/bin"
    cp "$work/clone/target/debug/"{harness-brain,harness-limb,examples/act} "$work/$1/bin/"
    cp -r roles "$work/$1/roles"
}
build head
echo "// Demo: a page-only change." >>"$work/clone/crates/face-web/src/page/base.js"
build page
git -C "$work/clone" checkout -q .
echo "// Demo: a change to the fold." >>"$work/clone/crates/core/src/build.rs"
build core

# Start the build $1 on the brain's database, with drive's options $3...,
# and check that its `fold:` line says $2 and that it links itself.
starts() {
    drive up --build "$work/$1" "${@:3}" >/dev/null
    local line
    line=$(grep '^fold: ' "$at/brain.log" | tail -1)
    echo "$1: $line"
    [[ $line == "fold: $2"* ]] || fail "$1 did not start with: $2"
    fold=${line##* }
    for _ in $(seq 300); do
        if [[ $(readlink "$at/build") == "$work/$1" ]]; then return; fi
        sleep 0.1
    done
    fail "$1 did not link itself as the build"
}
turn() {
    drive say "$chat" "say $1" >/dev/null
    drive settle "$chat" >/dev/null
}
# The folds with a seed, a line each.
folds() {
    python3 -c 'import sqlite3, sys
db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
for row in db.execute("SELECT DISTINCT build FROM seed ORDER BY build"): print(*row)' "$at/brain.sqlite"
}
way_back() { [[ $(readlink "$at/previous") == "$work/$1" ]] || fail "previous links $(readlink "$at/previous"), not $1"; }

echo "== 1. HEAD, given a chat"
mkdir -p "$at"
ln -sfn "$work/head" "$at/build"
starts head "folded all 0 records, with no seed,"
own=$fold
chat=$(drive chat chat "$work/dir" "say Hello, fold.")
drive settle "$chat" >/dev/null
drive down >/dev/null

echo "== 2. a build that changes only the page"
starts page "opened from the seed at " --candidate
[[ $fold == "$own" ]] || fail "a page-only change made another fold id"
way_back head
turn "A turn on the page's build."
"$work/page/bin/harness-brain" --audit "$at/brain.sqlite"
drive down >/dev/null

echo "== 3. back to HEAD"
starts head "opened from the seed at " --candidate
way_back page
turn "A turn on HEAD."
drive down >/dev/null

echo "== 4. a build that changes the fold"
starts core "folded all " --candidate
other=$fold
[[ $other != "$own" ]] || fail "a change to crates/core kept the fold id"
way_back head
turn "A turn on another fold."
if "$work/head/bin/harness-brain" --audit "$at/brain.sqlite" >"$work/audit"; then fail "HEAD's audit passed on another fold's brain"; fi
cat "$work/audit"
grep -q "^compared nothing: " "$work/audit" || fail "HEAD's audit does not say it compared nothing"
drive down >/dev/null
both=$(printf '%s\n' "$own" "$other" | sort)
[[ $(folds) == "$both" ]] || fail "the seeds kept are not the two builds'"
echo "HEAD's seed is kept beside the core's"

echo "== 5. back to HEAD"
starts head "opened from the seed at " --candidate
[[ $fold == "$own" ]] || fail "HEAD's fold id changed"
way_back core
(($(drive log "$chat" | grep -c "A turn on") >= 3)) || fail "the chat lost a turn"
drive down >/dev/null

echo "== 6. a way back that never says its fold"
mkdir -p "$work/stuck/bin"
printf '#!/bin/sh\nexec sleep 1000\n' >"$work/stuck/bin/harness-brain"
chmod +x "$work/stuck/bin/harness-brain"
ln -sfn "$work/stuck" "$at/build"
stay="other builds' seeds stay"
starts core "opened from the seed at " --candidate --allow "$stay"
way_back stuck
for _ in $(seq 700); do
    if grep "$stay" "$at/brain.log"; then break; fi
    sleep 0.1
done
drive settle "$chat" --allow "$stay" >/dev/null
drive down --allow "$stay" >/dev/null
grep -q "$stay" "$at/brain.log" || fail "it does not say that the seeds stay"
[[ $(folds) == "$both" ]] || fail "a seed was deleted that may be the way back's"
echo "Every build opened as its fold id says, and the chat kept every turn."
