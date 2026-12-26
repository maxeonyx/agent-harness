//! Taking a redaction's texts out of a database and the files beside it
//! ([crate docs](crate#redactions)).

use std::collections::BTreeSet;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use harness_core::fact::Unmaskable;
use harness_core::id::ValueId;
use harness_core::redaction::Matcher;
use harness_core::schema::Record;
use harness_substrate::What;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, TransactionBehavior, params};

use crate::{Error, LOCK_WAIT, VERSION, digest};

/// How long one try at cutting the log keeps a commit waiting: it holds the
/// file's lock while it waits for whoever still reads.
const HOLDS: Duration = Duration::from_millis(50);
/// How long tries at it go on, and how long after one the next is.
const CUTTING: Duration = Duration::from_secs(60);
const AGAIN: Duration = Duration::from_secs(1);
/// How much of a file is read at once.
const CHUNK: usize = 8 << 20;

/// What finds the texts, and a stop: once set, each step ends with
/// [`Error::Stopped`], having done some whole rows. Every step may be run
/// again from its start, whatever kept it from its end.
pub struct Sweep<'a, M> {
    pub matcher: &'a Matcher<M>,
    pub stop: &'a AtomicBool,
}

/// What [`Sweep::mask`] did.
#[derive(Debug, Default)]
pub struct Masked {
    pub values: BTreeSet<ValueId>,
    pub records: usize,
    /// The records that hold a text and stay as they are ([`masked`]).
    pub left: usize,
}

