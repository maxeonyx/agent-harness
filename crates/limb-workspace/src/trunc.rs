//! Head + tail + grep truncation, after Max's `trunc`
//! (github.com/maxeonyx/trunc), with the whole output kept beside it.
//!
//! Output is fed in as it arrives and memory stays bounded however much
//! arrives. Up to [`WHOLE`] is shown whole. Of more, the view keeps the
//! first lines, the last lines, and the first and last lines matching an
//! optional pattern with a few lines of context around each; a pattern only
//! adds lines, it never hides them. Each gap is
//! marked with the line numbers it hides and how many of them match. Lines
//! are cut only to fit the view in [`BUDGET`], the longest first, each to
//! its two ends or, when it matches, to the part around its match.
//!
//! Whatever the view leaves out stays in [`Truncated::whole`], so the
//! caller can keep it where the agent can `read` or search it: nothing is
//! lost, only one call away.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::os::fd::{FromRawFd, OwnedFd};

use harness_core::value::Bytes;
use regex::Regex;
use serde::{Deserialize, Serialize};

/// The most output shown whole. What an agent sees stays in its context for
/// every later request, so this is where going back for what a cut hid costs
/// more than showing it. The tools' words state it.
const WHOLE: usize = 32 * 1024;
/// Lines kept from the start.
const FIRST: usize = 30;
/// Lines kept from the end.
const LAST: usize = 30;
/// Matching lines kept, with their context, from each end of the middle.
const MATCHES: usize = 3;
/// Lines of context before and after each kept match.
const CONTEXT: usize = 3;
/// Characters the kept lines of a cut output may have between them: about
/// 4k tokens.
const BUDGET: usize = 16 * 1024;
/// Characters no line is cut below, however many share the budget.
const NARROWEST: usize = 120;
/// Bytes of one line held; the rest of a longer line is only counted, so
/// a single endless line cannot grow without bound.
const PIECE: usize = 64 * 1024;

/// The view of an output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Truncated {
    pub text: String,
    /// The whole output, when the view left any of it out.
    pub whole: Option<Vec<u8>>,
}

/// Truncates one output as it arrives. What it holds is bounded, and
/// carried whole onto another build ([`Truncator::carry`]), all but its
/// pattern, which is rebuilt from the call's input.
#[derive(Clone, Serialize, Deserialize)]
pub struct Truncator {
    /// Picks the lines worth seeing from the middle, and where a cut line
    /// keeps its part around.
    #[serde(skip)]
    select: Option<Regex>,
    partial: Vec<u8>,
    /// Bytes of the current line past [`PIECE`].
    overflow: usize,
    /// Bytes fed in all, and whether any was NUL: output that is binary
    /// is not shown, only kept.
    bytes: usize,
    binary: bool,
    lines: usize,
    matches: usize,
    head: Vec<Kept>,
    tail: VecDeque<Kept>,
    /// The last `CONTEXT` lines, the leading context of a match.
    recent: VecDeque<Kept>,
    /// The first matches of the middle, with context.
    early: Vec<Kept>,
    early_matches: usize,
    /// The last matches of the middle, each with context.
    late: VecDeque<Vec<Kept>>,
    /// Lines of trailing context still owed to the latest match.
    after: usize,
    whole: Whole,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Kept {
    line: usize,
    text: String,
    /// Bytes of the line past what `text` holds.
    overflow: usize,
    is_match: bool,
    /// Matches on earlier lines, so a gap can say how many it hides.
    matches_before: usize,
}

impl Truncator {
    /// A view of a command's output: `pattern` picks lines from the middle.
    pub fn new(pattern: Option<Regex>) -> Truncator {
        Truncator {
            select: pattern,
            partial: Vec::new(),
            overflow: 0,
            bytes: 0,
            binary: false,
            lines: 0,
            matches: 0,
            head: Vec::new(),
            tail: VecDeque::new(),
            recent: VecDeque::new(),
            early: Vec::new(),
            early_matches: 0,
            late: VecDeque::new(),
            after: 0,
            whole: Whole::default(),
        }
    }

    /// What it holds, to carry onto another build: its view, and the whole
    /// output's bytes in a file of memory, since tens of megabytes of them
    /// as JSON would take the new build longer than it has to check them.
    pub fn carry(&self) -> Result<(String, OwnedFd), String> {
        let state = serde_json::to_string(self).map_err(|e| format!("its output's view: {e}"))?;
        let whole = (self.whole.carry()).map_err(|e| format!("the whole of its output: {e}"))?;
        Ok((state, whole))
    }

