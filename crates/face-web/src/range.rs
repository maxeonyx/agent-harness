//! Which entries of a context a request for it names: those after, before
//! or around one of its entries, up to a limit. A page following a chat
//! asks for what came after the last entry it holds, so a new entry costs
//! its own bytes, and ranges that meet join up to the whole context.
//!
//! An entry the context does not hold, after a compaction or after Max
//! moved the chat to another version, has no place to count from: the
//! answer is then the context's tail, up to the limit, marked as a reset,
//! and the page draws it afresh rather than joining it to what it held.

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
    /// first.
    pub fn span(&self, ids: &[EntryId]) -> Span {
        let length = ids.len();
        let limit = self.limit.unwrap_or(length).min(length);
        let span = |entries, reset| Span {
            entries,
            length,
            reset,
        };
        let tail = length - limit..length;
        let Some((side, entry)) = self.from else {
            return span(tail, false);
        };
        let Some(entry) = entry else {
            // `?after=` alone: after the start, so from the root on.
            return span(0..limit, false);
        };
        let Some(at) = ids.iter().position(|id| *id == entry) else {
            return span(tail, true);
        };
        span(
            match side {
                Side::After => at + 1..(at + 1 + limit).min(length),
                Side::Before => at.saturating_sub(limit)..at,
                // As many before it as after it, unless the context ends
                // first; `at` is always in it, once the limit allows one.
                Side::Around => {
                    let start = (at.saturating_sub(limit / 2)).min(length - limit);
                    start..start + limit
                }
            },
            false,
        )
    }
}
