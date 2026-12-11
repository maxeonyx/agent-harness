#!/usr/bin/env bash
# What the forecast costs a running brain, on the scratch brain
# `tell-fold-cost`: a record of realistic size (300 pull requests read,
# 120 of them with his review history, 20 reviews and 10 answers people
# wait on, his leave, and 60 takes, each of which reads what he owes as
# it folds), then the fold of that record and a read of what he owes, as
# the face makes one for every view (crates/brain/examples/fold_cost.rs).
# Synthetic data only. Prints the two times.
brain=tell-fold-cost
source "$(dirname "$0")/owed-lib.sh"
nice -n 19 cargo build -q --release --bins --example act --example fold_cost
up

now=$(($(date +%s) * 1000))
hour=3600000
morning() { echo $(($(date -d "$(date -d "-$1 days" +%F) 08:00" +%s) * 1000)); }
party() { jq -cn --arg who "$1" --arg rel "$2" --argjson since "$3" '{who: {source: "github.com", name: $who}, relation: $rel, since: $since}'; }
with() { jq -cn --argjson p "$(printf '%s\n' "${@:2}" | jq -sc .)" "$1 | .parties = \$p"; }

for n in $(seq 1 300); do
  if ((n <= 120)); then
    asked=$(morning $((3 + n / 2)))
    answered=$((asked + (1 + n % 7) * hour))
    says=$(with "$(pr "$n" "Old change $n" merged '{"Outside": {"source": "github.com", "name": "sam"}}' '[]' null '{"Done": null}')" \
      "$(party sam author null)" "$(party max asked "$asked")" "$(party max "reviewed: approved" "$answered")")
  elif ((n <= 140)); then
    asked=$((now - (n - 120) * 5 * hour))
    says=$(with "$(pr "$n" "Wants review $n" "review requested" '"Max"' "[$(gh "p$n")]")" \
      "$(party "p$n" author null)" "$(party max asked "$asked")")
  elif ((n <= 150)); then
    says=$(jq -cn "$(pr "$n" "Asks $n" commented '"Max"' "[$(gh "q$n")]" $((now - (n - 140) * 7 * hour)))")
  else
    says=$(jq -cn "$(pr "$n" "Someone else's $n" open '{"Outside": {"source": "github.com", "name": "sam"}}')")
  fi
  read_pr "$n" "$says" $((now - n * 60000))
done
until_owed '.lines | length == 31'
max fact "$(jq -cn --arg f "$(date -d "+12 days" +%F)" --arg b "$(date -d "+30 days" +%F)" '{Away: {from: $f, back: $b, off: "Max", holds: true}}')" | tail -1
for i in $(seq 1 60); do
  max took "$(thing $((121 + i % 30)))" >/dev/null
done
echo "  $(attention | jq '.lines | length') lines owed; $(attention | jq '.tell.people | length') people to tell"
drive down >/dev/null
cp "$at/brain.sqlite" "$at/copy.sqlite"
cp "$at/brain.sqlite-wal" "$at/copy.sqlite-wal" 2>/dev/null || true
nice -n 19 target/release/examples/fold_cost "$at/copy.sqlite"
