#!/usr/bin/env bash
# A brain's flags change through a relaunch, with no gap in its face.
#
# A throwaway long-lived brain (`dev/serve`, unit harness-flags-demo, port
# 4394, the scripted model) runs this clone's HEAD, from a scratch clone of
# it. Then, onto an empty commit on top:
#
# 1. `dev/serve NAME PORT --model scripted --no-such-flag`: the new build's
#    gate on a copy refuses the flag, so the relaunch is refused and the
#    brain never stopped: same process, same unit file.
# 2. `dev/serve NAME PORT --model scripted --cap 95/95`, while curl asks for
#    the page every 200 ms: the new build opens with `--cap`, no request
#    fails, and the unit file now names `--cap`.
# 3. The same with `--cap 90/90` onto the build it already runs: a flag
#    changes with no new commit.
# 4. The brain is killed -9: the unit's restart runs it with `--cap 90/90`.
#
# The rehearsal and each gate stream one short real response: a few real
# requests. About 10 minutes, most of it a release build and two 3-minute
# watches.
set -euo pipefail
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
name=${NAME:-flags-demo} port=${PORT:-4394}
unit=harness-$name.service
home=${XDG_DATA_HOME:-$HOME/.local/share}/agent-harness
work=$repo/.demo-flags.ignore
file=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/$unit
step() { printf '\n== %s\n' "$*"; }
brain() {
    local pid
    pid=$(systemctl --user show -p MainPID --value "$unit")
    echo "process $pid: $(tr '\0' ' ' < "/proc/$pid/cmdline")"
    echo "unit file: $(grep '^ExecStart=' "$file")"
}
# dev/serve with these flags, asking for the page every 200 ms throughout.
relaunch_asking() {
    while sleep 0.2; do
        printf '%s %s\n' "$(date +%T.%N | cut -c1-12)" \
            "$(curl -sk -o /dev/null -m 5 -w '%{http_code} %{time_total}s' "https://localhost:$port/" || true)"
    done > "$work/requests.log" &
    local asking=$!
    "$work/clone/dev/serve" "$name" "$port" "$@"
    kill "$asking"
    echo "$(wc -l < "$work/requests.log") requests; by status:"
    awk '{print $2}' "$work/requests.log" | sort | uniq -c
    brain
}

systemctl --user -q is-active "$unit" && systemctl --user stop "$unit"
rm -rf "$work" "$home/$name"
mkdir -p "$work"
git init -q --bare "$work/upstream.git"
git -C "$repo" push -q "$work/upstream.git" HEAD:refs/heads/main
git clone -q "$work/upstream.git" "$work/clone"
git clone -q "$work/upstream.git" "$home/$name/source"
export CARGO_TARGET_DIR=$repo/.demo-flags-target.ignore
git -C "$work/clone" config user.name demo
git -C "$work/clone" config user.email demo@localhost

base=$(git -C "$work/clone" rev-parse --short=12 HEAD)
[[ -d $home/builds/$base ]] && installed="" || installed=$base
step "serve $base"
"$work/clone/dev/serve" "$name" "$port" --model scripted
brain
git -C "$work/clone" commit -q --allow-empty -m "demo: the next build"
next=$(git -C "$work/clone" rev-parse --short=12 HEAD)
git -C "$work/clone" push -q origin HEAD:refs/heads/main

step "relaunch onto $next with a flag no build knows: refused"
if "$work/clone/dev/serve" "$name" "$port" --model scripted --no-such-flag; then
    echo "UNEXPECTED: it opened" >&2
    exit 1
fi
brain

step "relaunch onto $next adding --cap 95/95, asking for the page every 200 ms"
relaunch_asking --model scripted --cap 95/95

step "relaunch onto $next, the build it runs, changing to --cap 90/90"
relaunch_asking --model scripted --cap 90/90

step "kill -9 the brain: the unit's restart runs it with --cap 90/90"
systemctl --user kill -s SIGKILL --kill-whom=main "$unit"
for _ in $(seq 60); do
    sleep 1
    curl -sk -o /dev/null -m 2 "https://localhost:$port/" && break
done
brain

step "end: retire the brain's unit and delete the demo's builds"
systemctl --user disable --now --quiet "$unit"
rm "$file"
systemctl --user daemon-reload
for build in $installed "$next"; do
    [[ -d $home/builds/$build ]] && chmod -R u+w "$home/builds/$build" && rm -rf "$home/builds/$build"
done
rm -rf "$home/$name"
