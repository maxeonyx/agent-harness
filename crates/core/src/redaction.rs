//! Taking something out of the harness's history for good.
//!
//! A secret gets into the record (a token pasted into a chat, a command that
//! printed one, a file an agent read) and from there into every value made
//! from it: the output, the message that carried it to the model, the reply
//! that repeats it, a sub-agent's mandate. A redaction takes the secret's own
//! text out of all of them and leaves everything around it. Where it was, a
//! [`Mask`] says that something was taken out, when, by which call and what.
//!
//! **A value keeps its name.** A [`ValueId`](crate::id::ValueId) is the digest
//! of the bytes a value first had. Context entries, records and other
//! machines name it by that, so a masked value keeps it and nothing that
//! names one changes: the chat opens, resumes and compacts as before.
//! [`Bytes::held`](crate::value::Bytes::held) is the one place that says
//! which bytes may stand under a name that isn't their digest: ones that hold
//! a mask.
//!
//! ```mermaid
//! ---
//! title: "A redaction: from being stated to nothing holding the text"
//! ---
//! flowchart LR
//!   look["redact, pointing at it:<br/>says what it would take out"] -->|"redact, with the label that gave"| Made
//!   Made["RedactionEvent::Made<br/>the door is shut: every batch said or included<br/>from here on is masked before it is folded"] --> sweep["The sweep: every stored value and record, the log,<br/>the search file, the seeds, each limb's store"]
//!   sweep --> Swept["RedactionEvent::Swept<br/>every row and file was read again after, and the call says what still holds it"]
//!   Swept -.->|"It was the wrong text:<br/>redact with lift"| Lifted["RedactionEvent::Lifted<br/>the door is open; what was masked stays masked"]
//! ```
//!
//! The door ([`crate::fact::Batch::redact`]) shuts before the sweep starts,
//! so nothing gets past it, and the sweep can be run again from the start at
//! any time: a launch runs it for each redaction not yet swept
//! ([`crate::state::State::unswept`]).
//!
//! **What a redaction doesn't say.** It is a record like any other, so it
//! holds no secret: each text is a [`Print`] of it. The names of the masked
//! values, and the prints, are digests, so somebody with the database could
//! still confirm a guess at a guessable password. A token can't be guessed.
//! Either still has to be changed where it works, since the provider was sent
//! it.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::id::{CallId, Digest};

/// What happens to one redaction, which goes by the `redact` call that made
/// it. Stated by the brain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RedactionEvent {
    /// These texts are out of the record from here on. Nothing is stored that
    /// holds one, whoever says it again.
    Made(Redaction),
    /// The sweep has ended: no value or record that could lose one holds one,
    /// nor does a file made from them.
    Swept,
    /// It was the wrong text, and may be said and stored again. What was
    /// masked stays masked: the text is gone.
    Lifted { by: CallId },
}

/// What was taken out, and what stands in its place.
///
/// **Concept.** The one way anything leaves the record. Everything else in
/// the harness only adds.
///
/// **Vision.** "Scan for secrets, but don't bother me, just redact them and
/// move on" (14 Dec), with the record of what happened kept whole around it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Redaction {
    /// The secret, in the pieces it is looked for by ([`Print::of`]).
    pub texts: Vec<Print>,
    pub mask: Mask,
}

impl Redaction {
    /// Finds its texts, each with the mask to put there.
    pub fn matcher(&self) -> Matcher<&Mask> {
        Matcher::new(self.texts.iter().map(|text| (*text, &self.mask)))
    }
}

/// A redaction in force, as the state holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Redacted {
    pub redaction: Redaction,
    /// Whether its sweep has ended ([`RedactionEvent::Swept`]). Until then
    /// each launch runs it again, from the start.
    pub swept: bool,
}

/// How a text is recognised without being kept: its length and its digest,
/// and a hash of its first [`Print::SHORTEST`] bytes, which rules out nearly
/// every place in a value before anything is digested.
///
/// Such a text is a run of printable ASCII with no `"` and no `\`, so it
/// reads the same inside JSON, inside JSON in JSON, and outside it, and
/// taking it out leaves the JSON around it whole. Nor is it only the
/// characters of a number, which could stand bare in JSON.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Print {
    len: u32,
    first: u16,
    digest: Digest,
}

impl Print {
    /// The shortest text that can be taken out. A shorter one, such as a
    /// PIN, is taken out with the words around it.
    pub const SHORTEST: usize = 8;

