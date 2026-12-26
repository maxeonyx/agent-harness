//! A replica's [`Storage`] in one SQLite file: the records it holds, the
//! values they name, the replica's own [`ReplicaId`] and, for the brain,
//! the [`Seed`]s of its state, in files beside it.
//!
//! The brain keeps its records here, and so does a limb process for its
//! own [`harness_substrate::Log`]. The substrate decides what to keep; the
//! store only holds it: [`Storage::commit`] puts and drops records in one
//! transaction, [`Storage::load`] gives every record back, and
//! [`Seeds::after`] gives a replica's after a seed one at a time.
//!
//! # Schema
//!
//! ```sql
//! meta(replica)                     -- this replica's id, minted on first open
//! record(replica, n, clock, vals, record)
//! value(id, bytes)                  -- every byte a record names
//! seed(n, build, digest, state)     -- names the file holding the brain's state as of its record n
//! ```
//!
//! The file may hold one table more, `login`: the claude.ai login, which
//! `harness_provider::Login` keeps there and the store never reads.
//!
//! `replica` is the 16-hex [`ReplicaId`] and `n` the record's number there, so
//! `(replica, n)` is its [`Time`]. `record` is the substrate's JSON of the
//! [`Record`], without the bytes of a [`Batch`]'s `values`: those go to
//! `value` by [`ValueId`], and `vals` lists their ids in order (32 bytes
//! each), so the batch is put back whole on load. Values sit apart from the
//! records, so the large bytes (prompts, messages, tool output) are stored
//! once and never sit in the rows a load reads. A dropped record leaves its
//! values in place. A limb deletes them later, a few at a time
//! ([`Store::collect`]), since nothing but its records' own load reads them.
//! The brain keeps every value: its history and its face read them by id.
//! One that a secret was taken out of keeps its id, so its bytes no longer have
//! that digest ([`Bytes::held`]).
//!
//! # Seeds
//!
//! A seed of a long-lived brain is hundreds of megabytes, and SQLite has one
//! writer at a time: while a transaction holds a seed, no record commits. So
//! its bytes are a file, `DB-seeds/DIGEST`, and the database holds one short
//! row naming it by its digest ([`ValueId::of`]), committed once the file is
//! synced. The row is what makes a file a seed: a file no row names (a write
//! cut short, a seed replaced) is nothing, and is deleted; a row whose file
//! is gone (a copy of the database alone) is no seed, and one whose file
//! does not match its digest is an error, so either way every record is
//! folded instead.
//!
//! [`Shelf`] writes and deletes the files, from any thread, and never
//! touches the database. The rows are the store's ([`Store::name`]): the
//! connection that commits the records commits them, between two records, so
//! no record waits for a seed's writer, and a seed costs the records one
//! more commit of a row.
//!
//! The newest seed is kept of the fold that runs, of the fold of the build
//! that going back would start, if that is another, and, until the next
//! start, of the fold that a relaunch rehearsed. While the build that going
//! back would start isn't known, every other fold's stay.
//!
//! `build` is the code that folded it, by its
//! [`FoldId`](harness_core::build::FoldId), and `state` is empty. A build
//! from before fold ids writes its own build's id there, and one from before
//! the files the bytes in `state`; each still does if it is run again. None
//! reads another's row, so any of them opens the same database after any
//! other, from a seed of its own or by folding every record.
//!
//! What a build from before fold ids does to this one's seeds:
//!
//! - one from before the files keeps the newest row of another build's, and
//!   leaves every file. Gone back to for good, it never deletes them: up to
//!   three, 1.4 GB on a long-lived brain, in `DB-seeds/`, to delete by hand;
//! - one with the files (`a138e3c8`) keeps, of the others', only the seed
//!   keyed by the ID of the build it would go back to, so it deletes every
//!   seed keyed by a fold, and coming forward again folds every record.
//!
//! # Redactions
//!
//! A redaction ([`harness_core::redaction`]) takes some texts out of all this,
//! while the store's own process goes on reading and writing it. [`Sweep`]
//! has the steps, over a connection of its own:
//!
//! 1. [`Sweep::mask`] reads every value and record, and writes back each that
//!    holds a text with a mask in its place, a row to a transaction. Nothing
//!    that names a value changes.
//! 2. [`Sweep::cut`] cuts the write-ahead log to nothing. Only the log's
//!    readers can hold it up: a reader that stays for longer than it waits is
//!    an error, so a sweep never ends with the log uncut. A limb's store is
//!    small, so it is made anew first ([`Sweep::rebuild`]).
//! 3. [`Sweep::left`] reads every row again, and counts those that still hold
//!    one.
//! 4. [`Shelf::sweep`] deletes each seed that holds one. It is made again
//!    from the records.
//!
//! What this leaves is space the brain's file no longer uses. SQLite overwrites
//! what it deletes there (`secure_delete`), but a page that is rebalanced keeps
//! copies of the rows that moved, until something else is written over them.
//! No read through SQLite finds those, and nor does the backup, which is SQL.
//! Making the file anew would keep the brain waiting for minutes, and its
//! pages are not worth writing by hand.
//!
//! Each step may be cut short anywhere, by a crash or a full disk, and the
//! whole run again from its start.
//!
//! # Across builds
//!
//! Only these tables are a boundary between builds: [`VERSION`] says
//! which layout a file has, and a file of a layout this build does not
//! know is refused. The records are not: a fact a later build said in a
//! word this build lacks loads as [`harness_core::fact::Fact::Unknown`],
//! and a record this build cannot read otherwise as
//! [`harness_substrate::Unread`], each kept as it was written, with its
//! values put back. A build that knows its facts reads it again. A record is
//! rewritten only to take a secret out of it. Nor is `seed` part of the
//! layout: a build from before it never reads it, and one with it adds it
//! to a file that lacks it, so a relaunch either way opens the file.
//!
//! # Durability
//!
//! Write-ahead log, with a full sync at each commit: a commit that returned
//! survives a crash of the process or the machine, and one that had not is
//! wholly there or wholly absent. SQLite is built to sync with `fdatasync`
//! (`.cargo/config.toml`): `fsync` also waits for the file system's journal,
//! and so for what every other program on the machine is writing. A brain's log
//! is written back by a second connection ([`Store::write_back`]), which is
//! safe from SQLite 3.51.3 on: one before it can corrupt a file that two
//! connections write and write back at the same instant
//! (<https://sqlite.org/wal.html#walresetbug>). A second connection that only reads the
//! file (a face reading value bytes, the `sqlite3` shell) never blocks the
//! writer. Three others may write, each holding the lock for no more than a
//! row: the login, where a brain keeps it in its own file, a relaunch's
//! rehearsal, which names the seed the next build left ([`Store::name`]), and
//! a sweep.
//!
//! [`Storage::commit`] outwaits what passes: a full disk, whichever of the
//! database's files finds it so, or another process holding the lock. A replica can do nothing it cannot
//! store, and what reached it while it waits is still its sender's to send.
//! Any other failure is an error, and does not pass by trying again.

