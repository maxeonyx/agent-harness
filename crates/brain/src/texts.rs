//! The text of what was said, kept beside the database in a file of its own,
//! `DB-said`, so that the first search after a launch reads one small file
//! rather than a value at a time all over a large one ([`Index`]).
//!
//! ```sql
//! said(id, text)   -- a value's id, and its text as it was said
//! ```
//!
//! It holds only what a search reads: no login, and nothing a call returned.
//! It is a cache, safe to delete at any moment, since each use opens it
//! afresh: the next launch reads what it lacks from the database again. One
//! that is damaged is deleted, and what was written by other rules of what
//! was said ([`rules`], its `user_version`) is replaced. Of any other failure
//! (a full disk, a file that is locked or can't be written) one line is
//! logged, and what it would have held is read from the database.
//!
//! A thread of its own writes it, so no search waits for that. Two brains
//! may write it as one hands over to the next: SQLite has one writer at a
//! time, and a value's text is the same whoever read it.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Once};
use std::thread;
use std::time::Duration;

use harness_core::id::{Digest, ValueId};
use harness_core::redaction::Mask;
use harness_core::state::State;
use harness_program::history::{self, Index, Kept};
use harness_program::said::rules;
use harness_store::{Error, Store, Sweep};
use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension, TransactionBehavior, params};

/// How long the reading of it all waits for a lock on it.
const READ_WAIT: Duration = Duration::from_secs(1);
/// How long a write does, on a thread nobody waits for.
const WRITE_WAIT: Duration = Duration::from_secs(10);
/// How long texts gather before they are written in one transaction.
const GATHER: Duration = Duration::from_secs(1);

/// The file, for one brain.
pub struct Texts {
    file: Arc<File>,
    /// To the thread that writes.
    add: Sender<Added>,
}

enum Added {
    Text(ValueId, String),
    /// Told once all that was added before is written.
    Flush(Sender<()>),
}

impl Texts {
    /// The one beside the database `db`.
    pub fn beside(db: &Path) -> Texts {
        let file = Arc::new(File::beside(db));
        let (add, added) = mpsc::channel();
        thread::spawn({
            let file = Arc::clone(&file);
            move || {
                crate::yield_this_thread();
                if let Err(why) = file.write(&added) {
                    file.failed("adding to it", why);
                }
            }
        });
        Texts { file, add }
    }
}

impl Kept for Texts {
    fn all(&self, take: &mut dyn FnMut(ValueId, String)) -> bool {
        (self.file.read(take)).unwrap_or_else(|why| {
            self.file.failed("reading it", why);
            false
        })
    }

    fn text(&self, value: ValueId) -> Option<String> {
        self.file.text(value).unwrap_or_else(|why| {
            self.file.failed("reading a text", why);
            None
        })
    }

    fn add(&self, value: ValueId, text: String) {
        // The thread has ended if it could not write: this process keeps no
        // more.
        let _ = self.add.send(Added::Text(value, text));
    }

    fn flush(&self) {
        let (done, written) = mpsc::channel();
        let _ = self.add.send(Added::Flush(done));
        // Or never will be, if the thread has ended.
        let _ = written.recv();
    }
}

/// Have a thread read what a search of `state` would that is not kept yet,
/// while nobody else wants the disk, until the brain shuts down.
pub fn read_ahead(index: &Arc<Index>, db: &Path, state: State) {
    let (index, db) = (Arc::clone(index), db.to_owned());
    thread::spawn(move || {
        crate::yield_this_thread();
        // Not idle yet: a search may wait for this.
        index.load();
        let values = history::searched(&state);
        drop(state);
        match Store::read(&db) {
            Ok(store) => {
                crate::disk_priority(0, crate::IDLE);
                index.read_ahead(values, &|id| store.value(id).ok().flatten());
            }
            Err(why) => errln!("harness-brain: reads nothing ahead for a search: {why}"),
        }
    });
}

/// Take what `sweep` finds out of the file beside `db`: delete each text that
/// holds one, and return whose they were. The next search that wants one
/// reads its value again.
pub fn forget(db: &Path, sweep: &Sweep<Mask>) -> Result<BTreeSet<ValueId>, Error> {
    let file = File::beside(db);
    let mut held = BTreeSet::new();
    let all = file.read(&mut |value, text| {
        if sweep.matcher.matches(text.as_bytes()).next().is_some() {
            held.insert(value);
        }
    })?;
    if !all {
        // Written by other rules, if it is there: nobody reads it.
        file.delete();
        return Ok(held);
    }
    let mut db = file.create()?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for value in &held {
        tx.execute("DELETE FROM said WHERE id = ?", [value.0.0])?;
    }
    tx.commit()?;
    drop(db);
    sweep.clear(&file.at)?;
    Ok(held)
}

