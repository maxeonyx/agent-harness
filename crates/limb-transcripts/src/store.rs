//! The seam every store of transcripts is read through: where its
//! sessions are on this machine, the bytes of one, and what each line of
//! those bytes is. Each store is one [`Store`]; nothing above the seam
//! knows which store it reads, and no store knows of another.
//!
//! A session may have several copies (a live transcript and a mirror of
//! it, one session in two databases). [`Copies::pick`] picks the longest
//! to read, and each other copy whose bytes are not a prefix of it, which
//! may hold words of his the longest does not, to read as well.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Seek, SeekFrom};
use std::os::unix::fs::FileExt;
use std::path::PathBuf;

use harness_core::id::{Digest, Timestamp};
use harness_core::outside::Prefix;
use harness_core::words::Whose;
use serde_json::Value;

/// Words sent to an agent as its user, with where the store recorded
/// them and whose it says they are.
#[derive(Debug, PartialEq)]
pub struct His {
    pub at: Timestamp,
    /// The store's own id for the entry.
    pub entry: String,
    /// The session the entry says it was said in, where that is not the
    /// session it was read from: a copy of a session's history that still
    /// names the session it came from.
    pub session: Option<String>,
    pub cwd: Option<String>,
    pub text: String,
    /// Copied into this session from the one he said it in, as the store
    /// can tell: a place he never typed in.
    pub copy: bool,
    /// Whose the store says they are: his, unless it says otherwise.
    pub whose: Whose,
}

/// Why a line is not Max's words. Counted, never shown with its text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Not {
    /// Not JSON, or not an entry.
    Unparsed,
    /// An entry of another type (`assistant`, `system`, …).
    Type(String),
    /// A sub-agent's conversation: its prompts are an agent's words.
    Sidechain,
    /// From something other than Max: a peer, a hook, a compaction, the
    /// tool itself, a program that started the session.
    Origin(String),
    /// His, holding no text of his: only an injected block, an image or a
    /// file.
    NoText,
    /// His, with no readable time.
    Time,
}

impl Not {
    /// Whether it is something of his the importer could not take, or a
    /// line it could not read at all: what it owes an account of, beside
    /// what is plainly not his.
    pub fn lost(&self) -> bool {
        matches!(self, Not::Unparsed | Not::NoText | Not::Time)
    }
}

impl std::fmt::Display for Not {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Not::Unparsed => f.write_str("not an entry"),
            Not::Type(kind) => write!(f, "a `{kind}` entry"),
            Not::Sidechain => f.write_str("a sidechain"),
            Not::Origin(kind) => write!(f, "from `{kind}`"),
            Not::NoText => f.write_str("his, with no text"),
            Not::Time => f.write_str("his, with an unreadable time"),
        }
    }
}

/// A store of transcripts on this machine.
pub trait Store: Send {
    /// What its source and its performer are named after: `claude-code`.
    fn tool(&self) -> &'static str;
    /// Which rules it reads lines by: bumped whenever what it makes of the
    /// same lines, or files, changes.
    fn rules(&self) -> u32;
    /// Each session's copies, by the session's id, and each place it could
    /// not look in, with why.
    fn sessions(&mut self) -> (BTreeMap<String, Vec<Copy>>, Vec<String>);
    /// A copy's bytes: the session's lines, each ending in a newline but
    /// perhaps the last, which is still being written.
    fn open(&mut self, session: &str, copy: &Copy) -> io::Result<Body>;
    /// When a copy of a session began, from its first lines, where its
    /// lines do not say it themselves: what [`Store::line`] is given.
    fn begun(&self, _head: &mut dyn BufRead) -> Option<Timestamp> {
        None
    }
    /// What one complete line is, in a copy that began at `begun`.
    fn line(&self, line: &[u8], begun: Option<Timestamp>) -> Result<His, Not>;
    /// The store's own id for the entry on a line, if the line says one:
    /// how a line it could not take is named beside its offset.
    fn entry(&self, line: &[u8]) -> Option<String>;
    /// What it knows of its files that is dear to read again, each part of
    /// it naming the state of the file it was read from: a cache, which its
    /// next instance is given back ([`Store::recall`]), if by the same
    /// rules.
    fn keep(&self) -> serde_json::Result<Value> {
        Ok(Value::Null)
    }
    /// Go on from what an instance before kept.
    fn recall(&mut self, _kept: Value) -> serde_json::Result<()> {
        Ok(())
    }
}

/// The string `key` of a line that is a JSON object.
pub fn field(line: &[u8], key: &str) -> Option<String> {
    let object: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(line).ok()?;
    Some(object.get(key)?.as_str()?.to_owned())
}

/// One copy of a session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copy {
    /// Where it is: its file, or the database holding it.
    pub path: PathBuf,
    /// Changes whenever its bytes may have. Two copies with one mark hold
    /// the same bytes.
    pub mark: Digest,
}

/// A copy's bytes: a file, or lines rendered from a database.
pub enum Body {
    File(File),
    Bytes(Vec<u8>),
}

/// How much before a watermark its digest covers.
const WINDOW: u64 = 64 * 1024;

impl Body {
    pub fn size(&self) -> io::Result<u64> {
        match self {
            Body::File(file) => Ok(file.metadata()?.len()),
            Body::Bytes(bytes) => Ok(bytes.len() as u64),
        }
    }

