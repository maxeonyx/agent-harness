#!/usr/bin/env bash
# Writing a seed never stops the brain, and no record it says it has is lost
# to its disk. A seed is the brain's whole state, in a file its next start
# opens from rather than folding every record. A test brain (scripted model)
# keeps one every 20 of its records, on a disk this demo slows and fills
# (`disk.c`, preloaded into it):
#
# 1. Its first seed is a file, `brain.sqlite-seeds/DIGEST`, which one row of
#    the database names; none of the state is in the database, where writing
#    it would hold up every record.
# 2. The disk "hangs": the next seed's sync never ends. A chat is still
#    answered, and the brain commits 40 records more, two seeds' worth,
#    starting no second seed.
# 3. `kill -9` in the middle of that write, leaving a cut-short file behind:
#    the brain opens from the first seed and folds the records after it, and
#    the chat goes on where it was. The cut-short file is gone.
# 4. The disk is slow: every sync the brain makes takes 9 s but for those of
#    the thread that commits its records. A commit waits 5 s for the
#    database's lock, so a seed that took the lock for a sync of its own
#    would stop the brain. A seed is kept while the chat goes on.
# 5. Stopped and started: it opens from the seed its shutdown wrote, the
#    only one left.
# 6. `harness-brain --audit`, beside the brain as it goes on committing,
#    says its state is what its records give. With the seed's row made to
#    claim a record its file doesn't hold, it says what differs, and fails.
#    Of a copy whose newest record can't be read, it says that the record is
#    skipped, which is not a difference, and fails in another way.
# 7. The newest seed's file is damaged: the gate says so and passes, folding every
#    record, where a relaunch would otherwise be refused for a cache.
# 8. The disk is full as the first of two commands ends, and the brain is
#    killed before it can store that. Started again, it has both results:
#    the machine's limb still held the first, and sent it again.
#
# Counts, not times, so a loaded machine doesn't move them. It fails with
# seeds written on the brain's loop (2 never ends), in the database (1), or
# named by a second writer (4), and with a record that could not be stored
# passed over (8).
set -euo pipefail
cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
drive() { node dev/drive.mjs "$1" --brain seeds "${@:2}"; }
at=.drive.ignore/seeds
seeds=$at/brain.sqlite-seeds
fail() { echo "FAIL: $*"; exit 1; }
ask() {
    python3 -c 'import sqlite3, sys
db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
for row in db.execute(sys.argv[2]): print(*row)' "$at/brain.sqlite" "$1"
}
head() { ask "SELECT max(n) FROM record WHERE replica = (SELECT replica FROM meta)"; }
# Have the chat answer until the brain's newest record is $1.
until_record() {
    for turn in $(seq 60); do
        if (($(head) >= $1)); then return; fi
        drive say "$chat" "say Turn $turn, towards record $1." >/dev/null
        drive settle "$chat" --timeout 60 >/dev/null
    done
    fail "60 turns did not reach record $1: the newest is $(head)"
}
# Until $2 lines of the log match $1.
logged() {
    for _ in $(seq 300); do
        if (($(grep -c "$1" "$at/brain.log") >= $2)); then return; fi
        sleep 0.2
    done
    fail "a minute, and the log has no line $2 of: $1"
}

disk=$PWD/$at/disk
# Start the brain on that disk.
up() { LD_PRELOAD=$disk/disk.so DISK=$disk drive up "$@"; }

drive down --wipe
mkdir -p "$disk"
cc -shared -fPIC -o "$disk/disk.so" demos/seeds/disk.c -ldl
up --seed-every 20
mkdir -p "$at/dir"
chat=$(drive chat chat "$PWD/$at/dir" "say Hello, seeds.")
drive settle "$chat"

echo "== 1. a seed is a file the database names"
until_record 20
logged "kept a seed of its state" 1
ask "SELECT 'seed as of record ' || n || ': ' || length(state) || ' bytes in the database, named ' || lower(hex(digest)) FROM seed"
(($(ask "SELECT max(length(state)) FROM seed") == 0)) || fail "the database holds a seed's bytes"
named=$(ask "SELECT lower(hex(digest)) FROM seed")
first=$(ask "SELECT n FROM seed")
stat -c '%s bytes, mode %a, in %n' "$seeds/$named"
[[ $(stat -c %a "$seeds/$named" "$seeds") == $'600\n700' ]] || fail "others can read the seed"

echo "== 2. a seed whose write never ends holds up nothing"
echo 1000000 >"$disk/slow"
until_record $((first + 20))
writing() { find "$seeds" -name 'writing-*'; }
for _ in $(seq 100); do [[ -z $(writing) ]] || break; sleep 0.1; done
[[ -n $(writing) ]] || fail "no seed is being written"
stuck=$(head)
until_record $((stuck + 40))
echo "records $stuck to $(head) committed while one seed was being written"
(($(ask "SELECT count(*) FROM seed WHERE n = $first") == 1)) || fail "the seed before it is gone"
(($(grep -c "a seed of its state" "$at/brain.log") == 1)) || fail "another seed was written meanwhile"

echo "== 3. kill -9 in the middle of the write"
pid=$(cat "$at/pid")
kill -9 "$pid"
rm "$disk/slow"
[[ -n $(writing) ]] || fail "the kill left no cut-short seed"
before=$(head)
up --seed-every 1000000
grep '^fold:' "$at/brain.log" | tail -1
grep -q "^fold: opened from the seed at $first, folding $((before - first)) records after it" "$at/brain.log" ||
    fail "it did not open from the seed at $first and fold the $((before - first)) records after it"
