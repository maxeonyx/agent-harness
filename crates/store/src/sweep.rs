//! Taking a redaction's texts out of a database and the files beside it
//! ([crate docs](crate#redactions)).

use std::collections::{BTreeMap, BTreeSet};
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

/// What [`Sweep::mask`] did, and how far it got: every row there was is
/// masked, and what is written later comes after these.
#[derive(Debug, Default)]
pub struct Masked {
    pub values: BTreeSet<ValueId>,
    /// The records that hold a text and stay as they are ([`masked`]).
    pub left: usize,
    /// The last value, by its row, if any.
    value: Option<i64>,
    /// The last record of each replica.
    records: BTreeMap<String, i64>,
}

/// How a database is once [`Sweep::clear`] is done with it.
#[derive(Debug, PartialEq, Eq)]
pub enum Cleared {
    /// Its whole file was searched after, and holds none of the texts.
    Clean,
    /// A row holds one and can't lose it. What no row uses was not cleared.
    Row,
    /// It holds one, which a limb may have stored meanwhile.
    Held,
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
        self.rest(&db, &mut done)?;
        Ok(done)
    }

    /// Mask every row written since `done`.
    fn rest(&self, db: &Connection, done: &mut Masked) -> Result<(), Error> {
        let mut after = done.value.unwrap_or(i64::MIN);
        while let Some((row, id, masked)) =
            next_value(db, after, |_, bytes| self.matcher.mask(bytes))?
        {
            self.go_on()?;
            if let Some(bytes) = masked {
                // By its id: another may have that row by now.
                db.prepare_cached("UPDATE value SET bytes = ? WHERE id = ?")?
                    .execute(params![bytes, id.0.0])?;
                done.values.insert(id);
            }
            after = row;
        }
        done.value = Some(after);
        let mut after = (String::new(), 0);
        while let Some((at, json)) = next_record(db, &after)? {
            self.go_on()?;
            if let Some(seen) = done.records.get(&at.0)
                && at.1 <= *seen
            {
                after = (at.0, *seen);
                continue;
            }
            match masked(&json, self.matcher) {
                Ok(None) => {}
                Ok(Some(json)) => {
                    db.prepare_cached("UPDATE record SET record = ? WHERE replica = ? AND n = ?")?
                        .execute(params![json, at.0, at.1])?;
                }
                Err(Unmaskable) => done.left += 1,
            }
            done.records.insert(at.0.clone(), at.1);
            after = at;
        }
        Ok(())
    }

    /// Take the texts out of what the brain's database at `path` no longer
    /// uses: its log, free pages, and the space inside pages, where SQLite
    /// leaves a copy of a row when it moves one.
    ///
    /// Its rows are `done`, and are masked again as far as others have come
    /// since, under the lock that lets no more come. (It never deletes one, so a
    /// new one always comes after those.) So a text found in a page then is in
    /// space that nothing reads, and is overwritten there, all but its first
    /// and last characters. The one that ends a row and the one that begins the
    /// next could be the same, so they may still be a row's.
    pub fn clear(&self, path: &Path, done: &mut Masked) -> Result<Cleared, Error> {
        let mut db = open(path)?;
        if done.left > 0 || self.in_a_row(&db)? {
            return Ok(Cleared::Row);
        }
        self.cut(&db)?;
        let found = self.find(path)?;
        if found.is_empty() {
            return Ok(Cleared::Clean);
        }
        let size: u64 = db.pragma_query_value(None, "page_size", |row| row.get(0))?;
        let pages: BTreeSet<u64> = found.iter().map(|at| at / size + 1).collect();
        for page in pages {
            db.busy_timeout(LOCK_WAIT)?;
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            // Now that nothing else is stored: a text that is lifted stops
            // this before the first row that holds it again.
            self.go_on()?;
            self.rest(&tx, done)?;
            if done.left > 0 || self.in_a_row(&tx)? {
                tx.commit()?;
                return Ok(Cleared::Row);
            }
            let read = "SELECT data FROM sqlite_dbpage WHERE pgno = ?";
            let data: Option<Vec<u8>> =
                (tx.query_row(read, [page], |row| row.get(0))).optional()?;
            if let Some(mut data) = data {
                let found: Vec<_> = self.matcher.matches(&data).map(|(at, _)| at).collect();
                for at in found {
                    data[at.start + 1..at.end - 1].fill(0);
                }
                tx.execute(
                    "UPDATE sqlite_dbpage SET data = ? WHERE pgno = ?",
                    params![data, page],
                )?;
            }
            tx.commit()?;
        }
        self.cut(&db)?;
        Ok(match self.find(path)?.is_empty() {
            true => Cleared::Clean,
            false => Cleared::Held,
        })
    }

    /// The same for a limb's store, whose rows are `done`: the file is made anew
    /// from them ([`crate::Store::collect`] does so too, now and then). A limb deletes
    /// rows without overwriting them, so part of a text may be left there, which
    /// nothing would find. It is small, so its limb doesn't wait for long.
    pub fn rebuild(&self, path: &Path, done: &Masked) -> Result<Cleared, Error> {
        let db = open(path)?;
        db.execute_batch("VACUUM")?;
        self.cut(&db)?;
        Ok(match (done.left, self.find(path)?.is_empty()) {
            (_, true) => Cleared::Clean,
            (0, false) => Cleared::Held,
            (_, false) => Cleared::Row,
        })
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
/// deletes or replaces is overwritten. It holds the file's lock for no sync of
/// the disk, which could keep the brain's commits waiting: the next of those
/// syncs what this wrote, and what is lost before that is swept again.
fn open(path: &Path) -> Result<Connection, Error> {
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.busy_timeout(LOCK_WAIT)?;
    db.pragma_update(None, "secure_delete", true)?;
    db.pragma_update(None, "synchronous", "normal")?;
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
