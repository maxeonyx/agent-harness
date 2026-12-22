//! What one read of a context may cost, so a chat of any length opens in a
//! screenful (V5 in `docs/fast-page.md`: opening a chat fetches under
//! 200 KB, wherever it is and however long its entries are).
//!
//! Each entry is bounded in what tools returned in it. When the strings in
//! its tool results come to more than [`ENTRY`] bytes, each string over an
//! equal share of `ENTRY` (the share the strings under it leave) comes as
//! the first and last halves of that share, each cut on a line boundary,
//! with a hole between. What anyone wrote is never cut: Max's words, an
//! agent's reply, report or tool call (bounded by the model's output), a
//! mandate or the harness's notes. And each answer is bounded: the entries
//! nearest where it was counted from, until they pass [`PAGE`] bytes
//! ([`crate::range::Span::within`]). So one answer is about `PAGE` and one
//! entry.
//!
//! A hole is a line of its own, `MARK FROM TO OF MARK`: the left-out
//! middle's byte offsets in the string, and the string's length. MARK is a
//! private-use character the entry's content doesn't hold, which the entry
//! names out of band (its `cut`), so nothing a tool or an agent wrote can
//! pass for a hole; the page draws each as its own element, with a control
//! that shows the whole entry (`/entry/ENTRY`). A cut leaves an even number
//! of code fence lines in the middle it leaves out (giving up a little more
//! of an end if it must), so what follows a hole is code or prose as it was
//! in the whole.

use std::collections::VecDeque;
use std::sync::Mutex;

use harness_core::context::{EntryId, Role};
use serde_json::Value;

/// The bytes of tool results an entry may carry before they are cut.
pub const ENTRY: usize = 32 * 1024;
/// The least a cut string keeps, half from each end, however many share
/// the entry; so an entry of many results is about `ENTRY` and this much a
/// result.
const LEAST: usize = 1024;
/// How far back from a cut a line boundary is looked for, at most, so a
/// cut string ends and resumes on whole lines.
const LINE: usize = 1024;
/// The bytes of entries one answer takes before it stops.
pub const PAGE: usize = 96 * 1024;

/// An entry's content as the face serves it, and the mark of its holes if
/// it was cut.
#[derive(Clone)]
pub struct Served {
    pub content: String,
    pub mark: Option<char>,
}

/// What the face found of the entries over [`ENTRY`] it served most
/// recently, so a reader scrolling past a huge one doesn't have it parsed
/// (and, if cut, read and written again) on each read: those cut, as
/// served, up to [`RECENT`] bytes of them, and those served whole, by id
/// alone, the last [`WHOLE`]; the oldest let go first. An entry's content
/// never changes, so what is kept is never stale.
#[derive(Default)]
pub struct Recent(Mutex<Kept>);
#[derive(Default)]
struct Kept {
    cut: VecDeque<(EntryId, Served)>,
    bytes: usize,
    whole: VecDeque<EntryId>,
}
/// The bytes of cut entries [`Recent`] keeps.
const RECENT: usize = 1024 * 1024;
/// How many entries served whole [`Recent`] knows.
const WHOLE: usize = 1024;

impl Recent {
    /// Entry `id`'s content as served, by `role`: as kept, or read with
    /// `text` (none if it can't be) and bounded ([`content`]) unless it was
    /// found whole before.
    pub fn served(
        &self,
        id: EntryId,
        role: Role,
        text: impl FnOnce() -> Option<String>,
    ) -> Option<Served> {
        let whole = {
            let kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((_, served)) = kept.cut.iter().find(|(at, _)| *at == id) {
                return Some(served.clone());
            }
            kept.whole.contains(&id)
        };
        let text = text()?;
        if whole || !parsed(role, &text) {
            return Some(Served {
                content: text,
                mark: None,
            });
        }
        let served = content(role, text);
        let mut kept = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if served.mark.is_none() {
            if kept.whole.len() == WHOLE {
                kept.whole.pop_front();
            }
            kept.whole.push_back(id);
        } else if served.content.len() <= RECENT {
            kept.bytes += served.content.len();
            kept.cut.push_back((id, served.clone()));
            while kept.bytes > RECENT {
                let Some((_, gone)) = kept.cut.pop_front() else {
                    break;
                };
                kept.bytes -= gone.content.len();
            }
        }
        Some(served)
    }
}

/// Whether `content` bounds `text`, a message by `role`, by parsing it.
fn parsed(role: Role, text: &str) -> bool {
    role != Role::Assistant && text.len() > ENTRY
}