    /// A view of a command's output carried from another build
    /// ([`Truncator::carry`]), going on from where it was: `pattern`, the
    /// one it was made with, picks lines from the middle. Without `whole`,
    /// it reads only the view, or all that a build which carried no file
    /// of the whole output put in it.
    pub fn carried(
        state: &str,
        whole: Option<OwnedFd>,
        pattern: Option<Regex>,
    ) -> Result<Truncator, String> {
        let mut truncator: Truncator =
            serde_json::from_str(state).map_err(|e| format!("its output's view: {e}"))?;
        truncator.select = pattern;
        if let Some(whole) = whole {
            (truncator.whole.take(whole)).map_err(|e| format!("the whole of its output: {e}"))?;
        }
        Ok(truncator)
    }

    /// Feed bytes as they arrive. Invalid UTF-8 is replaced, not refused.
    pub fn feed(&mut self, mut bytes: &[u8]) {
        self.whole.feed(bytes);
        self.bytes += bytes.len();
        self.binary |= bytes.contains(&0);
        while let Some(at) = bytes.iter().position(|&b| b == b'\n') {
            self.hold(&bytes[..at]);
            self.end_line();
            bytes = &bytes[at + 1..];
        }
        self.hold(bytes);
    }

    fn hold(&mut self, bytes: &[u8]) {
        let room = PIECE.saturating_sub(self.partial.len()).min(bytes.len());
        self.partial.extend_from_slice(&bytes[..room]);
        self.overflow += bytes.len() - room;
    }

    fn end_line(&mut self) {
        let text = String::from_utf8_lossy(&self.partial).into_owned();
        self.partial.clear();
        self.lines += 1;
        let is_match = self.select.as_ref().is_some_and(|p| p.is_match(&text));
        let kept = Kept {
            line: self.lines,
            text,
            overflow: std::mem::take(&mut self.overflow),
            is_match,
            matches_before: self.matches,
        };
        if is_match {
            self.matches += 1;
        }
        if self.lines <= FIRST {
            self.head.push(kept);
            return;
        }
        self.tail.push_back(kept.clone());
        if self.tail.len() > LAST {
            self.tail.pop_front();
        }
        if self.after > 0 {
            self.after -= 1;
            match self.late.back_mut() {
                Some(group) => group.push(kept.clone()),
                None => self.early.push(kept.clone()),
            }
        }
        if is_match {
            let group: Vec<Kept> = self.recent.iter().cloned().chain([kept.clone()]).collect();
            if self.early_matches < MATCHES {
                self.early_matches += 1;
                self.early.extend(group);
            } else {
                self.late.push_back(group);
                if self.late.len() > MATCHES {
                    self.late.pop_front();
                }
            }
            self.after = CONTEXT;
        }
        self.recent.push_back(kept);
        if self.recent.len() > CONTEXT {
            self.recent.pop_front();
        }
    }