#[macro_use]
extern crate harness_runtime;

use std::collections::BTreeSet;
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use harness_core::fact::Batch;
use harness_core::id::{Digest, ReplicaId, Time, ValueId};
use harness_core::schema::{Harness, Record};
use harness_core::value::Bytes;
use harness_runtime::watchdog;
use harness_substrate::{Seed, Seeds, Storage, What};
use rusqlite::ffi::SQLITE_IOERR_SHMSIZE;
use rusqlite::{
    Connection, ErrorCode, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};

/// The tables' layout, bumped by any change to them: a file of another
/// layout is refused rather than misread.
const VERSION: i64 = 6;

const SCHEMA: &str = "
CREATE TABLE meta (
    replica TEXT NOT NULL
) STRICT;

CREATE TABLE record (
    replica TEXT NOT NULL,
    n INTEGER NOT NULL CHECK (n > 0),
    clock INTEGER NOT NULL,
    vals BLOB NOT NULL,
    record TEXT NOT NULL,
    PRIMARY KEY (replica, n)
) STRICT, WITHOUT ROWID;

CREATE TABLE value (
    id BLOB PRIMARY KEY,
    bytes BLOB NOT NULL
) STRICT;
";

const SEED: &str = "
CREATE TABLE IF NOT EXISTS seed (
    n INTEGER PRIMARY KEY CHECK (n > 0),
    build TEXT NOT NULL,
    digest BLOB NOT NULL,
    state BLOB NOT NULL
) STRICT;
";