/// The content `text` of a message by `role` as the face serves it: its
/// tool results cut to about [`ENTRY`] bytes. Content of an agent's, or
/// under `ENTRY`, is never parsed.
fn content(role: Role, text: String) -> Served {
    let whole = |content| Served {
        content,
        mark: None,
    };
    if !parsed(role, &text) {
        return whole(text);
    }
    let Ok(mut value) = serde_json::from_str::<Value>(&text) else {
        return whole(text);
    };
    let mut said = Vec::new();
    results(&mut value, false, &mut said);
    let share = share(said.iter().map(|s| s.len()).collect(), ENTRY).max(LEAST);
    if said.iter().all(|s| s.len() <= share.saturating_add(LEAST)) {
        return whole(text);
    }
    let mark = mark(&text);
    for s in said {
        if s.len() > share.saturating_add(LEAST) {
            *s = cut(s, share, mark);
        }
    }
    Served {
        content: value.to_string(),
        mark: Some(mark),
    }
}

/// The strings in `value`'s tool results (all of them, once `inside` one).
fn results<'a>(value: &'a mut Value, inside: bool, into: &mut Vec<&'a mut String>) {
    match value {
        Value::String(s) if inside => into.push(s),
        Value::Array(items) => items.iter_mut().for_each(|v| results(v, inside, into)),
        Value::Object(fields) => {
            let result = fields.get("type").and_then(Value::as_str) == Some("tool_result");
            for (k, v) in fields.iter_mut() {
                results(v, inside || (result && k == "content"), into);
            }
        }
        _ => {}
    }
}

/// The most each of strings of lengths `lens` may keep so that together
/// they keep `budget`: what the shorter ones leave, shared equally by the
/// rest. Unbounded if they fit.
fn share(mut lens: Vec<usize>, budget: usize) -> usize {
    lens.sort_unstable();
    let mut left = budget;
    for (i, &len) in lens.iter().enumerate() {
        let each = left / (lens.len() - i);
        if len > each {
            return each;
        }
        left -= len;
    }
    usize::MAX
}

/// A private-use character `text` doesn't hold. One holding every one of
/// the 6400 in the Basic Multilingual Plane, and then every one of
/// plane 15's, is not text but a list of them; its holes take U+E000, which
/// it holds, and can be faked by it.
fn mark(text: &str) -> char {
    ('\u{E000}'..='\u{F8FF}')
        .chain('\u{F0000}'..='\u{FFFFD}')
        .find(|c| !text.contains(*c))
        .unwrap_or('\u{E000}')
}

/// `s` as its first and last `keep / 2` bytes, each cut on a line boundary
/// near the cut or else on a char boundary, and a hole between.
fn cut(s: &str, keep: usize, mark: char) -> String {
    let half = keep / 2;
    let line = (half / 4).min(LINE);
    let mut head = half;
    while !s.is_char_boundary(head) {
        head -= 1;
    }
    let near = head - line.min(head);
    if let Some(n) = s.as_bytes()[near..head].iter().rposition(|&b| b == b'\n') {
        head = near + n + 1;
    }
    let mut tail = s.len() - half;
    while !s.is_char_boundary(tail) {
        tail += 1;
    }
    let near = (tail + line).min(s.len());
    if let Some(n) = s.as_bytes()[tail..near].iter().position(|&b| b == b'\n') {
        tail += n + 1;
    }
    // An odd number of fences left out would turn what follows from code
    // to prose or back: the nearer fence of an end goes with them.
    if fences(&s[head..tail]).count() % 2 == 1 {
        let back = fences(&s[..head]).last().map(|(start, _)| start);
        let on = fences(&s[tail..]).next().map(|(_, end)| tail + end);
        match (back, on) {
            (Some(b), Some(o)) if head - b <= o - tail => head = b,
            (_, Some(o)) => tail = o,
            (Some(b), None) => head = b,
            // The whole has an odd number: it ends in code, as the cut does.
            (None, None) => {}
        }
    }
    let at = if s[..head].ends_with('\n') || head == 0 {
        ""
    } else {
        "\n"
    };
    format!(
        "{}{at}{mark}{head} {tail} {}{mark}\n{}",
        &s[..head],
        s.len(),
        &s[tail..]
    )
}

/// Where each code fence line of `text` starts and ends (after its line
/// break): a line opening or closing a fenced block in Markdown, up to
/// three spaces then three backticks or tildes, after the line's number
/// and a tab in a file as `read` shows it.
fn fences(text: &str) -> impl Iterator<Item = (usize, usize)> {
    let mut lines = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let end = start + line.len();
        let numbered = line.trim_start_matches(' ').split_once('\t');
        let line = match numbered {
            Some((n, rest)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => rest,
            _ => line,
        };
        let body = line.trim_start_matches(' ');
        if line.len() - body.len() <= 3 && (body.starts_with("```") || body.starts_with("~~~")) {
            lines.push((start, end));
        }
        start = end;
    }
    lines.into_iter()
}