    /// The view of everything fed.
    pub fn finish(mut self) -> Truncated {
        if !self.partial.is_empty() || self.overflow > 0 {
            self.end_line();
        }
        let total = self.lines;
        if self.binary {
            return Truncated {
                text: format!("[{} bytes of binary output, not shown]\n", self.bytes),
                whole: Some(self.whole.finish()),
            };
        }
        if self.bytes <= WHOLE {
            let mut text = String::from_utf8_lossy(&self.whole.finish()).into_owned();
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            return Truncated { text, whole: None };
        }
        let in_body = |k: &Kept| k.line > FIRST && k.line + LAST <= total;
        let mut kept: Vec<Kept> = self
            .head
            .into_iter()
            .chain(
                self.early
                    .into_iter()
                    .chain(self.late.into_iter().flatten())
                    .filter(in_body),
            )
            .chain(self.tail)
            .collect();
        kept.sort_by_key(|k| k.line);
        kept.dedup_by_key(|k| k.line);

        let width = width(kept.iter().map(|k| k.text.chars().count()).collect());
        let mut text = String::new();
        let mut cut = false;
        let mut previous: Option<&Kept> = None;
        for k in &kept {
            let (line, matches) =
                previous.map_or((0, 0), |p| (p.line, p.matches_before + p.is_match as usize));
            if k.line > line + 1 {
                cut = true;
                let matching = self.select.is_some().then_some(k.matches_before - matches);
                text.push_str(&gap(line + 1, k.line - 1, matching));
            }
            let shown = shorten(&k.text, width, self.select.as_ref(), k.overflow);
            cut |= shown.len() != k.text.len();
            text.push_str(&shown);
            text.push('\n');
            previous = Some(k);
        }
        Truncated {
            text,
            whole: cut.then(|| self.whole.finish()),
        }
    }
}

/// The widest a line may be so that lines of `lengths` fit in [`BUDGET`],
/// cutting the longest first; `usize::MAX` when they fit as they are.
fn width(mut lengths: Vec<usize>) -> usize {
    lengths.sort_unstable();
    let mut left = BUDGET;
    for (i, &length) in lengths.iter().enumerate() {
        let share = left / (lengths.len() - i);
        if length > share {
            return share.max(NARROWEST);
        }
        left -= length;
    }
    usize::MAX
}

/// `line` in at most about `width` characters: around the first match of
/// `focus` if it has one, otherwise its two ends. `overflow` bytes of it
/// past `line` were not held, and are marked at its end.
fn shorten(line: &str, width: usize, focus: Option<&Regex>, overflow: usize) -> String {
    let count = line.chars().count();
    let more = match overflow {
        0 => String::new(),
        n => format!(" and {n} bytes"),
    };
    if count <= width {
        return match overflow {
            0 => line.into(),
            n => format!("{line}[... {n} bytes ...]"),
        };
    }
    let chars: Vec<char> = line.chars().collect();
    let take = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    let hidden = |n: usize| format!("[... {n} chars ...]");
    let last = |n: usize| format!("[... {n} chars{more} ...]");
    match focus.and_then(|f| f.find(line)) {
        Some(m) => {
            let at = line[..m.start()].chars().count();
            let start = at.saturating_sub(width / 4).min(count - width);
            let end = start + width;
            let mut out = String::new();
            if start > 0 {
                out.push_str(&hidden(start));
            }
            out.push_str(&take(start, end));
            if end < count || overflow > 0 {
                out.push_str(&last(count - end));
            }
            out
        }
        None => {
            let half = width / 2;
            let tail = match overflow {
                0 => String::new(),
                n => format!("[... {n} bytes ...]"),
            };
            format!(
                "{}{}{}{tail}",
                take(0, half),
                hidden(count - 2 * half),
                take(count - half, count)
            )
        }
    }
}

/// The marker of hidden lines `from` to `to`, saying how many match when
/// lines were picked by a pattern.
fn gap(from: usize, to: usize, matching: Option<usize>) -> String {
    let lines = match from == to {
        true => format!("line {from}"),
        false => format!("lines {from}-{to}"),
    };
    match matching {
        None => format!("[... {lines} hidden ...]\n"),
        Some(0) => format!("[... {lines} hidden, none matching ...]\n"),
        Some(n) => format!("[... {lines} hidden, {n} matching ...]\n"),
    }
}

/// The whole output, cut to fit [`Bytes::LIMIT`]: its head and its tail,
/// and how much was left out between them. Holds at most the limit, however
/// much arrives.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Whole {
    #[serde(default, skip_serializing)]
    head: Vec<u8>,
    #[serde(default, skip_serializing)]
    tail: VecDeque<u8>,
    omitted: u64,
}

/// Each of the head and the tail, leaving room for the marker between.
const HALF: usize = Bytes::LIMIT / 2 - 64;

impl Whole {
    /// Its head and its tail in a file of memory.
    fn carry(&self) -> io::Result<OwnedFd> {
        // SAFETY: memfd_create with a terminated name only makes a descriptor.
        let fd = unsafe { libc::memfd_create(c"output".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a new descriptor nothing else owns.
        let mut file = File::from(unsafe { OwnedFd::from_raw_fd(fd) });
        file.write_all(&self.head)?;
        let (older, newer) = self.tail.as_slices();
        file.write_all(older)?;
        file.write_all(newer)?;
        Ok(file.into())
    }

    /// Take back what [`Whole::carry`] wrote.
    fn take(&mut self, fd: OwnedFd) -> io::Result<()> {
        let mut file = File::from(fd);
        file.rewind()?;
        self.head.clear();
        file.read_to_end(&mut self.head)?;
        self.tail = self.head.split_off(self.head.len().min(HALF)).into();
        Ok(())
    }

    fn feed(&mut self, mut bytes: &[u8]) {
        let room = HALF - self.head.len();
        let n = room.min(bytes.len());
        self.head.extend_from_slice(&bytes[..n]);
        bytes = &bytes[n..];
        self.tail.extend(bytes);
        let over = self.tail.len().saturating_sub(HALF);
        self.tail.drain(..over);
        self.omitted += over as u64;
    }

    fn finish(self) -> Vec<u8> {
        let mut out = self.head;
        if self.omitted > 0 {
            out.extend_from_slice(left_out(self.omitted).as_bytes());
        }
        out.extend(self.tail);
        out
    }
}

fn left_out(bytes: u64) -> String {
    format!("\n[... {bytes} bytes left out ...]\n")
}

/// The most of an output its record holds. Nobody reads as much, and
/// everyone waits while the brain takes in a record in proportion to it.
const RECORDED: usize = 4 << 20;

/// What a record holds of a `whole` output: all of it, or of more than
/// [`RECORDED`] its two ends.
pub fn recorded(mut whole: Vec<u8>) -> Vec<u8> {
    let over = whole.len().saturating_sub(RECORDED);
    if over > 0 {
        let cut = RECORDED / 2..RECORDED / 2 + over;
        whole.splice(cut, left_out(over as u64).into_bytes());
    }
    whole
}
