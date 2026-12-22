use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use harness_core::id::{Digest, Digester, ValueId};
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};

use crate::{Error, durable};

/// The file being written, until it is whole and named by its digest.
const WRITING: &str = "writing";

/// How much of a seed is written between syncs. The filesystem makes one
/// file's sync wait for another's unsynced bytes, so this bounds how long a
/// record's commit waits behind a seed's.
const SYNC_EVERY: usize = 8 << 20;

/// Where one build's seeds are written: files beside the database, each
/// named by a row in it ([crate docs](crate#seeds)).
///
/// It holds no connection between seeds, and its transactions carry a row
/// or two, so writing a seed of any size never holds up a record's commit.
#[derive(Clone, Debug)]
pub struct Shelf {
    db: PathBuf,
    dir: PathBuf,
    build: String,
}

impl Shelf {
    pub(crate) fn new(db: &Path, build: &str) -> Shelf {
        let mut dir = OsString::from(db);
        dir.push("-seeds");
        Shelf {
            db: db.to_owned(),
            dir: dir.into(),
            build: build.to_owned(),
        }
    }

    /// Delete what no opening will read: every seed but its build's newest
    /// and the newest of one other build, the one a way back starts, and
    /// every file no row names. A seed kept in the database by a build from
    /// before the files takes as long to delete as it is big, holding up
    /// every commit, so this is for before the brain serves.
    pub fn tidy(&self) -> Result<(), Error> {
        self.retain(None)?;
        self.sweep()
    }

    /// Keep what `write` writes as the seed as of record `n`, in place of
    /// what [`Shelf::tidy`] deletes. Until it returns, the seed before it
    /// stands; if `stop` is set before it is whole, it is given up, and
    /// that is the error.
    pub fn keep(
        &self,
        n: u64,
        stop: &AtomicBool,
        write: impl FnOnce(&mut dyn Write) -> io::Result<()>,
    ) -> Result<(), Error> {
        let writing = self.dir.join(WRITING);
        let id =
            (self.write(&writing, stop, write)).map_err(|e| Error::Seed(writing.clone(), e))?;
        let named = self.dir.join(id.to_string());
        std::fs::rename(&writing, &named)
            .and_then(|()| File::open(&self.dir)?.sync_all())
            .map_err(|e| Error::Seed(named, e))?;
        self.retain(Some((n, id)))?;
        self.sweep()
    }

    /// The seed `id` names, or none if its file is not here.
    pub(crate) fn read(&self, id: ValueId) -> Result<Option<Vec<u8>>, Error> {
        let at = self.dir.join(id.0.to_string());
        match std::fs::read(&at) {
            Ok(bytes) if ValueId::of(&bytes) == id => Ok(Some(bytes)),
            Ok(_) => Err(Error::Mismatched(at)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::Seed(at, e)),
        }
    }

    /// Write a file whole to disk at `at`: its digest.
    fn write(
        &self,
        at: &Path,
        stop: &AtomicBool,
        write: impl FnOnce(&mut dyn Write) -> io::Result<()>,
    ) -> io::Result<Digest> {
        match DirBuilder::new().mode(0o700).create(&self.dir) {
            Ok(()) => {
                let beside = (self.dir.parent()).filter(|p| !p.as_os_str().is_empty());
                File::open(beside.unwrap_or(Path::new(".")))?.sync_all()?;
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        let file = (OpenOptions::new().write(true).create(true).truncate(true))
            .mode(0o600)
            .open(at)?;
        let mut to = BufWriter::with_capacity(
            1 << 20,
            Steady {
                file,
                digest: Digester::default(),
                unsynced: 0,
                stop,
            },
        );
        write(&mut to)?;
        to.flush()?;
        let steady = to.get_ref();
        steady.file.sync_all()?;
        Ok(steady.digest.digest())
    }

    /// In one transaction, name `seed` and delete the rows of the seeds it
    /// replaces. A row holding a seed's bytes is left for [`Shelf::tidy`].
    fn retain(&self, seed: Option<(u64, Digest)>) -> Result<(), Error> {
        let mut db = self.connect()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some((n, id)) = seed {
            tx.execute(
                "INSERT OR REPLACE INTO seed (n, build, digest, state) VALUES (?, ?, ?, x'')",
                params![n, self.build, id.0],
            )?;
        }
        tx.execute(
            "DELETE FROM seed WHERE (length(state) = 0 OR ?2) \
             AND n IS NOT (SELECT max(n) FROM seed WHERE build = ?1) \
             AND n IS NOT (SELECT max(n) FROM seed WHERE build != ?1)",
            params![self.build, seed.is_none()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Delete every file no row names.
    fn sweep(&self) -> Result<(), Error> {
        let failed = |e| Error::Seed(self.dir.clone(), e);
        let files = match std::fs::read_dir(&self.dir) {
            Ok(files) => files,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(failed(e)),
        };
        let db = self.connect()?;
        let named = db
            .prepare("SELECT lower(hex(digest)) FROM seed")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<BTreeSet<String>, _>>()?;
        for file in files {
            let file = file.map_err(failed)?;
            if !(file.file_name().to_str()).is_some_and(|name| named.contains(name)) {
                std::fs::remove_file(file.path()).map_err(|e| Error::Seed(file.path(), e))?;
            }
        }
        Ok(())
    }

    fn connect(&self) -> Result<Connection, Error> {
        let db = Connection::open_with_flags(
            &self.db,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        db.busy_timeout(Duration::from_secs(5))?;
        durable(&db)?;
        Ok(db)
    }
}

/// A file synced every [`SYNC_EVERY`] bytes as it is written, and digested,
/// until `stop` is set.
struct Steady<'a> {
    file: File,
    digest: Digester,
    unsynced: usize,
    stop: &'a AtomicBool,
}

impl Write for Steady<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(io::Error::other("told to stop"));
        }
        let wrote = self.file.write(bytes)?;
        self.digest.write_all(&bytes[..wrote])?;
        self.unsynced += wrote;
        if self.unsynced >= SYNC_EVERY {
            self.file.sync_data()?;
            self.unsynced = 0;
        }
        Ok(wrote)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
