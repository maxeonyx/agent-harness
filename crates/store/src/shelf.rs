use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use harness_core::id::{Digest, Digester, ValueId};

use crate::Error;

/// How much of a seed is written between syncs. The filesystem makes one
/// file's sync wait for another's unsynced bytes, so this bounds how long a
/// record's commit waits behind a seed's.
const SYNC_EVERY: usize = 8 << 20;

/// The files of seeds beside a database ([crate docs](crate#seeds)), for a
/// thread of their own.
///
/// It has no connection to the database, so nothing it does, however slow
/// or stuck, can hold the lock a record's commit takes: [`crate::Store::name`]
/// makes a file it wrote a seed.
#[derive(Clone, Debug)]
pub struct Shelf {
    dir: PathBuf,
}

/// A seed's file, whole on disk, that no row names yet.
#[derive(Debug)]
pub struct Written {
    /// The record it is the state as of.
    pub n: u64,
    pub(crate) id: ValueId,
}

impl Shelf {
    pub(crate) fn new(db: &Path) -> Shelf {
        let mut dir = OsString::from(db);
        dir.push("-seeds");
        Shelf { dir: dir.into() }
    }

    /// Write what `write` writes, the state as of record `n`, whole to disk.
    /// If `stop` is set before it is, or it fails, nothing of it is left.
    pub fn write(
        &self,
        n: u64,
        stop: &AtomicBool,
        write: impl FnOnce(&mut dyn Write) -> io::Result<()>,
    ) -> Result<Written, Error> {
        // Named by the process, so one handing over with a write stuck does
        // not share a file with the next.
        let writing = self.dir.join(format!("writing-{}", std::process::id()));
        let written = self.write_as(&writing, stop, write);
        if written.is_err() {
            // The failure that matters is the write's; what this one leaves
            // the next sweep deletes.
            let _ = std::fs::remove_file(&writing);
        }
        written
            .map(|digest| Written {
                n,
                id: ValueId(digest),
            })
            .map_err(|e| Error::Seed(writing, e))
    }

    /// Delete every file here but those of the seeds `named`, until `stop`
    /// is set.
    pub fn sweep(&self, named: &BTreeSet<ValueId>, stop: &AtomicBool) -> Result<(), Error> {
        let failed = |e| Error::Seed(self.dir.clone(), e);
        let files = match std::fs::read_dir(&self.dir) {
            Ok(files) => files,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(failed(e)),
        };
        let named: BTreeSet<String> = named.iter().map(|id| id.0.to_string()).collect();
        for file in files {
            let file = file.map_err(failed)?;
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            if !(file.file_name().to_str()).is_some_and(|name| named.contains(name)) {
                std::fs::remove_file(file.path()).map_err(|e| Error::Seed(file.path(), e))?;
            }
        }
        Ok(())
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

    /// The seed `id` names, whole on disk on the shelf `from`, here too: one
    /// file with two names, so none of it is copied.
    pub(crate) fn link(&self, from: &Shelf, id: ValueId) -> Result<(), Error> {
        let name = id.0.to_string();
        let here = self.dir.join(&name);
        self.make()
            .and_then(|()| match std::fs::hard_link(from.dir.join(&name), &here) {
                Err(e) if e.kind() != ErrorKind::AlreadyExists => Err(e),
                _ => File::open(&self.dir)?.sync_all(),
            })
            .map_err(|e| Error::Seed(here, e))
    }

    /// Make the directory, whole on disk, unless it is there.
    fn make(&self) -> io::Result<()> {
        match DirBuilder::new().mode(0o700).create(&self.dir) {
            Ok(()) => {
                let beside = (self.dir.parent()).filter(|p| !p.as_os_str().is_empty());
                File::open(beside.unwrap_or(Path::new(".")))?.sync_all()
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// Write a file whole to disk, at `writing` until it is, and then by
    /// its digest: that.
    fn write_as(
        &self,
        writing: &Path,
        stop: &AtomicBool,
        write: impl FnOnce(&mut dyn Write) -> io::Result<()>,
    ) -> io::Result<Digest> {
        self.make()?;
        let file = (OpenOptions::new().write(true).create(true).truncate(true))
            .mode(0o600)
            .open(writing)?;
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
        stopped(stop)?;
        let digest = steady.digest.digest();
        std::fs::rename(writing, self.dir.join(digest.to_string()))?;
        File::open(&self.dir)?.sync_all()?;
        Ok(digest)
    }
}

/// An error once `stop` is set.
fn stopped(stop: &AtomicBool) -> io::Result<()> {
    match stop.load(Ordering::Relaxed) {
        true => Err(io::Error::other("told to stop")),
        false => Ok(()),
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
        stopped(self.stop)?;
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
