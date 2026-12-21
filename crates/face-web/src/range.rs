//! Which entries of a context a request for it names: those after, before
//! or around one of its entries, up to a limit. A page following a chat
//! asks for what came after the last entry it holds, so a new entry costs
//! its own bytes, and ranges that meet join up to the whole context.
//!
//! An entry the context does not hold, after a compaction or after Max
//! moved the chat to another version, has no place to count from: the
//! answer is then the context's tail, up to the limit, marked as a reset,
//! and the page draws it afresh rather than joining it to what it held. A
//! read around such an entry (a link to another version's entry) is read
//! around where the two contexts part instead: the last entry they share.
//!
//! An answer is also bounded in bytes ([`Span::within`]): it keeps the
//! entries nearest where it was counted from, and a reader that wants more
//! reads again from the last entry it got.

use std::ops;

use harness_core::context::EntryId;

/// `?after=ENTRY`, `?before=ENTRY` or `?around=ENTRY`, at most one, and
/// `limit=N`: the most entries to answer with. `?after=` naming no entry
/// counts from the context's start; with no entry at all, the tail.
pub struct Range {
    /// The side, and the entry counted from: none for the context's start.
    from: Option<(Side, Option<EntryId>)>,
    limit: Option<usize>,
}

#[derive(Clone, Copy)]
enum Side {
    /// The entries after it, the nearest first.
    After,
    /// The entries before it, the nearest last.
    Before,
    /// It, and as many entries on each side of it as the limit leaves.
    Around,
}

/// Where a range lies in the context it was read from.
pub struct Span {
    /// The entries answered, by their place in the context.
    pub entries: ops::Range<usize>,
    /// How many entries the whole context has.
    pub length: usize,
    /// Whether the entry the range was counted from is not in the context,
    /// so the answer is its tail instead.
    pub reset: bool,
    /// Where it was counted from, which a budget keeps nearest.
    from: From,
}

/// Where a span was counted from.
#[derive(Clone, Copy)]
enum From {
    /// Its first entry: a read after an entry, or from the start.
    Start,
    /// Its last: a read before an entry, or of the tail.
    End,
    /// The entry at this place: a read around it.
    Entry(usize),
}

impl Span {
    /// The place of the entry a read around one was read around: the
    /// entry named, or where its context parts from this one.
    pub fn around(&self) -> Option<usize> {
        match self.from {
            From::Entry(at) => Some(at),
            From::Start | From::End => None,
        }
    }

    /// The span cut to the entries nearest where it was counted from (after
    /// an entry: the earliest; before one or the tail: the latest; around
    /// one: it, then those on each side in turn) whose sizes, taken in that
    /// order, first reach `budget`, and at least one. `size` is asked for
    /// each entry it takes, by its place in the context.
    pub fn within(self, budget: usize, mut size: impl FnMut(usize) -> usize) -> Span {
        let ops::Range { start, end } = self.entries;
        if start == end {
            return self;
        }
        let (mut low, mut high) = match self.from {
            From::Start => (start, start),
            From::End => (end, end),
            From::Entry(at) => (at, at),
        };
        let mut spent = 0;
        let mut before = matches!(self.from, From::End);
        while spent < budget && high - low < end - start {
            // Around an entry, the side not taken last, while it has any.
            let take_before = (before && low > start) || high == end;
            let i = if take_before { low - 1 } else { high };
            match take_before {
                true => low -= 1,
                false => high += 1,
            }
            spent += size(i);
            if let From::Entry(_) = self.from {
                before = !take_before;
            }
        }
        Span {
            entries: low..high,
            ..self
        }
    }
}

impl Range {
    /// The range a request's query names, or why it names none.
    pub fn parse<'a>(params: impl Iterator<Item = (&'a str, &'a str)>) -> Result<Range, String> {
        let mut range = Range {
            from: None,
            limit: None,
        };
        let mut wrong = Vec::new();
        for (name, value) in params {
            let side = match name {
                "after" => Side::After,
                "before" => Side::Before,
                "around" => Side::Around,
                "limit" => {
                    match value.parse() {
                        Ok(n) => range.limit = Some(n),
                        Err(e) => wrong.push(format!("limit={value} is not a count ({e})")),
                    }
                    continue;
                }
                _ => {
                    wrong.push(format!("{name} is not after, before, around or limit"));
                    continue;
                }
            };
            let entry = match (side, value) {
                (Side::After, "") => Ok(None),
                _ => value.parse().map(Some),
            };
            match entry {
                Ok(_) if range.from.is_some() => {
                    wrong.push(format!("{name}={value} is a second entry to count from"));
                }
                Ok(entry) => range.from = Some((side, entry)),
                Err(e) => wrong.push(format!("{name}={value} is not an entry ({e})")),
            }
        }
        match wrong.is_empty() {
            true => Ok(range),
            false => Err(format!(
                "A context is read as ?after=, ?before= or ?around= one of its entries \
                 (?after= alone: from its start), and limit= at most so many of them; \
                 this request's query has: {}",
                wrong.join("; ")
            )),
        }
    }

    /// Whether the request named no range at all: what a page from a build
    /// before ranges asks, which is answered in the shape it reads.
    pub fn none(&self) -> bool {
        self.from.is_none() && self.limit.is_none()
    }

    /// Where the range lies in the context whose entries are `ids`, root
    /// first. `theirs` is the context ending at an entry, root first, asked
    /// for only to read around an entry `ids` doesn't hold.
    pub fn span(&self, ids: &[EntryId], theirs: impl FnOnce(EntryId) -> Vec<EntryId>) -> Span {
        let length = ids.len();
        let limit = self.limit.unwrap_or(length).min(length);
        let span = |entries, reset, from| Span {
            entries,
            length,
            reset,
            from,
        };
        let tail = length - limit..length;
        let Some((side, entry)) = self.from else {
            return span(tail, false, From::End);
        };
        let Some(entry) = entry else {
            // `?after=` alone: after the start, so from the root on.
            return span(0..limit, false, From::Start);
        };
        let held = ids.iter().position(|id| *id == entry);
        // Both contexts run from the root, so what they share is where they
        // start alike.
        let parted = || match ids
            .iter()
            .zip(theirs(entry))
            .take_while(|(a, b)| **a == *b)
            .count()
        {
            0 => None,
            shared => Some(shared - 1),
        };
        let Some(at) = held.or_else(|| matches!(side, Side::Around).then(parted).flatten()) else {
            return span(tail, true, From::End);
        };
        match side {
            Side::After => span(at + 1..(at + 1 + limit).min(length), false, From::Start),
            Side::Before => span(at.saturating_sub(limit)..at, false, From::End),
            // As many before it as after it, unless the context ends
            // first; `at` is always in it, once the limit allows one.
            Side::Around => {
                let start = (at.saturating_sub(limit / 2)).min(length - limit);
                span(start..start + limit, false, From::Entry(at))
            }
        }
    }
}
