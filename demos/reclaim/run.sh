#!/usr/bin/env bash
# dev/reclaim on a work directory made for it: four small cargo clones with
# built targets, beside a local origin whose main has merged one branch.
# Watch its dry run, then its run, free the merged clone and the one
# untouched for 8 days, and keep the clone a process works in and the one
# whose branch is open. Then run `dev/reclaim` with no arguments to see what
# it would free in the agents' real clones (a dry run touches nothing).
set -euo pipefail
cd "$(dirname "$0")/../.."
# Beside the clone, not in it, where cargo would take its crates for the
# harness's own; to the trash at the end.
work=$(dirname "$PWD")/reclaim-demo.ignore
[[ -e $work ]] && safe-rm "$work"
mkdir -p "$work"

origin=$work/origin
mkdir -p "$origin/src"
# [workspace]: its own, not the harness's around it.
printf '[package]\nname = "clone"\nedition = "2024"\n\n[workspace]\n' >"$origin/Cargo.toml"
echo 'fn main() {}' >"$origin/src/main.rs"
git init -q -b main "$origin"
git -C "$origin" add . && git -C "$origin" commit -qm "Start"

made() { # NAME: a clone of origin on branch MC-NAME with a commit and a built target
  git clone -q "$origin" "$work/$1"
  git -C "$work/$1" switch -qc "MC-$1"
  echo "// $1's work" >"$work/$1/src/$1.rs"
  git -C "$work/$1" add src && git -C "$work/$1" commit -qm "$1's work"
  (cd "$work/$1" && cargo build -q)
}
for c in merged busy open old; do made $c; done

# merged and busy's branches land on main; old has seen no change for 8 days.
for c in merged busy; do git -C "$origin" pull -q --no-rebase --no-edit "$work/$c" "MC-$c"; done
for c in merged busy open old; do git -C "$work/$c" fetch -q origin; done
find "$work/merged" "$work/busy" "$work/old" -exec touch -h -d '2 hours ago' {} +
find "$work/old" -path "$work/old/target" -prune -o -exec touch -h -d '8 days ago' {} +

# A process working in busy, as an agent's build would be.
(cd "$work/busy" && exec sleep 300) &
sleeper=$!
trap 'kill $sleeper; safe-rm "$work" >/dev/null' EXIT

echo "== dry run"
dev/reclaim "$work"
echo "== run"
dev/reclaim --run "$work"
echo "== targets left"
ls -d "$work"/*/target 2>/dev/null || echo none
