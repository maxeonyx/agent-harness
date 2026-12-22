#!/usr/bin/env bash
# Writing a seed never stops the brain. A seed is the brain's whole state,
# in a file its next start opens from rather than folding every record. A
# test brain (scripted model) keeps one every 20 of its records:
#
# 1. Its first seed is a file, `brain.sqlite-seeds/DIGEST`, which one row of
#    the database names; none of the state is in the database, where writing
#    it would hold up every record.
# 2. The disk "hangs": the next seed is written into a pipe nobody empties,
#    so its write never ends. A chat is still answered, and the brain
#    commits 40 records more, two seeds' worth, starting no second seed.
# 3. `kill -9` in the middle of that write, leaving a cut-short file behind:
#    the brain opens from the first seed and folds the records after it, and
#    the chat goes on where it was. The cut-short file is gone.
# 4. Stopped and started: it opens from the seed its shutdown wrote, the
#    only one left.
# 5. `harness-brain --audit`, beside the brain as it goes on committing,
#    says its state is what its records give. With the seed's row made to
#    claim a record its file doesn't hold, it says what differs, and fails.
#
# Counts, not times, so a loaded machine doesn't move them. It fails with
# seeds written on the brain's loop (2 never ends) or in the database (1).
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

drive down --wipe
drive up --seed-every 20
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
mkfifo "$seeds/writing"
exec 3<>"$seeds/writing"
python3 -c 'import fcntl; fcntl.fcntl(3, fcntl.F_SETPIPE_SZ, 4096)'
until_record $((first + 20))
timeout 60 dd bs=1 count=1 status=none <&3 >/dev/null || fail "no seed was being written into the pipe"
stuck=$(head)
until_record $((stuck + 40))
echo "records $stuck to $(head) committed while one seed was being written"
(($(ask "SELECT count(*) FROM seed WHERE n = $first") == 1)) || fail "the seed before it is gone"
(($(grep -c "a seed of its state" "$at/brain.log") == 1)) || fail "another seed was written meanwhile"

echo "== 3. kill -9 in the middle of the write"
pid=$(cat "$at/pid")
kill -9 "$pid"
exec 3>&-
rm "$seeds/writing"
python3 -c 'import sys; b = open(sys.argv[1], "rb").read(); open(sys.argv[2], "wb").write(b[:len(b) // 2])' "$seeds/$named" "$seeds/writing"
before=$(head)
drive up --seed-every 1000000
grep '^fold:' "$at/brain.log" | tail -1
grep -q "^fold: opened from the seed at $first, folding $((before - first)) records after it" "$at/brain.log" ||
    fail "it did not open from the seed at $first and fold the $((before - first)) records after it"
[[ ! -e $seeds/writing ]] || fail "the cut-short seed is still there"
drive say "$chat" "say Still here."
drive settle "$chat"
(($(drive log "$chat" | grep -c "Still here.") >= 2)) || fail "the chat did not go on"

echo "== 4. stopped, and started again"
drive down
drive up
grep '^fold:' "$at/brain.log" | tail -1
grep '^fold:' "$at/brain.log" | tail -1 | grep -Eq "from the seed at [0-9]+, folding 0 records" || fail "it folded records its last seed held"
(($(ask "SELECT count(*) FROM seed") == 1)) || fail "seeds it replaced are still named"
(($(find "$seeds" -type f | wc -l) == 1)) || fail "seeds it replaced are still on disk"

echo "== 5. an audit beside the running brain"
audit() { "$(dirname "$(drive bin act)")/harness-brain" --audit "$at/brain.sqlite" 2>&1; }
drive say "$chat" "slow 20 long 30" >/dev/null
from=$(head)
audit | tee "$at/audit"
grep -q "^equal: the seed at " "$at/audit" || fail "the audit found a difference, or compared nothing"
drive settle "$chat" >/dev/null
echo "records $from to $(head) committed meanwhile"
python3 -c 'import sqlite3, sys
db = sqlite3.connect(sys.argv[1])
db.execute("UPDATE seed SET n = ?", sys.argv[2:])
db.commit()' "$at/brain.sqlite" "$(head)"
if audit | tee "$at/audit"; then fail "the audit passed a seed that lacks records"; fi
grep -q "not equal: the seed at " "$at/audit" || fail "it does not say what differs"
drive down --wipe
