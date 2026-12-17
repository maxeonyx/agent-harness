#!/usr/bin/env bash
# A brain opens from a seed of its state rather than folding every record,
# and a dry run counts what collecting values would free.
#
# A test brain answers one chat (scripted model), then is relaunched: its
# shutdown writes a seed, and the same build opens from it, folding only
# the records after it. Watch the two `fold:` lines: the first launch folds
# every record, the second opens from the seed. Then the seed's row, and
# the dry run (crates/store/examples/values.rs) on the brain's database,
# which changes nothing. On a copy of the home brain (`dev/snapshot home
# FILE`), run the dry run alone:
#
#   cargo run --locked -q --release -p harness-store --example values -- FILE
set -euo pipefail
cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
drive() { node dev/drive.mjs "$1" --brain seeds "${@:2}"; }
at=.drive.ignore/seeds
drive down --wipe >/dev/null 2>&1 || true
drive up
mkdir -p "$at-work"
chat=$(drive chat chat "$PWD/$at-work" "Hello, seeds.")
drive settle "$chat"
drive up
grep '^fold:' "$at/brain.log"
drive down
sqlite3 -readonly "$at/brain.sqlite" "SELECT 'seed at ' || n || ' by ' || build || ': ' || length(state) || ' bytes' FROM seed"
cargo run --locked -q --release -p harness-store --example values -- "$at/brain.sqlite"
drive down --wipe
rm -r "$at-work"
