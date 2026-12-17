#!/usr/bin/env bash
# The spine: a brain on its database, a PC tab and a phone tab linked over
# wss, and three brain restarts; README.md says what each part shows.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --locked -q --release -p harness-brain -p harness-limb-machine --bins --example spine
# Everything the demo starts carries this mark; its limbs outlive their
# brains, so what is left is ended when it finishes.
mark=HARNESS_OWNER_spine-demo-$$
trap 'demos/end.sh "$mark"' EXIT
env "$mark=1" target/release/examples/spine