    /// Its bytes from `from` on.
    pub fn from(&self, from: u64) -> io::Result<Box<dyn BufRead + '_>> {
        match self {
            Body::File(file) => {
                let mut lines = BufReader::new(file);
                lines.seek(SeekFrom::Start(from))?;
                Ok(Box::new(lines))
            }
            Body::Bytes(bytes) => Ok(Box::new(bytes.get(from as usize..).unwrap_or_default())),
        }
    }

    fn read_at(&self, buf: &mut [u8], at: u64) -> io::Result<()> {
        match self {
            Body::File(file) => file.read_exact_at(buf, at),
            Body::Bytes(bytes) => {
                let part = (bytes.get(at as usize..at as usize + buf.len()))
                    .ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))?;
                buf.copy_from_slice(part);
                Ok(())
            }
        }
    }

    /// The digest of the (up to) 64 KiB before `len`.
    pub fn window(&self, len: u64) -> io::Result<Digest> {
        let from = len.saturating_sub(WINDOW);
        let mut bytes = vec![0; (len - from) as usize];
        self.read_at(&mut bytes, from)?;
        Ok(Digest::of(&bytes))
    }

    /// The watermark of its first `len` bytes.
    pub fn prefix(&self, len: u64) -> io::Result<Prefix> {
        Ok(Prefix {
            len,
            last: self.window(len)?,
        })
    }

    /// Whether its first `len` bytes are `other`'s first `len` bytes.
    fn same(&self, other: &Body, len: u64) -> io::Result<bool> {
        const CHUNK: u64 = 1 << 20;
        let (mut a, mut b) = (Vec::new(), Vec::new());
        let mut at = 0;
        while at < len {
            let n = CHUNK.min(len - at) as usize;
            a.resize(n, 0);
            b.resize(n, 0);
            self.read_at(&mut a, at)?;
            other.read_at(&mut b, at)?;
            if a != b {
                return Ok(false);
            }
            at += n as u64;
        }
        Ok(true)
    }
}

/// Which copy of each session is read, as of the copies' marks.
#[derive(Default)]
pub struct Copies {
    picked: BTreeMap<String, Picked>,
}

#[derive(Clone, Default)]
struct Picked {
    marks: Vec<Digest>,
    read: usize,
    diverged: Vec<usize>,
    /// Each of the session's copies found to be a prefix of the copy read,
    /// by its mark: its watermark in the copy read, checked again by its
    /// window alone. Only copies still found are kept.
    prefixes: BTreeMap<Digest, Prefix>,
}

impl Copies {
    /// The copy of `session` to read: the longest, the first of equals;
    /// and each other copy whose bytes are not a prefix of it.
    pub fn pick(
        &mut self,
        store: &mut dyn Store,
        session: &str,
        mut copies: Vec<Copy>,
    ) -> io::Result<(Copy, Vec<Copy>)> {
        let mut seen = Vec::new();
        copies.retain(|c| {
            let new = !seen.contains(&c.mark);
            seen.push(c.mark);
            new
        });
        let marks: Vec<Digest> = copies.iter().map(|c| c.mark).collect();
        let picked = match self.picked.remove(session) {
            Some(picked) if picked.marks == marks => picked,
            was => compare(store, session, &copies, marks, was.unwrap_or_default())?,
        };
        self.picked.insert(session.to_owned(), picked.clone());
        let read = (copies.get(picked.read).cloned())
            .ok_or_else(|| io::Error::other(format!("{session}: no copy")))?;
        let diverged = (picked.diverged.iter())
            .filter_map(|i| copies.get(*i).cloned())
            .collect();
        Ok((read, diverged))
    }
}

/// Which of `session`'s copies to read, and which are not a prefix of it,
/// knowing what `was` picked before.
fn compare(
    store: &mut dyn Store,
    session: &str,
    copies: &[Copy],
    marks: Vec<Digest>,
    was: Picked,
) -> io::Result<Picked> {
    let mut prefixes = was.prefixes;
    prefixes.retain(|mark, _| marks.contains(mark));
    if copies.len() < 2 {
        return Ok(Picked {
            marks,
            prefixes,
            ..Picked::default()
        });
    }
    let mut bodies = Vec::new();
    for copy in copies {
        let body = store.open(session, copy)?;
        let len = body.size()?;
        bodies.push((body, len));
    }
    let mut read = 0;
    for (i, (_, len)) in bodies.iter().enumerate() {
        if *len > bodies[read].1 {
            read = i;
        }
    }
    let (longest, most) = &bodies[read];
    let mut diverged = Vec::new();
    for (i, (body, len)) in bodies.iter().enumerate() {
        if i == read {
            continue;
        }
        let known = (prefixes.get(&copies[i].mark))
            .filter(|p| p.len <= *most)
            .map(|p| longest.window(p.len).map(|w| w == p.last))
            .transpose()?
            == Some(true);
        if known {
            continue;
        }
        if longest.same(body, *len)? {
            prefixes.insert(copies[i].mark, longest.prefix(*len)?);
        } else {
            diverged.push(i);
        }
    }
    Ok(Picked {
        marks,
        read,
        diverged,
        prefixes,
    })
}
