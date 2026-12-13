#!/usr/bin/env bash
# No record of his box can stop the brain (crates/brain/examples/box_fuzz.rs).
# Free, in memory, no model: 100 brains, each with 300 random records from
# the brain and his face (cuts anywhere in or past his words, inside a
# character, carrying the wrong words or none, to chats that are not his
# open ones; places and sends carrying other text; the splitter's tool on
# random input). Every record folds or is refused in band, every row a
# face draws reads them, every brain replays to the same state, and the
# pieces left tile inside their words, each sent at most once, heard as
# its row's text. A panic or a failed check stops it.
set -euo pipefail
cd "$(dirname "$0")/.."
nice -n 19 cargo build -q --release -p harness-brain --example box_fuzz
nice -n 19 target/release/examples/box_fuzz "$@"
