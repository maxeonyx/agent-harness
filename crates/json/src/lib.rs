//! JSON as JavaScript writes it: a page's answers, and an agent's own
//! program's.
//!
//! JavaScript counts text in UTF-16 units, so `slice` can cut an emoji in
//! half, and what it writes of the half (`\ud83d`) is JSON that `serde_json`
//! refuses. Read here, such a half is U+FFFD, as it is wherever text is
//! made well formed, and the rest is as it was.

use serde_json::{Error, Value};

/// The value `text` holds.
pub fn read(text: &str) -> Result<Value, Error> {
    serde_json::from_str(text).or_else(|_| serde_json::from_str(&mended(text)))
}

/// `text` with each half of a character that has lost its other half
/// replaced.
fn mended(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (one, len) = match (unit(rest), rest.get(6..).and_then(unit)) {
            (Some(0xD800..=0xDBFF), Some(0xDC00..=0xDFFF)) => (&rest[..12], 12),
            (Some(0xD800..=0xDFFF), _) => ("\u{FFFD}", 6),
            _ => {
                let escaped = rest[1..].chars().next().map_or(0, char::len_utf8);
                (&rest[..1 + escaped], 1 + escaped)
            }
        };
        out.push_str(one);
        rest = &rest[len..];
    }
    out + rest
}

/// The UTF-16 unit the escape `text` starts with (`\ud83d`), if it is one.
fn unit(text: &str) -> Option<u16> {
    u16::from_str_radix(text.strip_prefix("\\u")?.get(..4)?, 16).ok()
}