impl<M: AsRef<str>> Sweep<'_, M> {
    /// Mask every value and record in the replica's store at `path`, while
    /// its own process reads and writes it: a row at a time, so nothing waits
    /// for longer than one takes.
    pub fn mask(&self, path: &Path) -> Result<Masked, Error> {
        let db = open(path)?;
        let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version != VERSION {
            return Err(Error::Version { found: version });
        }
        let mut done = Masked::default();
        let mut after = i64::MIN;
        while let Some((row, id, masked)) =
            next_value(&db, after, |_, bytes| self.matcher.mask(bytes))?
        {
            self.go_on()?;
            after = row;
            if let Some(bytes) = masked {
                // By its id: a store that deletes values uses a row again.
                db.prepare_cached("UPDATE value SET bytes = ? WHERE id = ?")?
                    .execute(params![bytes, id.0.0])?;
                done.values.insert(id);
            }
        }
        let mut after = (String::new(), 0);
        while let Some((at, json)) = next_record(&db, &after)? {
            self.go_on()?;
            match masked(&json, self.matcher) {
                Ok(None) => {}
                Ok(Some(json)) => {
                    db.prepare_cached("UPDATE record SET record = ? WHERE replica = ? AND n = ?")?
                        .execute(params![json, at.0, at.1])?;
                    done.records += 1;
                }
                Err(Unmaskable) => done.left += 1,
            }
            after = at;
        }
        Ok(done)
    }

    /// Take the texts out of what the database at `path` no longer uses:
    /// its log, free pages, and the space inside pages, where SQLite leaves
    /// a copy of a row when it moves one or, unless it is told to overwrite
    /// it, deletes one. False, having cleared none of it, if a row still
    /// holds one.
    ///
    /// For once every row is masked: a text found in the file then is in
    /// space that nothing reads, and is overwritten there, all but its first
    /// and last characters. The one that ends a row and the one that begins
    /// the next could be the same, so they may still be a row's.
    pub fn clear(&self, path: &Path) -> Result<bool, Error> {
        let mut db = open(path)?;
        if self.in_a_row(&db)? {
            return Ok(false);
        }
        self.cut(&db)?;
        let size: u64 = db.pragma_query_value(None, "page_size", |row| row.get(0))?;
        let pages: BTreeSet<u64> = (self.find(path)?.iter()).map(|at| at / size + 1).collect();
        for page in &pages {
            self.go_on()?;
            db.busy_timeout(LOCK_WAIT)?;
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let read = "SELECT data FROM sqlite_dbpage WHERE pgno = ?";
            let data: Option<Vec<u8>> =
                (tx.query_row(read, [page], |row| row.get(0))).optional()?;
            let Some(mut data) = data else { continue };
            let found: Vec<_> = self.matcher.matches(&data).map(|(at, _)| at).collect();
            for at in found {
                data[at.start + 1..at.end - 1].fill(0);
            }
            tx.execute(
                "UPDATE sqlite_dbpage SET data = ? WHERE pgno = ?",
                params![data, page],
            )?;
            tx.commit()?;
        }
        if !pages.is_empty() {
            self.cut(&db)?;
        }
        Ok(true)
    }

    /// Whether a row of `db` holds one of the texts, in any table.
    /// [`Sweep::mask`] says so of values and records it can't mask; the
    /// others are small, and none is ever masked.
    fn in_a_row(&self, db: &Connection) -> Result<bool, Error> {
        let mut tables = db.prepare(
            "SELECT name FROM sqlite_schema \
             WHERE type = 'table' AND name NOT IN ('value', 'record')",
        )?;
        let tables: Vec<String> =
            (tables.query_map([], |row| row.get(0))?).collect::<Result<_, _>>()?;
        for table in tables {
            let mut select = db.prepare(&format!("SELECT * FROM \"{table}\""))?;
            let columns = select.column_count();
            let mut rows = select.query([])?;
            while let Some(row) = rows.next()? {
                self.go_on()?;
                for column in 0..columns {
                    let bytes = match row.get_ref(column)? {
                        rusqlite::types::ValueRef::Text(b) | rusqlite::types::ValueRef::Blob(b) => {
                            b
                        }
                        _ => continue,
                    };
                    if self.matcher.matches(bytes).next().is_some() {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }

    /// Write the log back and cut it to nothing, once nobody reads the file
    /// as it was before.
    fn cut(&self, db: &Connection) -> Result<(), Error> {
        let started = Instant::now();
        db.busy_timeout(HOLDS)?;
        let kept = |how| {
            db.query_row(&format!("PRAGMA wal_checkpoint({how})"), [], |row| {
                row.get::<_, bool>(0)
            })
        };
        loop {
            self.go_on()?;
            // It holds nobody up, and leaves the next little to do.
            let _ = kept("PASSIVE")?;
            if !kept("TRUNCATE")? {
                return Ok(());
            }
            if started.elapsed() > CUTTING {
                return Err(Error::Read);
            }
            thread::sleep(AGAIN);
        }
    }

    /// Where the file at `path` holds one of the texts, as its bytes are on
    /// disk. Nowhere, if it isn't there.
    pub fn find(&self, path: &Path) -> Result<Vec<u64>, Error> {
        let failed = |e| Error::File(path.to_owned(), e);
        let mut file = match File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(failed(e)),
        };
        // The end of what was read before, where one may have begun.
        let keep = self.matcher.longest().saturating_sub(1);
        let mut bytes = Vec::with_capacity(keep + CHUNK);
        let mut from = 0;
        let mut found = Vec::new();
        loop {
            self.go_on()?;
            let read = (&mut file).take(CHUNK as u64).read_to_end(&mut bytes);
            if read.map_err(failed)? == 0 {
                return Ok(found);
            }
            let here = self.matcher.matches(&bytes);
            found.extend(here.map(|(at, _)| from + at.start as u64));
            let done = bytes.len().saturating_sub(keep);
            bytes.drain(..done);
            from += done as u64;
        }
    }

    pub fn go_on(&self) -> Result<(), Error> {
        match self.stop.load(Ordering::Relaxed) {
            true => Err(Error::Stopped),
            false => Ok(()),
        }
    }
}

/// A connection of the sweep's own to a database that is there. What it
/// deletes or replaces is overwritten.
fn open(path: &Path) -> Result<Connection, Error> {
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.busy_timeout(LOCK_WAIT)?;
    db.pragma_update(None, "secure_delete", true)?;
    Ok(db)
}

/// The value after row `after`, with its row and what `read` made of it. Each
/// is a read of its own, so the log can be cut between two.
pub(crate) fn next_value<T>(
    db: &Connection,
    after: i64,
    read: impl FnOnce(ValueId, &[u8]) -> T,
) -> Result<Option<(i64, ValueId, T)>, Error> {
    let next = "SELECT rowid, id, bytes FROM value WHERE rowid > ? ORDER BY rowid LIMIT 1";
    let mut select = db.prepare_cached(next)?;
    let mut rows = select.query([after])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let id = digest(row.get(1)?)?;
    let bytes = row.get_ref(2)?.as_blob().map_err(rusqlite::Error::from)?;
    Ok(Some((row.get(0)?, id, read(id, bytes))))
}

/// Where a record is: its replica and number there.
type At = (String, i64);

/// The JSON of the record after the one at `after`, and where it is.
pub(crate) fn next_record(db: &Connection, after: &At) -> Result<Option<(At, String)>, Error> {
    let next = "SELECT replica, n, record FROM record WHERE (replica, n) > (?, ?) \
                ORDER BY replica, n LIMIT 1";
    let read = |row: &Row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?));
    Ok((db.prepare_cached(next)?)
        .query_row(params![after.0, after.1], read)
        .optional()?)
}

/// A record's `json` as [`crate`] stores it, with what `matcher` finds taken
/// out, or `None` if that is nothing. It is [`Unmaskable`] unless it reads as
/// the same record with each of its facts masked
/// ([`harness_core::fact::Fact::masked`]), as one that a later build wrote
/// and this one can't read never does.
///
/// It is the text that is masked, not what it reads as, so what a later build
/// said in it that this one doesn't know stays.
pub fn masked<M: AsRef<str>>(
    json: &str,
    matcher: &Matcher<M>,
) -> Result<Option<String>, Unmaskable> {
    let Some(masked) = matcher.mask_text(json) else {
        return Ok(None);
    };
    let read = |json| serde_json::from_str::<Record>(json).map_err(|_| Unmaskable);
    let (mut was, is) = (read(json)?, read(&masked)?);
    let What::Said(batch) = &mut was.what else {
        return Err(Unmaskable);
    };
    match batch.redact(matcher).left == 0 && was == is {
        true => Ok(Some(masked)),
        false => Err(Unmaskable),
    }
}