mod shelf;
mod sweep;

pub use shelf::{Shelf, Written};
pub use sweep::{Sweep, masked};

/// The most the write-ahead log keeps on disk once it is written back: a
/// burst past it gives its space back.
const LOG_BYTES: i64 = 64 << 20;

/// How often the log is written back, where a thread does it
/// ([`Store::write_back`]).
const WRITE_BACK: Duration = Duration::from_secs(5);

/// How often it goes on at once, for what was committed meanwhile. A log
/// written back whole is written over by the next commit rather than grown.
const CATCH_UP: usize = 4;

/// How long one try at the file's lock lasts.
const LOCK_WAIT: Duration = Duration::from_secs(5);

/// How long a commit waits between tries at what passes.
const AGAIN: Duration = Duration::from_millis(500);

/// How long one [`Store::collect`] goes on deleting.
const COLLECTING: Duration = Duration::from_millis(10);

/// The free space in the file past which [`Store::collect`] gives it back.
const FREE_BYTES: i64 = 64 << 20;

/// One replica's storage. Opened by the one process of that replica; other
/// connections to the file only read, but for the one that writes its log
/// back ([`Store::write_back`]).
pub struct Store {
    path: PathBuf,
    db: Connection,
    replica: ReplicaId,
}

impl Store {
    /// Open the store at `path`, creating it, and minting its place, if it
    /// does not exist.
    pub fn open(path: impl AsRef<Path>) -> Result<Store, Error> {
        let path = path.as_ref().to_owned();
        let mut db = Connection::open(&path)?;
        durable(&db)?;
        db.busy_timeout(LOCK_WAIT)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        match version {
            0 => {
                tx.execute_batch(SCHEMA)?;
                tx.execute(
                    "INSERT INTO meta (replica) VALUES (?)",
                    [mint()?.to_string()],
                )?;
                tx.pragma_update(None, "user_version", VERSION)?;
            }
            VERSION => {}
            found => return Err(Error::Version { found }),
        }
        tx.execute_batch(SEED)?;
        let replica: String = tx.query_row("SELECT replica FROM meta", [], |row| row.get(0))?;
        tx.commit()?;
        let replica = replica
            .parse()
            .map_err(|_| Error::Corrupt("meta.replica"))?;
        Ok(Store { path, db, replica })
    }

    /// Open the store at `path` without writing to it: it must exist, in
    /// this layout, and nothing it is asked to commit is written until
    /// [`Store::write`]. What a new build reads before it has shown it
    /// works, so the build before it finds the file as it left it.
    pub fn read(path: impl AsRef<Path>) -> Result<Store, Error> {
        let path = path.as_ref().to_owned();
        let db = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db.pragma_update(None, "query_only", true)?;
        db.busy_timeout(LOCK_WAIT)?;
        let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version != VERSION {
            return Err(Error::Version { found: version });
        }
        let replica: String = db.query_row("SELECT replica FROM meta", [], |row| row.get(0))?;
        let replica = replica
            .parse()
            .map_err(|_| Error::Corrupt("meta.replica"))?;
        Ok(Store { path, db, replica })
    }

    /// Let a store opened by [`Store::read`] write, as [`Store::open`]'s
    /// does.
    pub fn write(&self) -> Result<(), Error> {
        self.db.pragma_update(None, "query_only", false)?;
        durable(&self.db)?;
        self.db.execute_batch(SEED)?;
        Ok(())
    }

