#!/usr/bin/env bash
# The loaders refuse what does not exist, and a check needs no model (2.3
# in docs/dev-loop.md). A scripted brain runs once, so its database knows
# its limbs and what they offer, and goes down. Then, with the network off
# (`unshare -rn`: a namespace with only a loopback, which is down):
#   1. `harness-brain --check DB --pathways fold,decide,serve` folds the
#      database, decides and serves it, and asks no model;
#   2. the same check, with a role file naming a misspelt tool set and the
#      skills file a misspelt skill, fails naming each file and line;
#   3. the first check again with HOME at an empty directory, a machine
#      without Max's skills (a CI runner), passes, saying the skills are
#      not checked there.
# Scripted: no model call.
set -euo pipefail
cd "$(dirname "$0")/../.."
brain=loaders-refuse
at=.drive.ignore/$brain
node dev/drive.mjs down --brain $brain --wipe
node dev/drive.mjs up --brain $brain
node dev/drive.mjs down --brain $brain
offline() { unshare -rn "$@"; }
check() { offline target/release/harness-brain --check "$1" --pathways fold,decide,serve --roles "$2"; }

echo "== the network is off: the provider cannot be reached"
if offline curl -sS -m 5 -o /dev/null https://api.anthropic.com/v1/models; then
    echo "FAIL: the provider answered with the network off"; exit 1
fi

echo "== 1. fold, decide and serve with no model"
check "$at/brain.sqlite" roles

echo "== 2. a misspelt tool set and skill are refused, by file and line"
misspelt=$at/roles.misspelt
cp -r roles "$misspelt"
sed -i 's/^tools: \[meta, config, web, workspace\]$/tools: [meta, config, web, worksapce]/' "$misspelt/engineer.md"
sed -i 's/^check$/chek/' "$misspelt/skills.txt"
if said=$(check "$at/brain.sqlite" "$misspelt" 2>&1); then
    echo "$said"; echo "FAIL: the check passed a misspelt tool set and skill"; exit 1
fi
grep -E 'engineer.md|skills.txt:24' <<<"$said"
for want in "engineer.md:6: no tool set \`worksapce\`" "skills.txt:24: no skill \`chek\`"; do
    grep -qF "$want" <<<"$said" || { echo "FAIL: the check did not say: $want"; exit 1; }
done

echo "== 3. a machine without Max's skills checks only the skills file's form"
home=$PWD/$at/home
mkdir -p "$home"
said=$(HOME=$home check "$at/brain.sqlite" roles 2>&1) || { echo "$said"; echo "FAIL: the check failed where no skills are"; exit 1; }
echo "$said"
grep -q "no skills directory at $home/.claude/skills" <<<"$said" || { echo "FAIL: the check did not say the skills are not checked"; exit 1; }
echo "== passed"