    /// The prints of `secret`: one for each run of it that can be a print's
    /// text, so a private key is one a line, but for its first and last, which
    /// every key has. Also how many characters are in runs that can't be, and
    /// would stay where they are.
    pub fn of(secret: &str) -> (Vec<Print>, usize) {
        let mut left = 0;
        let mut texts = Vec::new();
        let runs = secret.split(|c: char| !(c.is_ascii() && plain(c as u8)));
        for run in runs.map(str::trim).filter(|run| !frame(run)) {
            let word = run.as_bytes().first_chunk();
            let Some(word) = word.filter(|_| whole(run.as_bytes())) else {
                left += run.len();
                continue;
            };
            let print = Print {
                len: run.len() as u32,
                first: first(word),
                digest: Digest::of(run.as_bytes()),
            };
            if !texts.contains(&print) {
                texts.push(print);
            }
        }
        (texts, left)
    }

    /// The length of its text, in bytes and characters.
    pub fn length(&self) -> usize {
        self.len as usize
    }

    /// Whether `bytes` start with its text. A digest that was given ([`named`])
    /// may be of bytes that can't be a print's text, which are never found.
    fn starts(&self, bytes: &[u8]) -> bool {
        (bytes.get(..self.length()))
            .is_some_and(|text| Digest::of(text) == self.digest && whole(text))
    }
}

/// Whether `byte` is a character that ends nothing in JSON.
fn plain(byte: u8) -> bool {
    matches!(byte, b' '..=b'~') && byte != b'"' && byte != b'\\'
}

/// Whether `line` begins or ends a key or a certificate:
/// `-----BEGIN PRIVATE KEY-----`.
fn frame(line: &str) -> bool {
    line.starts_with("-----") && line.ends_with("-----")
}

/// Whether `text`, taken out, leaves whole what is around it: it is
/// [`plain`], and not only the characters of a number.
fn whole(text: &[u8]) -> bool {
    let number = |b: &u8| b.is_ascii_digit() || b"+-.eE".contains(b);
    text.iter().all(|b| plain(*b)) && !text.iter().all(number)
}

/// What `secret-name` prints for a secret it was given on its standard input,
/// and `redact` takes: `secret:` and its prints. It says no more of the
/// secret than the record of its redaction does.
pub fn name(texts: &[Print]) -> String {
    let texts: Vec<String> = (texts.iter())
        .map(|t| format!("{}.{:04x}.{}", t.len, t.first, t.digest))
        .collect();
    format!("{SECRET}{}", texts.join("+"))
}

/// The prints in `name`, if it is one ([`name`]).
pub fn named(name: &str) -> Option<Vec<Print>> {
    (name.trim().strip_prefix(SECRET)?.split('+'))
        .map(|text| {
            let mut parts = text.split('.');
            let print = Print {
                len: parts.next()?.parse().ok()?,
                first: u16::from_str_radix(parts.next()?, 16).ok()?,
                digest: parts.next()?.parse().ok()?,
            };
            (parts.next().is_none() && print.length() >= Print::SHORTEST).then_some(print)
        })
        .collect()
}

/// What the name of a secret begins with.
pub const SECRET: &str = "secret:";

/// A hash of the first [`Print::SHORTEST`] bytes of a text.
fn first(text: &[u8; Print::SHORTEST]) -> u16 {
    (u64::from_le_bytes(*text).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 48) as u16
}

/// What stands where a text was: `[redacted 26 Dec 2026, call:49b15b:
/// the phone’s Cloudflare token]`. The call is the redaction itself, which an
/// agent can `read`. The chat that made it isn't named: a name may be the
/// chat's first words, which may hold another secret, and a mask goes
/// wherever this one was.
///
/// It is plain text, so Max's page, an agent's context, a search and a
/// program all show it with no code of their own. It is made only of
/// characters that end nothing in JSON, JavaScript, HTML or a quoted shell
/// word, since it stands wherever the secret did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mask(String);

impl Mask {
    const BEGINS: &str = "[redacted ";

    /// The mask of a redaction made on `day`, in `call`, of `what`.
    pub fn new(day: &str, call: CallId, what: &str) -> Mask {
        let safe = |text: &str, most: usize| -> String {
            let plain: String = (text.chars())
                .map(|c| match c {
                    '\'' | '"' | '`' => '’',
                    '[' => '(',
                    ']' => ')',
                    c if c.is_alphanumeric() || ".,:;-_/+()#%=?!’".contains(c) => c,
                    _ => ' ',
                })
                .collect();
            let words: Vec<&str> = plain.split_whitespace().collect();
            words.join(" ").chars().take(most).collect()
        };
        Mask(format!(
            "{}{day}, {}: {}]",
            Mask::BEGINS,
            call.label(),
            safe(what, 120),
        ))
    }