    /// Have a thread write the log back into the database, for as long as this
    /// process runs. A commit then waits for its own bytes to reach the disk,
    /// and never for the many pages, all over a large file, that a thousand
    /// before it changed. Should the thread fail or fall behind, the commit
    /// that takes the log past [`LOG_BYTES`] does it.
    ///
    /// Only a brain does this, and from then on what it deletes or replaces is
    /// overwritten, so the file doesn't keep what a redaction took out.
    pub fn write_back(&self) -> Result<(), Error> {
        let page: i64 = (self.db).pragma_query_value(None, "page_size", |row| row.get(0))?;
        let db = Connection::open(&self.path)?;
        durable(&db)?;
        (self.db).pragma_update(None, "wal_autocheckpoint", LOG_BYTES / page)?;
        (self.db).pragma_update(None, "secure_delete", true)?;
        thread::spawn(move || {
            let mut said = false;
            loop {
                thread::sleep(WRITE_BACK);
                for _ in 0..CATCH_UP {
                    let left = db.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |row| {
                        Ok(row.get::<_, i64>(1)? - row.get::<_, i64>(2)?)
                    });
                    match left {
                        Ok(1..) => {}
                        Ok(_) => break,
                        Err(e) => {
                            if !said {
                                errln!(
                                    "harness-store: {}: its log is not written back beside commits, which may be slower: {e}",
                                    db.path().unwrap_or("?")
                                );
                            }
                            said = true;
                            break;
                        }
                    }
                }
            }
        });
        Ok(())
    }

    /// Read the database as it is at one moment, whatever another
    /// connection commits, from the next read until [`Store::release`].
    /// Until then the write-ahead log keeps all that is committed.
    pub fn hold(&self) -> Result<(), Error> {
        Ok(self.db.execute_batch("BEGIN")?)
    }

    /// End what [`Store::hold`] began.
    pub fn release(&self) -> Result<(), Error> {
        Ok(self.db.execute_batch("COMMIT")?)
    }

    /// The file, for a reader of its own ([`Store::read`]) on another thread.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Where seeds' files are written, from any thread, one at a time.
    pub fn shelf(&self) -> Shelf {
        Shelf::new(&self.path)
    }

    /// Make `written` the seed of the code `fold`, in place of every seed but
    /// the newest of `fold`, of `back`, what the build that going back would
    /// start keys its seeds by, and of the others, which may be what the next
    /// build's rehearsal left. With no `back`, it isn't known, and only those
    /// of `fold` are replaced. Their files are for [`Shelf::sweep`].
    pub fn name(&self, written: &Written, fold: &str, back: Option<&str>) -> Result<(), Error> {
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT OR REPLACE INTO seed (n, build, digest, state) VALUES (?, ?, ?, x'')",
            params![written.n, fold, written.id.0.0],
        )?;
        retain(&tx, fold, back, false)?;
        tx.commit()?;
        Ok(())
    }

    /// Delete every seed but the newest of `fold` and of `back`, or, with no
    /// `back`, only those of `fold` replaced, and those whose bytes a build from before the
    /// files kept in the database. Deleting one of
    /// those takes as long as it is big, so this is for before the brain
    /// serves.
    pub fn tidy(&self, fold: &str, back: Option<&str>) -> Result<(), Error> {
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        retain(&tx, fold, back, true)?;
        tx.commit()?;
        Ok(())
    }

    /// Whether a seed of `fold` is named.
    pub fn seeded(&self, fold: &str) -> Result<bool, Error> {
        Ok(self.newest_row(fold)?.is_some())
    }

    /// The record and file of the newest seed of `fold`.
    fn newest_row(&self, fold: &str) -> Result<Option<(u64, ValueId)>, Error> {
        // A file only ever opened read-only by builds with seeds has none.
        let table = "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'seed'";
        if (self.db.query_row(table, [], |_| Ok(())).optional()?).is_none() {
            return Ok(None);
        }
        let newest = "SELECT n, digest FROM seed WHERE build = ? ORDER BY n DESC LIMIT 1";
        (self.db)
            .query_row(newest, [fold], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?
            .map(|(n, id)| Ok((n, digest(id)?)))
            .transpose()
    }

    /// Every seed's file, as its row names it.
    pub fn named(&self) -> Result<BTreeSet<ValueId>, Error> {
        let mut select = self.db.prepare("SELECT digest FROM seed")?;
        let mut rows = select.query([])?;
        let mut named = BTreeSet::new();
        while let Some(row) = rows.next()? {
            named.insert(digest(row.get(0)?)?);
        }
        Ok(named)
    }

    /// The replica whose records this is.
    pub fn replica(&self) -> ReplicaId {
        self.replica
    }

    /// The bytes named `id`, if they are stored.
    pub fn value(&self, id: ValueId) -> Result<Option<Vec<u8>>, Error> {
        Ok(self
            .db
            .prepare_cached("SELECT bytes FROM value WHERE id = ?")?
            .query_row([id.0.0], |row| row.get(0))
            .optional()?)
    }

    /// Delete some of the values that no record held here names, for about
    /// [`COLLECTING`], and return whether more may be left. Once none is,
    /// the space they leave is given back if it is large and most of the
    /// file; otherwise later values reuse it.
    ///
    /// Only for a replica whose values are read by nothing but
    /// [`Storage::load`]: a brain reads its own by id, long after, so a
    /// store that names a seed, as only a brain's does, is refused.
    pub fn collect(&self) -> Result<bool, Error> {
        let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        if tx.query_row("SELECT EXISTS (SELECT 1 FROM seed)", [], |row| row.get(0))? {
            return Err(Error::Seeded);
        }
        let mut named = BTreeSet::new();
        {
            let mut select = tx.prepare_cached("SELECT vals FROM record")?;
            let mut rows = select.query([])?;
            while let Some(row) = rows.next()? {
                let vals: Vec<u8> = row.get(0)?;
                named.extend(vals.chunks(32).map(<[u8]>::to_vec));
            }
        }
        let started = Instant::now();
        let mut more = false;
        {
            let mut next = tx.prepare_cached(
                "SELECT rowid, id FROM value WHERE rowid > ? ORDER BY rowid LIMIT 1",
            )?;
            let mut delete = tx.prepare_cached("DELETE FROM value WHERE rowid = ?")?;
            let mut at = i64::MIN;
            while let Some((row, id)) = next
                .query_row([at], |row| Ok((row.get(0)?, row.get::<_, Vec<u8>>(1)?)))
                .optional()?
            {
                at = row;
                if named.contains(&id) {
                    continue;
                }
                delete.execute([row])?;
                if started.elapsed() >= COLLECTING {
                    more = true;
                    break;
                }
            }
        }
        tx.commit()?;
        if !more {
            self.shrink()?;
        }
        Ok(more)
    }

    /// Give the file's free space back, if it is large and most of the
    /// file: it costs a copy of what is not free.
    fn shrink(&self) -> Result<(), Error> {
        let pragma = |name| {
            self.db
                .pragma_query_value(None, name, |row| row.get::<_, i64>(0))
        };
        let free = pragma("freelist_count")?;
        if free * pragma("page_size")? > FREE_BYTES && free > pragma("page_count")? / 2 {
            // The file is cut when the log is written back to it.
            self.db
                .execute_batch("VACUUM; PRAGMA wal_checkpoint(PASSIVE)")?;
        }
        Ok(())
    }

    /// Every stored value's id and size in bytes, without its bytes.
    pub fn sizes(&self) -> Result<Vec<(ValueId, u64)>, Error> {
        let mut select = self.db.prepare("SELECT id, length(bytes) FROM value")?;
        let mut rows = select.query([])?;
        let mut sizes = Vec::new();
        while let Some(row) = rows.next()? {
            sizes.push((digest(row.get(0)?)?, row.get(1)?));
        }
        Ok(sizes)
    }

    /// Give `value` every value, and then `record` every record's JSON. Each
    /// is a read of its own, so what is stored meanwhile is given too, and the
    /// log can be cut.
    pub fn each(
        &self,
        mut value: impl FnMut(ValueId, &[u8]),
        mut record: impl FnMut(&str),
    ) -> Result<(), Error> {
        let mut after = i64::MIN;
        while let Some((row, ..)) = sweep::next_value(&self.db, after, &mut value)? {
            after = row;
        }
        let mut after = (String::new(), 0);
        while let Some((at, json)) = sweep::next_record(&self.db, &after)? {
            record(&json);
            after = at;
        }
        Ok(())
    }

    /// Every record, in `(replica, n)` order, each with the ids of the
    /// values it carries and none of their bytes: a batch comes back with
    /// no `values`, its facts naming them by id as ever.
    pub fn bare(&self) -> Result<Vec<(Record, Vec<ValueId>)>, Error> {
        let mut select = self
            .db
            .prepare("SELECT vals, record FROM record ORDER BY replica, n")?;
        let mut rows = select.query([])?;
        let mut records = Vec::new();
        while let Some(row) = rows.next()? {
            let vals: Vec<u8> = row.get(0)?;
            let carried = vals.chunks(32).map(|id| digest(id.to_vec()));
            let record = serde_json::from_str(&row.get::<_, String>(1)?)?;
            records.push((record, carried.collect::<Result<_, Error>>()?));
        }
        Ok(records)
    }
}