for _ in $(seq 100); do [[ -n $(writing) ]] || break; sleep 0.1; done
[[ -z $(writing) ]] || fail "the cut-short seed is still there"
drive say "$chat" "say Still here."
drive settle "$chat"
(($(drive log "$chat" | grep -c "Still here.") >= 2)) || fail "the chat did not go on"

echo "== 4. a slow disk holds up no record"
drive down
up --seed-every 20
echo 9 >"$disk/slow"
kept=$(grep -c "kept a seed of its state" "$at/brain.log")
until_record $(($(ask "SELECT max(n) FROM seed") + 20))
# It talks all the while, so records commit whatever the seed is doing, for
# as long as the seed's two syncs take: far less than the two minutes it has.
turn=0
until=$((SECONDS + 120))
while (($(grep -c "kept a seed of its state" "$at/brain.log") == kept)); do
    ((SECONDS < until)) || fail "no seed was kept on the slow disk"
    turn=$((turn + 1))
    drive say "$chat" "say Slow $turn." >/dev/null
    drive settle "$chat" --timeout 60 >/dev/null
done
rm "$disk/slow"
# One may have fallen due since: it ends once its sync does.
for _ in $(seq 300); do [[ -n $(writing) ]] || break; sleep 0.1; done
echo "$turn turns meanwhile: $(grep "kept a seed of its state" "$at/brain.log" | tail -1)"

echo "== 5. stopped, and started again"
drive down
up
grep '^fold:' "$at/brain.log" | tail -1
grep '^fold:' "$at/brain.log" | tail -1 | grep -Eq "from the seed at [0-9]+, folding 0 records" || fail "it folded records its last seed held"
(($(ask "SELECT count(*) FROM seed") == 1)) || fail "seeds it replaced are still named"
(($(find "$seeds" -type f | wc -l) == 1)) || fail "seeds it replaced are still on disk"

echo "== 6. an audit beside the running brain"
audit() { "$(cat "$at/bin")/harness-brain" --audit "$at/brain.sqlite" 2>&1; }
drive say "$chat" "slow 20 long 30" >/dev/null
from=$(head)
audit | tee "$at/audit"
grep -q "^equal: the seed at " "$at/audit" || fail "the audit found a difference, or compared nothing"
drive settle "$chat" >/dev/null
echo "records $from to $(head) committed meanwhile"
copy=$PWD/$at/copy
mkdir "$copy"
python3 -c 'import sqlite3, sys
sqlite3.connect(sys.argv[1]).execute("VACUUM INTO ?", sys.argv[2:])
db = sqlite3.connect(sys.argv[2])
newest, = db.execute("SELECT max(n) FROM record WHERE replica = (SELECT replica FROM meta)").fetchone()
db.execute("UPDATE record SET vals = ?, record = json_set(record, ?, json(?)) WHERE replica = (SELECT replica FROM meta) AND n = ?",
           (b"", "$.what", "{\"Said\": 1}", newest))
db.commit()' "$at/brain.sqlite" "$copy/brain.sqlite"
cp -r "$seeds" "$copy/"
exit=0
"$(cat "$at/bin")/harness-brain" --audit "$copy/brain.sqlite" | tee "$at/audit" || exit=$?
[[ $exit == 2 ]] && grep -q "^skipped: " "$at/audit" || fail "the audit exits $exit on a record it skips"
python3 -c 'import sqlite3, sys
db = sqlite3.connect(sys.argv[1])
db.execute("UPDATE seed SET n = ?", sys.argv[2:])
db.commit()' "$at/brain.sqlite" "$(head)"
if audit | tee "$at/audit"; then fail "the audit passed a seed that lacks records"; fi
grep -q "not equal: the seed at " "$at/audit" || fail "it does not say what differs"

echo "== 7. a damaged seed costs time, not the relaunch"
drive down
echo damage >>"$(find "$seeds" -type f)"
"$(cat "$at/bin")/harness-brain" --check "$at/brain.sqlite" --pathways fold,decide 2>&1 | tee "$at/check.log"
grep -q "a seed of its state does not load" "$at/check.log" || fail "the gate does not say that the seed is damaged"
up --allow "a seed of its state does not load"

echo "== 8. a full disk loses nothing a limb said"
both=$(drive chat chat "$PWD/$at/dir" 'tool bash {"command":"sleep 5; echo The first.","summary":"One"}
tool bash {"command":"sleep 20; echo The second.","summary":"Two"}
say Both came.')
for _ in $(seq 100); do (($(drive log "$both" | grep -c "echo The")  < 2)) || break; sleep 0.1; done
echo 28 >"$disk/fail"
logged "cannot store a record yet" 1
grep "cannot store a record yet" "$at/brain.log" | tail -1
kill -9 "$(cat "$at/pid")"
rm "$disk/fail"
# No seed has replaced the damaged one.
up --allow "cannot store a record yet" --allow "a seed of its state does not load"
drive settle "$both" --timeout 120
for said in "The first." "The second."; do
    drive log "$both" | grep -v "echo" | grep "$said" || fail "the chat never had: $said"
done
drive down --wipe
