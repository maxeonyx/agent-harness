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
//!   keep the plan</command-args>`: the arguments are his words to the
//!   agent, but for Claude Code's own commands ([`OWN`]: `/model opus`),
//!   which Claude Code acts on itself.
//!
//! A shell command he ran from the prompt (`!aws sso login`) is recorded
//! as `<bash-input>…</bash-input>` followed by its output: the input is
//! his, the output is not.
//!
//! **Copies.** Resuming or forking a session copies its history into a new
//! transcript under the same entry ids. A copy that keeps the `sessionId`
//! of the session it came from is placed there, where he said it. A copy
//! made by a newer Claude Code takes the new session's id but gives the
//! entry a new `promptId` beside the `turnPromptId` of the turn he typed
//! it in: it is left out ([`Not::Copy`]), since the session he said it in
//! holds it. A copy marked neither way reads as his in each session that
//! holds it: one saying, a place in each.
//!
//! Not his, though Claude Code records them as `user` entries: a tool's
//! result, a hook's or skill's injected text (no origin, or `isMeta`), a
//! peer's or a task's notification (origin `peer`, `task-notification`), a
//! compaction summary, a prompt a session started by another program was
//! given (no origin: Max typed none of it), and anything in a sub-agent's
//! transcript, `<session>/subagents/agent-*.jsonl`, which is never read.
//!
//! The store: each session's transcript `<session id>.jsonl`, found up to
//! four directories below each root, so a mirror's dated directories are
//! found as well as Claude Code's own `<project>/`.

use harness_core::id::Timestamp;
use serde::Deserialize;
use serde_json::value::RawValue;

use std::collections::BTreeMap;
use std::fs::File;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use harness_core::id::Digest;

use crate::store::{Body, Copy, His, Not, Store};

/// Claude Code's transcripts under some roots.
pub struct Claude {
    pub roots: Vec<PathBuf>,
}

impl Store for Claude {
    fn tool(&self) -> &'static str {
        "claude-code"
    }

    fn rules(&self) -> u32 {
        3
    }

    fn sessions(&mut self) -> (BTreeMap<String, Vec<Copy>>, Vec<String>) {
        let mut found = BTreeMap::new();
        let mut unreachable = Vec::new();
        for root in &self.roots {
            walk(root, 4, &mut found, &mut unreachable);
        }
        (found, unreachable)
    }

    fn open(&mut self, _session: &str, copy: &Copy) -> io::Result<Body> {
        Ok(Body::File(File::open(&copy.path)?))
    }

    fn line(&self, bytes: &[u8]) -> Result<His, Not> {
        line(bytes)
    }
}

/// Each transcript in `dir` and up to `depth - 1` directories below it,
/// but in a sub-agents' directory.
fn walk(
    dir: &Path,
    depth: u32,
    found: &mut BTreeMap<String, Vec<Copy>>,
    unreachable: &mut Vec<String>,
) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => return unreachable.push(format!("{}: {e}", dir.display())),
    };
    for entry in entries {
        let (path, kind) = match entry.and_then(|e| Ok((e.path(), e.file_type()?))) {
            Ok(found) => found,
            Err(e) => {
                unreachable.push(format!("{}: {e}", dir.display()));
                continue;
            }
        };
        if kind.is_dir() {
            if depth > 1 && path.file_name() != Some("subagents".as_ref()) {
                walk(&path, depth - 1, found, unreachable);
            }
            continue;
        }
        let Some(id) = session(&path) else {
            continue;
        };
        match std::fs::metadata(&path) {
            Ok(meta) => {
                let mark = [
                    meta.dev(),
                    meta.ino(),
                    meta.len(),
                    meta.mtime() as u64,
                    meta.mtime_nsec() as u64,
                ];
                let mark = Digest::of(&mark.map(u64::to_le_bytes).concat());
                found
                    .entry(id.to_owned())
                    .or_default()
                    .push(Copy { path, mark });
            }
            Err(e) => unreachable.push(format!("{}: {e}", path.display())),
        }
    }
}

/// The session a transcript is of: its name, a UUID, before `.jsonl`.
fn session(path: &Path) -> Option<&str> {
    if path.extension() != Some("jsonl".as_ref()) {
        return None;
    }
    let id = path.file_stem()?.to_str()?;
    let uuid = id.len() == 36
        && (id.bytes().enumerate()).all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        });
    uuid.then_some(id)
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
    #[serde(rename = "sessionId")]
    session: Option<String>,
    #[serde(rename = "promptId")]
    prompt: Option<String>,
    #[serde(rename = "turnPromptId")]
    turn: Option<String>,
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
    if let (Some(prompt), Some(turn)) = (&entry.prompt, &entry.turn)
        && prompt != turn
    {
        return Err(Not::Copy);
    }
    let at = (entry.timestamp.as_deref())
        .and_then(time)
        .ok_or(Not::Time)?;
    Ok(His {
        at,
        entry: entry.uuid.ok_or(Not::Unparsed)?,
        session: entry.session,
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
        (Some(o), content) if o.kind == "human" => Ok(shell(content.his())),
        (Some(o), _) => Err(Not::Origin(o.kind.clone())),
        (None, Content::Text(text)) => command(&text),
        (None, Content::Blocks(_)) => Err(Not::Origin("none".into())),
    }
}

/// The command of a shell command he ran from the prompt, without its
/// output; anything else as it is.
fn shell(text: String) -> String {
    let command = (text.strip_prefix("<bash-input>"))
        .and_then(|rest| rest.split_once("</bash-input>"))
        .map(|(command, _)| command.to_owned());
    command.unwrap_or(text)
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

/// Claude Code's own commands that take arguments: what it acts on itself,
/// said to no agent.
pub const OWN: &[&str] = &[
    "/add-dir",
    "/config",
    "/effort",
    "/export",
    "/model",
    "/output-style",
    "/permissions",
    "/rename",
    "/resume",
    "/theme",
];

/// The arguments of a slash command he typed to an agent, as Claude Code
/// records it: `<command-name>…</command-name>`, then the arguments in
/// `<command-args>…</command-args>`.
fn command(text: &str) -> Result<String, Not> {
    let none = || Not::Origin("none".into());
    let rest = text.strip_prefix("<command-name>").ok_or_else(none)?;
    let (name, rest) = rest.split_once("</command-name>").ok_or_else(none)?;
    let (_, rest) = rest.split_once("<command-args>").ok_or_else(none)?;
    let (args, _) = rest.rsplit_once("</command-args>").ok_or_else(none)?;
    if args.trim().is_empty() {
        return Err(none());
    }
    if OWN.contains(&name) {
        return Err(Not::Origin("claude-code".into()));
    }
    Ok(args.to_owned())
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