/// Delete the rows of the seeds that [`Store::name`] says are replaced,
/// leaving one that holds a seed's bytes, or, if `whole`, those that
/// [`Store::tidy`] does.
fn retain(tx: &Transaction, fold: &str, back: Option<&str>, whole: bool) -> Result<(), Error> {
    tx.execute(
        "DELETE FROM seed WHERE (length(state) = 0 OR ?3) \
         AND (build = ?1 OR ?2 IS NOT NULL) \
         AND n IS NOT (SELECT max(n) FROM seed WHERE build = ?1) \
         AND n IS NOT (SELECT max(n) FROM seed WHERE build = ?2) \
         AND (?3 OR n IS NOT (SELECT max(n) FROM seed WHERE build != ?1 AND build IS NOT ?2))",
        params![fold, back, whole],
    )?;
    Ok(())
}

/// Make each commit on `db` survive a crash of the machine once it
/// returns.
fn durable(db: &Connection) -> Result<(), Error> {
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "synchronous", "FULL")?;
    db.pragma_update(None, "journal_size_limit", LOG_BYTES)?;
    Ok(())
}

/// The [`ValueId`] stored as `bytes`.
fn digest(bytes: Vec<u8>) -> Result<ValueId, Error> {
    let bytes = bytes.try_into().map_err(|_| Error::Corrupt("value id"))?;
    Ok(ValueId(Digest(bytes)))
}

