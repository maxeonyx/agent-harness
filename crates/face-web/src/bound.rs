//! What one read of a context may cost, so a chat of any length opens in a
//! screenful (V5 in `docs/fast-page.md`: opening a chat fetches under
//! 200 KB, wherever it is and however long its entries are).
//!
//! Each entry is bounded: a string over [`LONG`] bytes in its content comes
//! as its first and last [`KEPT`] bytes, with a marker in place of the
//! middle naming its size and where it lies in the string, so a later read
//! can fetch the middle by its offsets. And each answer is bounded: the
//! entries nearest where it was counted from, until they pass [`PAGE`]
//! bytes ([`crate::range::Span::within`]). So one answer is at most `PAGE`
//! and one entry, about 160 KB.

use serde_json::Value;

/// A string longer than this, in UTF-8 bytes, is cut.
pub const LONG: usize = 64 * 1024;
/// How much of each end of a cut string is kept.
pub const KEPT: usize = 16 * 1024;
/// How far back from a cut a line boundary is looked for, so a cut string
/// ends and resumes on whole lines.
const LINE: usize = 1024;
/// The bytes of entries one answer takes before it stops.
pub const PAGE: usize = 96 * 1024;

/// An entry's content as the face serves it: every string over [`LONG`]
/// bytes cut, whether the content is JSON (each string in it) or not (the
/// whole of it, as one string). Content under `LONG` is never parsed.
pub fn content(text: String) -> String {
    if text.len() <= LONG {
        return text;
    }
    match serde_json::from_str::<Value>(&text) {
        Ok(mut value) => {
            cut_strings(&mut value);
            value.to_string()
        }
        Err(_) => cut(&text),
    }
}

fn cut_strings(value: &mut Value) {
    match value {
        Value::String(s) if s.len() > LONG => *s = cut(s),
        Value::Array(items) => items.iter_mut().for_each(cut_strings),
        Value::Object(fields) => fields.values_mut().for_each(cut_strings),
        _ => {}
    }
}

/// `s`, over [`LONG`] bytes, as its first and last [`KEPT`] bytes, each cut
/// on a line boundary within [`LINE`] bytes of the cut or else on a char
/// boundary, and a marker between: `[… 39.9 MB not shown: bytes 16384 to
/// 41926000 of 41942384 …]`, its offsets into `s`.
fn cut(s: &str) -> String {
    let mut head = KEPT;
    while !s.is_char_boundary(head) {
        head -= 1;
    }
    let near = head - LINE;
    if let Some(n) = s.as_bytes()[near..head].iter().rposition(|&b| b == b'\n') {
        head = near + n + 1;
    }
    let mut tail = s.len() - KEPT;
    while !s.is_char_boundary(tail) {
        tail += 1;
    }
    let near = (tail + LINE).min(s.len());
    if let Some(n) = s.as_bytes()[tail..near].iter().position(|&b| b == b'\n') {
        tail += n + 1;
    }
    format!(
        "{}\n\n[… {} not shown: bytes {head} to {tail} of {} …]\n\n{}",
        &s[..head],
        size(tail - head),
        s.len(),
        &s[tail..]
    )
}

/// A count of bytes as people read it: `812 B`, `14.2 KB`, `39.9 MB`.
fn size(bytes: usize) -> String {
    let mut n = bytes as f64;
    for unit in ["B", "KB", "MB"] {
        if n < 1024.0 {
            return match unit {
                "B" => format!("{bytes} B"),
                _ => format!("{n:.1} {unit}"),
            };
        }
        n /= 1024.0;
    }
    format!("{n:.1} GB")
}