    /// Whether `bytes` hold any redaction's mask.
    pub fn marks(bytes: &[u8]) -> bool {
        (bytes.windows(Mask::BEGINS.len()).enumerate())
            .filter(|(_, at)| *at == Mask::BEGINS.as_bytes())
            .any(|(at, _)| {
                let mask = bytes[at..].iter().take(800).take_while(|b| **b != b']');
                let mask: Vec<u8> = mask.copied().collect();
                mask.windows(7).any(|at| at == b", call:")
            })
    }

    /// Whether `bytes` hold this one.
    pub fn is_in(&self, bytes: &[u8]) -> bool {
        bytes
            .windows(self.0.len())
            .any(|at| at == self.0.as_bytes())
    }
}

impl AsRef<str> for Mask {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Mask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Finds many [`Print`]s in one pass over some bytes, at about 1 GB a second
/// however many there are, each with what the caller said of it. The door,
/// the sweep, and the look before either all find a text with this, so they
/// agree on where it is.
pub struct Matcher<T> {
    /// A bit for each [`Print::first`] there is.
    firsts: Box<[u64; 1024]>,
    prints: BTreeMap<u16, Vec<(Print, T)>>,
}

impl<T> Matcher<T> {
    pub fn new(prints: impl IntoIterator<Item = (Print, T)>) -> Matcher<T> {
        let mut firsts = Box::new([0; 1024]);
        let mut by_first = BTreeMap::<u16, Vec<(Print, T)>>::new();
        for (print, of) in prints {
            firsts[usize::from(print.first >> 6)] |= 1u64 << (print.first & 63);
            by_first.entry(print.first).or_default().push((print, of));
        }
        for same in by_first.values_mut() {
            same.sort_by_key(|(print, _)| Reverse(print.len));
        }
        Matcher {
            firsts,
            prints: by_first,
        }
    }

    /// The length of the longest of the texts.
    pub fn longest(&self) -> usize {
        let prints = self.prints.values().flatten();
        prints.map(|(print, _)| print.length()).max().unwrap_or(0)
    }

    /// Every place in `bytes` that holds one of the texts, first to last,
    /// none over another; the longest, where two start together.
    pub fn matches<'a>(
        &'a self,
        bytes: &'a [u8],
    ) -> impl Iterator<Item = (Range<usize>, &'a T)> + use<'a, T> {
        let mut from = 0;
        std::iter::from_fn(move || {
            for (at, word) in (from..).zip(bytes[from..].array_windows()) {
                let first = first(word);
                if (self.firsts[usize::from(first >> 6)] >> (first & 63)) & 1 == 0 {
                    continue;
                }
                let here = self.prints.get(&first).into_iter().flatten();
                if let Some((print, of)) = here.into_iter().find(|(p, _)| p.starts(&bytes[at..])) {
                    from = at + print.length();
                    return Some((at..from, of));
                }
            }
            from = bytes.len();
            None
        })
    }
}

impl<M: AsRef<str>> Matcher<M> {
    /// `bytes` with each of the texts replaced by its mask, or `None` if they
    /// hold none.
    ///
    /// In JSON, a text whose first character follows an odd run of `\` starts
    /// with the second half of an escape. The `\` goes with it, so what is
    /// left is still JSON.
    pub fn mask(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        let mut masked = Vec::new();
        let mut from = 0;
        for (at, mask) in self.matches(bytes) {
            let before = &bytes[from..at.start];
            let slashes = before.iter().rev().take_while(|b| **b == b'\\').count();
            masked.extend_from_slice(&before[..before.len() - slashes % 2]);
            masked.extend_from_slice(mask.as_ref().as_bytes());
            from = at.end;
        }
        if from == 0 {
            return None;
        }
        masked.extend_from_slice(&bytes[from..]);
        Some(masked)
    }

    /// [`Matcher::mask`], of text.
    pub fn mask_text(&self, text: &str) -> Option<String> {
        (self.mask(text.as_bytes()))
            .map(|masked| String::from_utf8(masked).expect("all it finds is ASCII (`whole`)"))
    }
}