impl Store {
    /// The record stored as `vals` and `json`, with its values put back:
    /// into its batch as they are, or, for a record this build cannot
    /// read, into its JSON, as it was written.
    fn record(&self, vals: Vec<u8>, json: String) -> Result<Record, Error> {
        let mut record: Record = serde_json::from_str(&json)?;
        if vals.is_empty() {
            return Ok(record);
        }
        let values = vals.chunks(32).map(|id| {
            let id = digest(id.to_vec())?;
            let bytes = self.value(id)?.ok_or(Error::Missing(id))?;
            // Damaged bytes go by their own name, so what is said of this one
            // is refused, and the rest of the records still open.
            Ok(Bytes::held(id, bytes).unwrap_or_else(Bytes::from))
        });
        match &mut record.what {
            What::Said(batch) => batch.values = values.collect::<Result<_, Error>>()?,
            What::Unread(_) => {
                let mut record: serde_json::Value = serde_json::from_str(&json)?;
                let json = (record.pointer_mut("/what/Said/values"))
                    .ok_or(Error::Corrupt("record.vals"))?;
                *json = values
                    .map(|bytes| Ok(serde_json::to_value(bytes?)?))
                    .collect::<Result<_, Error>>()?;
                return Ok(serde_json::from_value(record)?);
            }
            What::Included(_) => return Err(Error::Corrupt("record.vals")),
        }
        Ok(record)
    }
}

impl Storage<Harness> for Store {
    type Error = Error;

    /// Every record, in `(replica, n)` order.
    fn load(&self) -> Result<Vec<Record>, Error> {
        let mut select = self
            .db
            .prepare("SELECT vals, record FROM record ORDER BY replica, n")?;
        let mut rows = select.query([])?;
        let mut records = Vec::new();
        while let Some(row) = rows.next()? {
            records.push(self.record(row.get(0)?, row.get(1)?)?);
        }
        Ok(records)
    }

