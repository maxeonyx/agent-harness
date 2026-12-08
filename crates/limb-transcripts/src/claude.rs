//! One line of a Claude Code transcript, as Max's words or why it is not.
//!
//! A transcript is a session's JSON lines, one entry each. Max's words are
//! a `user` entry whose `origin.kind` is `human` and that is not a
//! sidechain. Its `message.content` is his text, or blocks: his text beside
//! a `<system-reminder>` block Claude Code injected, which is not his.

use harness_core::id::Timestamp;
use serde::Deserialize;

/// Words Max typed, with where Claude Code recorded them.
#[derive(Debug, PartialEq)]
pub struct His {
    pub at: Timestamp,
    /// The entry's `uuid`.
    pub entry: String,
    pub cwd: Option<String>,
    pub text: String,
}

/// Why a line is not Max's words. Counted, never shown with its text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Not {
    /// Not JSON, or not an entry.
    Unparsed,
    /// An entry of another type: `assistant`, `system`, `summary`, ….
    Type(String),
    /// A user entry of a subagent's side conversation.
    Sidechain,
    /// A user entry from something other than Max: `peer`,
    /// `task-notification`, `plugin`, or none at all (a tool result, a
    /// slash command's output, a compaction summary).
    Origin(String),
    /// His entry, holding no text of his: only an injected block or an
    /// image.
    NoText,
    /// His entry, with a time that is not Claude Code's
    /// `YYYY-MM-DDTHH:MM:SS.mmmZ`.
    Time,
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

#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default, rename = "isSidechain")]
    sidechain: bool,
    origin: Option<Origin>,
    uuid: Option<String>,
    timestamp: Option<String>,
    cwd: Option<String>,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Origin {
    kind: String,
}

#[derive(Deserialize)]
struct Message {
    content: Content,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Content {
    Text(String),
    Blocks(Vec<Block>),
}

#[derive(Deserialize)]
struct Block {
    #[serde(rename = "type")]
    kind: String,
    text: Option<String>,
}

/// What one complete line is.
pub fn line(line: &[u8]) -> Result<His, Not> {
    let entry: Entry = serde_json::from_slice(line).map_err(|_| Not::Unparsed)?;
    if entry.kind != "user" {
        return Err(Not::Type(entry.kind));
    }
    if entry.sidechain {
        return Err(Not::Sidechain);
    }
    match entry.origin {
        Some(o) if o.kind == "human" => {}
        Some(o) => return Err(Not::Origin(o.kind)),
        None => return Err(Not::Origin("none".into())),
    }
    let (Some(entry_id), Some(message)) = (entry.uuid, entry.message) else {
        return Err(Not::Unparsed);
    };
    let text = match message.content {
        Content::Text(text) => text,
        Content::Blocks(blocks) => (blocks.into_iter())
            .filter(|b| b.kind == "text")
            .filter_map(|b| b.text)
            .filter(|t| !t.starts_with("<system-reminder>"))
            .collect::<Vec<_>>()
            .join("\n"),
    };
    if text.is_empty() {
        return Err(Not::NoText);
    }
    let at = (entry.timestamp.as_deref())
        .and_then(time)
        .ok_or(Not::Time)?;
    Ok(His {
        at,
        entry: entry_id,
        cwd: entry.cwd,
        text,
    })
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ`, UTC, as milliseconds since the epoch.
fn time(s: &str) -> Option<Timestamp> {
    let b = s.as_bytes();
    if b.len() != 24 || [b[4], b[7], b[10], b[13], b[16], b[19], b[23]] != *b"--T::.Z" {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let digits = s.get(r)?;
        digits
            .bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| digits.parse().ok())?
    };
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, sec, ms) = (num(11..13)?, num(14..16)?, num(17..19)?, num(20..23)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(Timestamp(
        ((days * 24 + h) * 60 + mi) * 60_000 + sec * 1000 + ms,
    ))
}
