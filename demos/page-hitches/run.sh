#!/usr/bin/env bash
# demos/page-hitches/run.sh
# What made the page hitch, read from the brain's log alone: on a throwaway
# brain, four hitches made in a page on purpose, each printed as the health
# report in the log has it (hitches.mjs says which and what it checks).
set -euo pipefail
cd "$(dirname "$0")/../.."
node dev/drive.mjs down --brain page-hitches --wipe
trap 'node dev/drive.mjs down --brain page-hitches --wipe' EXIT
node dev/drive.mjs up --brain page-hitches
node demos/page-hitches/hitches.mjs "http://127.0.0.1:$(cat .drive.ignore/page-hitches/port)/" .drive.ignore/page-hitches/brain.log