    /// It returns once they are stored: what passes ([`Error::passes`]) it
    /// waits out, saying so.
    fn commit(&mut self, put: &[Record], drop: &[Time]) -> Result<(), Error> {
        let started = Instant::now();
        let mut waits = false;
        loop {
            match self.put(put, drop) {
                Err(why) if why.passes() => {
                    if !waits {
                        say(format_args!(
                            "{}: cannot store a record yet, and waits until it can: {why}",
                            self.path.display()
                        ));
                        waits = true;
                    }
                    watchdog::alive();
                    thread::sleep(AGAIN);
                }
                done => {
                    if waits && done.is_ok() {
                        say(format_args!(
                            "{}: stored the record after {:.1}s",
                            self.path.display(),
                            started.elapsed().as_secs_f64()
                        ));
                    }
                    return done;
                }
            }
        }
    }
}

/// Say a line on stderr, dropping it if nothing reads it.
fn say(line: fmt::Arguments<'_>) {
    let _ = writeln!(std::io::stderr(), "harness-store: {line}");
}

impl Store {
    /// Put and drop records in one transaction, or change nothing.
    fn put(&mut self, put: &[Record], drop: &[Time]) -> Result<(), Error> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut remove = tx.prepare_cached("DELETE FROM record WHERE replica = ? AND n = ?")?;
        for time in drop {
            remove.execute(params![time.replica.to_string(), time.n])?;
        }
        // One already here is the same, unless something was taken out of
        // either: a redaction lifted since lets it be whole again.
        let mut value = tx.prepare_cached(
            "INSERT INTO value (id, bytes) VALUES (?, ?) ON CONFLICT (id) DO UPDATE \
             SET bytes = excluded.bytes WHERE length(bytes) != length(excluded.bytes)",
        )?;
        let mut insert = tx.prepare_cached(
            "INSERT INTO record (replica, n, clock, vals, record) VALUES (?, ?, ?, ?, ?)",
        )?;
        for record in put {
            let mut vals = Vec::new();
            let json = match &record.what {
                What::Said(batch) => {
                    for bytes in &batch.values {
                        let id = bytes.id();
                        value.execute(params![id.0.0, &bytes[..]])?;
                        vals.extend(id.0.0);
                    }
                    serde_json::to_string(&Record {
                        what: What::Said(Batch {
                            values: Vec::new(),
                            facts: batch.facts.clone(),
                        }),
                        ..*record
                    })?
                }
                What::Included(_) | What::Unread(_) => serde_json::to_string(record)?,
            };
            insert.execute(params![
                record.at.replica.to_string(),
                record.at.n,
                record.clock.0,
                vals,
                json
            ])?;
        }
        std::mem::drop((remove, value, insert));
        tx.commit()?;
        Ok(())
    }
}

impl Seeds<Harness> for Store {
    fn newest(&self, fold: &str) -> Result<Option<Seed>, Error> {
        let Some((n, id)) = self.newest_row(fold)? else {
            return Ok(None);
        };
        let bytes = self.shelf().read(id)?;
        Ok(bytes.map(|bytes| Seed { n, bytes }))
    }

    fn head(&self, replica: ReplicaId) -> Result<u64, Error> {
        let head = "SELECT coalesce(max(n), 0) FROM record WHERE replica = ?";
        Ok(self
            .db
            .query_row(head, [replica.to_string()], |row| row.get(0))?)
    }

    /// The open `SELECT` is one read transaction, which what it reads
    /// besides is in.
    fn after(
        &self,
        after: Time,
        each: &mut dyn FnMut(Record, Option<Record>),
    ) -> Result<(), Error> {
        let mut select = self.db.prepare_cached(
            "SELECT vals, record FROM record WHERE replica = ? AND n > ? ORDER BY n",
        )?;
        let mut include = self
            .db
            .prepare_cached("SELECT vals, record FROM record WHERE replica = ? AND n = ?")?;
        let mut rows = select.query(params![after.replica.to_string(), after.n])?;
        while let Some(row) = rows.next()? {
            let record = self.record(row.get(0)?, row.get(1)?)?;
            let of = match record.includes() {
                Some(of) => include
                    .query_row(params![of.replica.to_string(), of.n], |row| {
                        Ok((row.get(0)?, row.get(1)?))
                    })
                    .optional()?
                    .map(|(vals, json)| self.record(vals, json))
                    .transpose()?,
                None => None,
            };
            each(record, of);
        }
        Ok(())
    }
}

