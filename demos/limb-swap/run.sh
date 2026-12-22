#!/usr/bin/env bash
# A limb moves onto a new build in its own process while it works. A
# brain runs build A of harness-limb (a copy of this clone's release
# build, or of HARNESS_BUILD's); a scripted chat starts a background `bash` (`sleep 30; echo
# finished`) and opens a headless tab. Then the brain is relaunched with
# its limbs on build B, the same binary with one byte appended, so a
# different build. The limb keeps its pid, its exe names B, its log says
# it moved, and the chat carries on: the bash call settles `finished`
# with `[exit code 0]`, `tabs()` still lists the tab, and stopping it
# says "Closed the tab". It prints each of those and the limb's children,
# none of them a zombie. Scripted, free, about 1 min.
set -euo pipefail
cd "$(dirname "$0")/../.."
repo=$PWD
dir=$repo/.drive.ignore/limb-swap-demo
drive() { node dev/drive.mjs "$1" --brain limb-swap "${@:2}"; }
trap 'drive down' EXIT
drive down --wipe >/dev/null
bin=${HARNESS_BUILD:+$HARNESS_BUILD/bin}
bin=${bin:-$(dev/build --here)}
rm -rf "$dir" && mkdir -p "$dir/A" "$dir/B" "$dir/work"
install -m 755 "$bin/harness-limb" "$dir/A/"
install -m 755 "$bin/harness-limb" "$dir/B/" && printf '\0' >>"$dir/B/harness-limb"
cp -r roles "$dir/roles"
cat >"$dir/roles/swap.md" <<'EOF'
---
name: swap
description: Runs a command and holds a tab, for the limb-swap demo.
model: sonnet
effort: low
tools: [meta, workspace, browser]
starts: []
---
You run what you are told.
EOF

drive up --roles "$dir/roles" --limbs "$dir/A" >/dev/null
page='data:text/html,<title>Kept</title>'
chat=$(drive chat swap "$dir/work" "$(
  cat <<EOF
tool bash {"command":"sleep 30; echo finished", "background": "b", "summary": "Sleep, then finish"}
tool tab {"url":"$page", "background": "t", "summary": "Open a tab"}
tool browser {"script":"for (let i = 0; i < 1e8 && !tabs().some(t => t.tab == 't'); i++); return 'open'","summary":"Wait for the tab"}
say started
EOF
)")
drive settle "$chat" --timeout 60 >/dev/null

# The serving limb is the process holding its state's lock.
limb() {
  for exe in /proc/[0-9]*/exe; do
    p=${exe#/proc/} p=${p%/exe}
    [[ $(readlink "$exe" 2>/dev/null) == "$dir"/* ]] || continue
    ls -l "/proc/$p/fd" 2>/dev/null | grep -q '/lock$' && echo "$p"
  done
  return 0
}
before=$(limb)
echo "limb pid $before, exe $(readlink "/proc/$before/exe")"

drive up --roles "$dir/roles" --limbs "$dir/B" >/dev/null
for _ in $(seq 50); do
  [[ $(readlink "/proc/$before/exe" 2>/dev/null) == "$dir/B/"* ]] && break
  sleep 0.2
done
after=$(limb)
echo "after the relaunch: limb pid $after, exe $(readlink "/proc/$after/exe")"
[[ $before == "$after" ]] || { echo "the limb's pid changed"; exit 1; }
grep 'harness-limb:' "$repo/.drive.ignore/limb-swap/state/harness/limbs"/*/log

drive say "$chat" "$(
  cat <<'EOF'
tool wait {"on":["b"],"summary":"Wait for the bash"}
tool browser {"script":"return tabs().map(t => t.tab + ' ' + t.title + ': ' + t.whose)","summary":"List the tabs"}
tool stop {"call":"t","summary":"Close the tab"}
tool wait {"summary":"Wait for the tab's call"}
say done
EOF
)" >/dev/null
drive settle "$chat" --timeout 60 >/dev/null || true
drive log "$chat" --full | sed -n '/→ wait/,$p'

echo "the limb's children:"
ps -o pid,stat,comm --ppid "$after" || true
zombies=$(ps -o stat= --ppid "$after" | grep -c Z || true)
echo "zombies: $zombies"
