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
# 4. The core's: another fold, so it folds every record, and says so.
# 5. HEAD again: HEAD's seed was kept for it, and it folds only the records
#    since.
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
build() {
    echo "building $1"
    (cd "$work/clone" && nice -n 19 cargo build -q --locked --workspace --bins --example act)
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

# Start the build $1 on the brain's database, and check its `fold:` line
# says $2.
starts() {
    drive up --build "$work/$1" >/dev/null
    local line
    line=$(grep '^fold: ' "$at/brain.log" | tail -1)
    echo "$1: $line"
    [[ $line == "fold: $2"* ]] || fail "$1 did not start with: $2"
    fold=${line##* }
}
turn() {
    drive say "$chat" "say $1" >/dev/null
    drive settle "$chat" >/dev/null
}

echo "== 1. HEAD, given a chat"
starts head "folded all 0 records, with no seed,"
own=$fold
chat=$(drive chat chat "$work/dir" "say Hello, fold.")
drive settle "$chat" >/dev/null
drive down >/dev/null

echo "== 2. a build that changes only the page"
starts page "opened from the seed at "
[[ $fold == "$own" ]] || fail "a page-only change made another fold id"
turn "A turn on the page's build."
"$work/page/bin/harness-brain" --audit "$at/brain.sqlite"
drive down >/dev/null

echo "== 3. back to HEAD"
starts head "opened from the seed at "
turn "A turn on HEAD."
drive down >/dev/null

echo "== 4. a build that changes the fold"
starts core "folded all "
[[ $fold != "$own" ]] || fail "a change to crates/core kept the fold id"
turn "A turn on another fold."
drive down >/dev/null

echo "== 5. back to HEAD"
starts head "opened from the seed at "
[[ $fold == "$own" ]] || fail "HEAD's fold id changed"
(($(drive log "$chat" | grep -c "A turn on") >= 3)) || fail "the chat lost a turn"
echo "Every build opened as its fold id says, and the chat kept every turn."