/// A new replica's id, from the OS's entropy.
fn mint() -> Result<ReplicaId, Error> {
    let mut bytes = [0; 8];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(ReplicaId(u64::from_le_bytes(bytes)))
}

/// Why the store could not do what was asked.
#[derive(Debug)]
pub enum Error {
    /// The database failed: the file, the disk, a lock held too long.
    Sqlite(rusqlite::Error),
    /// A stored record is not a record: its envelope, which every build
    /// reads, does not parse.
    Json(serde_json::Error),
    /// The OS gave no entropy to mint the replica's id.
    Entropy(std::io::Error),
    /// The file was written by another version of this schema.
    Version { found: i64 },
    /// A column does not hold what this schema writes there.
    Corrupt(&'static str),
    /// A record names a value the store does not hold.
    Missing(ValueId),
    /// A seed's file could not be written, read or deleted.
    Seed(PathBuf, std::io::Error),
    /// A seed's file does not hold what its row names.
    Mismatched(PathBuf),
    /// Its values were to be collected, and it is a brain's.
    Seeded,
    /// Another process still reads the file as it was, so its log can't be cut.
    Read,
    /// A file a sweep searches could not be read or replaced.
    File(PathBuf, std::io::Error),
    /// A sweep was told to stop.
    Stopped,
}

impl Error {
    /// Whether what failed can pass with no one touching this process: a
    /// full disk, or a lock another process holds. A write that finds no room
    /// in the log's index (`-shm`) is an I/O error to SQLite, but one of its
    /// own, said of nothing else.
    fn passes(&self) -> bool {
        matches!(self, Error::Sqlite(e) if matches!(
            e.sqlite_error_code(),
            Some(ErrorCode::DiskFull | ErrorCode::DatabaseBusy)
        ) || e.sqlite_error().is_some_and(|e| e.extended_code == SQLITE_IOERR_SHMSIZE))
    }

    /// Whether the file itself no longer holds what a store wrote, as a power
    /// cut can leave it: opening it again fails the same way.
    pub fn damaged(&self) -> bool {
        match self {
            Error::Sqlite(e) => matches!(
                e.sqlite_error_code(),
                Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
            ),
            Error::Json(_) | Error::Corrupt(_) | Error::Missing(_) => true,
            Error::Entropy(_)
            | Error::Version { .. }
            | Error::Seed(..)
            | Error::Mismatched(_)
            | Error::Seeded
            | Error::Read
            | Error::File(..)
            | Error::Stopped => false,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Sqlite(error) => write!(f, "store database: {error}"),
            Error::Json(error) => write!(f, "stored record unreadable: {error}"),
            Error::Entropy(error) => write!(f, "no entropy for a new replica id: {error}"),
            Error::Version { found } => {
                write!(f, "store schema version {found}, expected {VERSION}")
            }
            Error::Corrupt(column) => write!(f, "store column {column} is malformed"),
            Error::Missing(id) => write!(f, "a stored record names value {id}, not stored"),
            Error::Seed(at, error) => write!(f, "the seed file {}: {error}", at.display()),
            Error::Mismatched(at) => write!(
                f,
                "the seed file {} does not hold the bytes its name and row say",
                at.display()
            ),
            Error::Seeded => write!(
                f,
                "a store with a seed is a brain's, which keeps its values"
            ),
            Error::Read => write!(f, "something still reads the database as it was"),
            Error::File(at, error) => write!(f, "{}: {error}", at.display()),
            Error::Stopped => write!(f, "told to stop"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Sqlite(error) => Some(error),
            Error::Json(error) => Some(error),
            Error::Entropy(error) | Error::Seed(_, error) | Error::File(_, error) => Some(error),
            Error::Version { .. }
            | Error::Corrupt(_)
            | Error::Missing(_)
            | Error::Mismatched(_)
            | Error::Seeded
            | Error::Read
            | Error::Stopped => None,
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Error {
        Error::Sqlite(error)
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Error {
        Error::Json(error)
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Error {
        Error::Entropy(error)
    }
}