struct File {
    at: PathBuf,
    /// Whether a failure has been logged.
    told: Once,
}

impl File {
    fn beside(db: &Path) -> File {
        let mut at = OsString::from(db);
        at.push("-said");
        File {
            at: at.into(),
            told: Once::new(),
        }
    }

    /// Give `take` every text, and return whether there is a file of this
    /// build's rules.
    fn read(&self, take: &mut dyn FnMut(ValueId, String)) -> rusqlite::Result<bool> {
        let Some(db) = self.open(READ_WAIT)? else {
            return Ok(false);
        };
        let mut select = db.prepare("SELECT id, text FROM said")?;
        let mut rows = select.query([])?;
        while let Some(row) = rows.next()? {
            take(ValueId(Digest(row.get(0)?)), row.get(1)?);
        }
        Ok(true)
    }

    fn text(&self, value: ValueId) -> rusqlite::Result<Option<String>> {
        let read = || match self.open(Duration::ZERO)? {
            Some(db) => db
                .query_row("SELECT text FROM said WHERE id = ?", [value.0.0], |row| {
                    row.get(0)
                })
                .optional(),
            None => Ok(None),
        };
        read().or_else(|why| match why.sqlite_error_code() {
            // It is being added to.
            Some(ErrorCode::DatabaseBusy) => Ok(None),
            _ => Err(why),
        })
    }

    /// Write what is `added` for as long as any may be.
    fn write(&self, added: &Receiver<Added>) -> rusqlite::Result<()> {
        while let Ok(first) = added.recv() {
            thread::sleep(GATHER);
            let mut db = self.create()?;
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if version(&tx)? != rules() {
                tx.execute_batch(
                    "DROP TABLE IF EXISTS said;
                     CREATE TABLE said (id BLOB PRIMARY KEY, text TEXT NOT NULL) STRICT;",
                )?;
                tx.pragma_update(None, "user_version", rules())?;
            }
            let mut flushes = Vec::new();
            for added in std::iter::once(first).chain(added.try_iter()) {
                let (value, text) = match added {
                    Added::Text(value, text) => (value, text),
                    Added::Flush(done) => {
                        flushes.push(done);
                        continue;
                    }
                };
                tx.prepare_cached("INSERT OR IGNORE INTO said (id, text) VALUES (?, ?)")?
                    .execute(params![value.0.0, text])?;
            }
            tx.commit()?;
            for done in flushes {
                let _ = done.send(());
            }
        }
        Ok(())
    }

    /// The file, if there is one of this build's rules.
    fn open(&self, wait: Duration) -> rusqlite::Result<Option<Connection>> {
        if !self.at.exists() {
            return Ok(None);
        }
        // To write: what a process that was killed left half written is
        // taken back as it is read.
        let db = Connection::open_with_flags(&self.at, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.busy_timeout(wait)?;
        Ok((version(&db)? == rules()).then_some(db))
    }

    /// The file, made if there is none, for only its owner to read.
    fn create(&self) -> rusqlite::Result<Connection> {
        // What keeps it from being made keeps it from being opened, which
        // says why.
        let _ = (OpenOptions::new().append(true).create(true))
            .mode(0o600)
            .open(&self.at);
        let db = Connection::open_with_flags(&self.at, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.pragma_update(None, "secure_delete", true)?;
        db.busy_timeout(WRITE_WAIT)?;
        Ok(db)
    }

    /// Log the first failure, and delete a file that would only fail again.
    fn failed(&self, doing: &str, why: rusqlite::Error) {
        let at = self.at.display();
        let then = match damaged(&why) && self.delete() {
            true => "it is deleted, and made again",
            false => "it is not used, so the first find of a launch is slow",
        };
        (self.told).call_once(|| errln!("harness-brain: {at}: {doing}: {why}; {then}"));
    }

    fn delete(&self) -> bool {
        // Its journal is of no use to another file.
        ["", "-journal"].iter().all(|suffix| {
            let mut at = OsString::from(&self.at);
            at.push(suffix);
            match std::fs::remove_file(at) {
                Ok(()) => true,
                Err(e) => e.kind() == ErrorKind::NotFound,
            }
        })
    }
}

fn version(db: &Connection) -> rusqlite::Result<i32> {
    db.pragma_query_value(None, "user_version", |row| row.get(0))
}

/// Whether what failed is what the file holds, not the disk or a lock.
fn damaged(why: &rusqlite::Error) -> bool {
    match why {
        rusqlite::Error::SqliteFailure(e, _) => {
            matches!(e.code, ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
        }
        _ => true,
    }
}
