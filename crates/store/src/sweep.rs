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
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params};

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

impl<M: AsRef<str>> Sweep<'_, M> {
    /// Mask every value and record in the replica's store at `path`, while
    /// its own process reads and writes it: a row at a time, so nothing waits
    /// for longer than one takes. Returns the values that held a text. What
    /// holds one still, [`Sweep::left`] says.
    pub fn mask(&self, path: &Path) -> Result<BTreeSet<ValueId>, Error> {
        let db = open(path)?;
        let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version != VERSION {
            return Err(Error::Version { found: version });
        }
        let mut held = BTreeSet::new();
        let mut after = i64::MIN;
        while let Some((row, id, masked)) =
            next_value(&db, after, |_, bytes| self.matcher.mask(bytes))?
        {
            self.go_on()?;
            if let Some(bytes) = masked {
                // Another may have that row by now.
                db.prepare_cached("UPDATE value SET bytes = ? WHERE rowid = ? AND id = ?")?
                    .execute(params![bytes, row, id.0.0])?;
                held.insert(id);
            }
            after = row;
        }
        let mut after = (String::new(), 0);
        while let Some((at, json)) = next_record(&db, &after)? {
            self.go_on()?;
            if let Ok(Some(json)) = masked(&json, self.matcher) {
                db.prepare_cached("UPDATE record SET record = ? WHERE replica = ? AND n = ?")?
                    .execute(params![json, at.0, at.1])?;
            }
            after = at;
        }
        Ok(held)
    }

    /// How many rows of the database at `path` hold one of the texts, in any
    /// table: what [`Sweep::mask`] couldn't take it out of, or what was stored
    /// since. It reads them all again.
    pub fn left(&self, path: &Path) -> Result<usize, Error> {
        let db = open(path)?;
        let holds = |bytes: &[u8]| self.matcher.matches(bytes).next().is_some();
        let mut left = 0;
        // Each of these a read of its own.
        let mut after = i64::MIN;
        while let Some((row, _, held)) = next_value(&db, after, |_, bytes| holds(bytes))? {
            self.go_on()?;
            left += usize::from(held);
            after = row;
        }
        let mut after = (String::new(), 0);
        while let Some((at, json)) = next_record(&db, &after)? {
            self.go_on()?;
            left += usize::from(holds(json.as_bytes()));
            after = at;
        }
        // The others are small.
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
                let held = (0..columns).any(|column| match row.get_ref(column) {
                    Ok(ValueRef::Text(bytes) | ValueRef::Blob(bytes)) => holds(bytes),
                    _ => false,
                });
                left += usize::from(held);
            }
        }
        Ok(left)
    }

    /// Make a limb's store at `path` anew from its rows, as
    /// [`crate::Store::collect`] does now and then. A limb deletes rows without
    /// overwriting them, so space it no longer uses may hold a text. It is
    /// small, so its limb doesn't wait for long.
    pub fn rebuild(&self, path: &Path) -> Result<(), Error> {
        open(path)?.execute_batch("VACUUM")?;
        self.cut(path)
    }

    /// Write the log of the database at `path` back and cut it to nothing, once
    /// nobody reads the database as it was before.
    pub fn cut(&self, path: &Path) -> Result<(), Error> {
        let db = open(path)?;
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

    /// Whether the file at `path` holds one of the texts. It doesn't, if it
    /// isn't there.
    ///
    /// Never of a database: closing any copy of a file lets go of every lock
    /// this process has on it, SQLite's own too, and the next process to close
    /// that database would then delete the log this one still writes to.
    pub fn holds(&self, path: &Path) -> Result<bool, Error> {
        let failed = |e| Error::File(path.to_owned(), e);
        let mut file = match File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(failed(e)),
        };
        // The end of what was read before, where one may have begun.
        let keep = self.matcher.longest().saturating_sub(1);
        let mut bytes = Vec::with_capacity(keep + CHUNK);
        loop {
            self.go_on()?;
            let read = (&mut file).take(CHUNK as u64).read_to_end(&mut bytes);
            if read.map_err(failed)? == 0 {
                return Ok(false);
            }
            if self.matcher.matches(&bytes).next().is_some() {
                return Ok(true);
            }
            bytes.drain(..bytes.len().saturating_sub(keep));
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
