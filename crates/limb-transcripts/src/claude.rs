//! One line of a Claude Code transcript, as Max's words or why it is not.
//!
//! A transcript is a session's JSON lines, one entry each. Max's words come
//! in three shapes, none of them a sidechain (a subagent's side
//! conversation):
//!
//! - a `user` entry whose `origin.kind` is `human`: what he sent while the
//!   agent waited. Its `message.content` is his text, or blocks: his text
//!   beside a `<system-reminder>` block Claude Code injected, which is not
//!   his;
//! - an `attachment` entry whose `attachment` is a `queued_command` with
//!   `origin.kind` `human`: what he sent while the agent worked, its text in
//!   `attachment.prompt`, a string or blocks as above;
//! - a `user` entry with no origin whose content is a slash command he typed
//!   with arguments, `<command-name>/compact</command-name>…<command-args>
//!   keep the plan</command-args>`: the arguments are his words (to the
//!   agent for `/compact`, to Claude Code for `/model`).

use harness_core::id::Timestamp;
use serde::Deserialize;
use serde_json::value::RawValue;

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
    /// An entry of another type (`assistant`, `system`, …), or an
    /// attachment that is not a queued command.
    Type(String),
    /// A subagent's side conversation.
    Sidechain,
    /// From something other than Max: `peer`, `task-notification`,
    /// `plugin`, or none at all (a tool result, a slash command's output, a
    /// compaction summary).
    Origin(String),
    /// His, holding no text of his: only an injected block or an image.
    NoText,
    /// His, with a time that is not Claude Code's
    /// `YYYY-MM-DDTHH:MM:SS.mmmZ`.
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

/// An entry's head: what every shape is told apart by. The rest stays raw
/// until the shape needs it, so an entry of another type never fails to
/// parse over a field the importer does not read.
#[derive(Deserialize)]
struct Entry<'a> {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default, rename = "isSidechain")]
    sidechain: bool,
    origin: Option<Origin>,
    uuid: Option<String>,
    timestamp: Option<String>,
    cwd: Option<String>,
    #[serde(borrow)]
    message: Option<&'a RawValue>,
    #[serde(borrow)]
    attachment: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct Origin {
    kind: String,
}

#[derive(Deserialize)]
struct Message {
    content: Content,
}

/// A queued command: what he sent while the agent worked.
#[derive(Deserialize)]
struct Attachment {
    #[serde(rename = "type")]
    kind: String,
    origin: Option<Origin>,
    prompt: Option<Content>,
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

impl Content {
    /// His text: the text blocks Claude Code did not inject.
    fn his(self) -> String {
        match self {
            Content::Text(text) => text,
            Content::Blocks(blocks) => (blocks.into_iter())
                .filter(|b| b.kind == "text")
                .filter_map(|b| b.text)
                .filter(|t| !t.starts_with("<system-reminder>"))
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }
}

/// What one complete line is.
pub fn line(line: &[u8]) -> Result<His, Not> {
    let entry: Entry = serde_json::from_slice(line).map_err(|_| Not::Unparsed)?;
    let text = match entry.kind.as_str() {
        "user" => user(&entry)?,
        "attachment" => queued(&entry)?,
        _ => return Err(Not::Type(entry.kind)),
    };
    if text.is_empty() {
        return Err(Not::NoText);
    }
    let at = (entry.timestamp.as_deref())
        .and_then(time)
        .ok_or(Not::Time)?;
    Ok(His {
        at,
        entry: entry.uuid.ok_or(Not::Unparsed)?,
        cwd: entry.cwd,
        text,
    })
}

/// His text in a `user` entry: what he sent, or a slash command's
/// arguments.
fn user(entry: &Entry) -> Result<String, Not> {
    if entry.sidechain {
        return Err(Not::Sidechain);
    }
    let message: Message = parse(entry.message)?;
    match (&entry.origin, message.content) {
        (Some(o), content) if o.kind == "human" => Ok(content.his()),
        (Some(o), _) => Err(Not::Origin(o.kind.clone())),
        (None, Content::Text(text)) => args(&text).ok_or_else(|| Not::Origin("none".into())),
        (None, Content::Blocks(_)) => Err(Not::Origin("none".into())),
    }
}

/// His text in an `attachment` entry: a command he queued.
fn queued(entry: &Entry) -> Result<String, Not> {
    let attachment: Attachment = parse(entry.attachment)?;
    if attachment.kind != "queued_command" {
        return Err(Not::Type(entry.kind.clone()));
    }
    if entry.sidechain {
        return Err(Not::Sidechain);
    }
    match attachment.origin {
        Some(o) if o.kind == "human" => {}
        Some(o) => return Err(Not::Origin(o.kind)),
        None => return Err(Not::Origin("none".into())),
    }
    Ok(attachment.prompt.map(Content::his).unwrap_or_default())
}

fn parse<'a, T: Deserialize<'a>>(raw: Option<&'a RawValue>) -> Result<T, Not> {
    serde_json::from_str(raw.ok_or(Not::Unparsed)?.get()).map_err(|_| Not::Unparsed)
}

/// The arguments of a slash command he typed, as Claude Code records it:
/// `<command-name>…</command-name>`, then the arguments in
/// `<command-args>…</command-args>`. `None` for anything else, or a
/// command with no arguments.
fn args(text: &str) -> Option<String> {
    if !text.starts_with("<command-name>") {
        return None;
    }
    let (_, rest) = text.split_once("<command-args>")?;
    let (args, _) = rest.rsplit_once("</command-args>")?;
    (!args.trim().is_empty()).then(|| args.to_owned())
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
