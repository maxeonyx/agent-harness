#!/usr/bin/env bash
# The Send button's tip with an empty box: a scripted brain's page opens a
# new chat's box and checks the Send button has its tip. Leaves the brain
# `send-tip` running.
set -euo pipefail
cd "$(dirname "$0")/../.."
drive() { node dev/drive.mjs "$1" --brain send-tip "${@:2}"; }
drive down --wipe
drive up
drive page click "#new" wait ".compose .go.send" eval 'document.querySelector(".compose .go.send").getAttribute("aria-label")'
echo "send-tip: ok"
