#!/usr/bin/env bash
# The Edge keeper on Linux, standing in for Max's Edge on Windows:
# a headless browser (dev/chromium.mjs) for Edge, two browser contexts for
# his and Kibra's profiles, and a Unix socket for the named pipe. Two clients, each through
# `harness-edge connect` as a browser tool set would over ssh, see only
# their own profile's tabs; Browser.close and closing the other's tab are
# refused; a client that drops and comes back under the same name can close
# the tab it opened before. Prints each exchange, then the keeper's log.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --locked -q -p harness-edge
dir=$PWD/target/edge-keeper
rm -rf "$dir"
mkdir -p "$dir"
exec node demos/edge-keeper/clients.mjs target/debug/harness-edge "$dir"
