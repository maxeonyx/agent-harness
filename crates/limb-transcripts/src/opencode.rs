//! OpenCode's sessions, as Max's words or why not.
//!
//! OpenCode keeps its sessions in SQLite databases: `opencode.db` in its
//! data directory, an `opencode-<channel>.db` beside it for each release
//! channel, and whatever archives of them Max keeps. A session's messages
//! are in one or both of two layers: `message`, each message's `data` with
//! its `part`s, and the newer `session_message`, one row each, its text in
//! its `data`. A message in both has one id, and is read from `message`.
//!
//! The store renders each session's user messages as JSON lines, in the
//! order they were created: the edge reads rows, and [`line`] decides from
//! those bytes alone. A line holds only what a message's words, time and
//! session are, nothing OpenCode writes to a message later (its `summary`,
//! a minute after the turn), so a line once rendered stays the same and a
//! session's lines only grow:
//! `{"layer", "id", "created", "role", "text", "prompt", "parts",
//! "session"}`, where `parts` are the message's parts' `type`, `text`,
//! `synthetic`, `ignored` and `prompt`, and `session` is its session's
//! `parent`, `directory`, `created` and `permission`.
//!
//! A send is a user message's text parts that are neither `synthetic`
//! (OpenCode's own: a file read for an `@` mention, a "continue", a
//! context warning) nor `ignored` (a plugin's notice), or a
//! `session_message` `user` row's `text`. A message holding a `compaction`
//! part (the request to compact) or a `subtask` part (a command's template
//! run as a sub-agent) is OpenCode's, not a send. Every send is recorded,
//! with whose it is ([`Whose`]); his unless the store says:
//!
//! - an agent's, in a sub-agent's session (it has a parent);
//! - `opencode run`'s, in a session it started. OpenCode does not record
//!   who typed a message, but it marks the sessions its headless
//!   `opencode run` starts, by a `permission` that denies `question`
//!   (since April 2026, kept in the `session` table and not carried into
//!   `session_v2`). A session a program started before the mark existed
//!   reads as his here; the record holds it out where its first words
//!   open other sessions too ([`harness_core::words`]);
//! - not known, in a session run in a temporary directory (`/tmp`), where
//!   agents test OpenCode and copy sessions to test with;
//! - an agent's, a session's first message whose text is a prompt an
//!   agent gave `spin-out` (a tool of his fork that starts a session with
//!   it), in any database the store reads, before the message was
//!   created. The edge marks such a part with the tool's name (`prompt`).
//!   Only the first message: a prompt can be as short as "continue", which
//!   he types too.
//!
//! A message created before its session is a fork's copy of a message
//! said in the session it was forked from, placed as a copy
//! ([`His::copy`]).
//!
//! **Slash commands.** OpenCode keeps only what a command expanded into,
//! its template with his arguments in it: what he typed is in neither
//! layer (the newer layer's `displayText` is the expansion too). So the
//! store is given the command templates he has ([`template`]), and a
//! message that is one of them expanded, as OpenCode expands it, is
//! recorded as his arguments, cut out of it; one with no arguments, or
//! whose arguments can't be cut out exactly (`$1`, a shell substitution),
//! is left out as a command's template. A template no longer on disk, or
//! one OpenCode builds in (`/init`), is not known here, so its expansion
//! is recorded whole, and the record holds it out where its head begins
//! sends in other sessions too ([`harness_core::words`]).
//!
//! A session's mark is its messages' count and latest update in each
//! layer, taken again only when the database's files change. A database
//! whose write-ahead log is empty, as OpenCode leaves it on closing, is
//! read as immutable, so nothing is written beside it; one OpenCode has
//! open is read as any reader reads it, which writes only SQLite's shared
//! memory index (`-shm`), never the database or its log.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use harness_core::id::{Digest, Timestamp};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Deserialize;
use serde_json::{Value, json};

use harness_core::words::{Who, Whose};

use crate::store::{Body, Copy, His, Not, Store};

/// OpenCode's databases, and directories of them.
pub struct OpenCode {
    places: Vec<PathBuf>,
    /// The command templates he has, as OpenCode reads them.
    templates: Vec<String>,
    /// Each database as last listed: its files' stat, a connection to it as
    /// of that stat, its sessions' marks and the prompts its agents gave.
    dbs: BTreeMap<PathBuf, Db>,
    /// The prompts agents gave tools, in every database.
    prompts: Prompts,
}

/// Each prompt an agent gave a tool, by its digest: the earliest time one
/// was given, and the tool's name.
type Prompts = BTreeMap<Digest, (i64, String)>;

struct Db {
    stat: Digest,
    conn: Connection,
    sessions: BTreeMap<String, Digest>,
    prompts: Prompts,
}

impl OpenCode {
    pub fn new(places: Vec<PathBuf>, templates: Vec<String>) -> Self {
        OpenCode {
            places,
            templates,
            dbs: BTreeMap::new(),
            prompts: Prompts::new(),
        }
    }

    /// Each session in `db`, with its mark.
    fn listed(&mut self, db: &Path) -> Result<BTreeMap<String, Digest>, String> {
        let (stat, wal) = stat(db).map_err(|e| e.to_string())?;
        if let Some(was) = self.dbs.get(db)
            && was.stat == stat
        {
            return Ok(was.sessions.clone());
        }
        self.dbs.remove(db);
        let at = |e: rusqlite::Error| format!("{}: {e}", db.display());
        let conn = connect(db, wal == 0).map_err(at)?;
        let sessions = marks(&conn, db).map_err(at)?;
        let prompts = prompts(&conn).map_err(at)?;
        let listed = sessions.clone();
        let db = db.to_owned();
        self.dbs.insert(
            db,
            Db {
                stat,
                conn,
                sessions,
                prompts,
            },
        );
        Ok(listed)
    }
}

impl Store for OpenCode {
    fn tool(&self) -> &'static str {
        "opencode"
    }

    fn rules(&self) -> u32 {
        5
    }

    fn sessions(&mut self) -> (BTreeMap<String, Vec<Copy>>, Vec<String>) {
        let mut files = Vec::new();
        let mut unreachable = Vec::new();
        for place in &self.places {
            databases(place, &mut files, &mut unreachable);
        }
        let mut found: BTreeMap<String, Vec<Copy>> = BTreeMap::new();
        for file in &files {
            match self.listed(file) {
                Ok(sessions) => {
                    for (id, mark) in sessions {
                        found.entry(id).or_default().push(Copy {
                            path: file.clone(),
                            mark,
                        });
                    }
                }
                Err(e) => unreachable.push(e),
            }
        }
        self.dbs.retain(|db, _| files.contains(db));
        self.prompts.clear();
        for db in self.dbs.values() {
            for (prompt, (at, tool)) in &db.prompts {
                let given = (self.prompts.entry(*prompt)).or_insert((*at, tool.clone()));
                if *at < given.0 {
                    *given = (*at, tool.clone());
                }
            }
        }
        (found, unreachable)
    }

    fn open(&mut self, session: &str, copy: &Copy) -> io::Result<Body> {
        let at = copy.path.display();
        let db = (self.dbs.get(&copy.path))
            .ok_or_else(|| io::Error::other(format!("{at}: not listed")))?;
        render(&db.conn, session, &self.prompts)
            .map(Body::Bytes)
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => {
                    io::Error::other(format!("{at}: session {session} is in no session table"))
                }
                e => io::Error::other(format!("{at}: {e}")),
            })
    }

    fn line(&self, bytes: &[u8], _begun: Option<Timestamp>) -> Result<His, Not> {
        line(bytes, &self.templates)
    }

    fn entry(&self, line: &[u8]) -> Option<String> {
        crate::store::field(line, "id")
    }
}

/// The databases at `place`: it, a file, or the `*.db` in it, a directory,
/// and in its directories.
fn databases(place: &Path, files: &mut Vec<PathBuf>, unreachable: &mut Vec<String>) {
    if place.is_file() {
        return files.push(place.to_owned());
    }
    let mut look = |dir: &Path, deeper: bool| -> io::Result<Vec<PathBuf>> {
        let mut dirs = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let (path, kind) = (entry.path(), entry.file_type()?);
            if kind.is_file() && path.extension() == Some("db".as_ref()) {
                files.push(path);
            } else if kind.is_dir() && deeper {
                dirs.push(path);
            }
        }
        Ok(dirs)
    };
    match look(place, true) {
        Ok(dirs) => {
            for dir in dirs {
                if let Err(e) = look(&dir, false) {
                    unreachable.push(format!("{}: {e}", dir.display()));
                }
            }
        }
        Err(e) => unreachable.push(format!("{}: {e}", place.display())),
    }
    files.sort();
}

/// A database's files as they stand, changed whenever a write may have
/// changed what it holds; and the length of its write-ahead log.
fn stat(db: &Path) -> io::Result<(Digest, u64)> {
    let mut wal = db.as_os_str().to_owned();
    wal.push("-wal");
    let mut mark = Vec::new();
    for (file, needed) in [(db.as_os_str(), true), (wal.as_os_str(), false)] {
        match std::fs::metadata(file) {
            Ok(m) => mark.extend([m.ino(), m.len(), m.mtime() as u64, m.mtime_nsec() as u64]),
            Err(e) if needed || e.kind() != io::ErrorKind::NotFound => return Err(e),
            Err(_) => mark.extend([0; 4]),
        }
    }
    let wal = mark[5];
    let bytes: Vec<u8> = mark.iter().flat_map(|n| n.to_le_bytes()).collect();
    Ok((Digest::of(&bytes), wal))
}

/// A read-only connection to `db`: immutable when nothing is in its log.
fn connect(db: &Path, immutable: bool) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_URI;
    let mut uri = String::from("file:");
    for c in db.to_string_lossy().chars() {
        match c {
            '%' | '?' | '#' => uri.push_str(&format!("%{:02X}", c as u32)),
            c => uri.push(c),
        }
    }
    if immutable {
        uri.push_str("?immutable=1");
    }
    let conn = Connection::open_with_flags(uri, flags)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(conn)
}

/// Which of the two layers `conn` has, and the table of its sessions.
fn layers(conn: &Connection) -> rusqlite::Result<(bool, bool, &'static str)> {
    let mut tables = BTreeSet::new();
    let mut names = conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?;
    for name in names.query_map([], |row| row.get::<_, String>(0))? {
        tables.insert(name?);
    }
    let has = |names: &[&str]| names.iter().all(|n| tables.contains(*n));
    let sessions = if has(&["session_v2"]) {
        "session_v2"
    } else {
        "session"
    };
    Ok((
        has(&["message", "part", "session"]),
        has(&["session_message", sessions]),
        sessions,
    ))
}

/// Each session's mark: its messages' count and latest update, by layer.
fn marks(conn: &Connection, db: &Path) -> rusqlite::Result<BTreeMap<String, Digest>> {
    let (legacy, v2, _) = layers(conn)?;
    let mut counts: BTreeMap<String, [i64; 4]> = BTreeMap::new();
    for (table, at, has) in [("message", 0, legacy), ("session_message", 2, v2)] {
        if !has {
            continue;
        }
        let sql = format!(
            "SELECT session_id, count(*), max(time_updated) FROM {table} GROUP BY session_id"
        );
        let mut rows = conn.prepare(&sql)?;
        let rows = rows.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?)))?;
        for row in rows {
            let (session, n, latest) = row?;
            let mark = counts.entry(session).or_default();
            mark[at] = n;
            mark[at + 1] = latest;
        }
    }
    let path = db.as_os_str().as_encoded_bytes();
    Ok((counts.into_iter())
        .map(|(session, mark)| {
            let mut bytes = path.to_vec();
            bytes.extend(session.as_bytes());
            bytes.extend(mark.iter().flat_map(|n| n.to_le_bytes()));
            (session, Digest::of(&bytes))
        })
        .collect())
}

/// The prompts agents gave `spin-out`, the tool that starts a session
/// with one as its first message, in `conn`: a `tool` part's
/// `state.input.prompt` in the older layer, a `tool` item's in an
/// assistant message's `content` in the newer.
fn prompts(conn: &Connection) -> rusqlite::Result<Prompts> {
    let (legacy, v2, _) = layers(conn)?;
    let mut sql = Vec::new();
    if legacy {
        sql.push(
            "SELECT time_created, json_extract(data, '$.tool'), json_extract(data, '$.state.input.prompt') FROM part
             WHERE data LIKE '%\"prompt\"%' AND json_valid(data) AND json_extract(data, '$.type') = 'tool'
             AND json_extract(data, '$.tool') = 'spin-out'",
        );
    }
    if v2 {
        sql.push(
            "SELECT m.time_created, json_extract(c.value, '$.name'), json_extract(c.value, '$.state.input.prompt')
             FROM session_message m, json_each(m.data, '$.content') c
             WHERE m.type = 'assistant' AND m.data LIKE '%\"prompt\"%' AND json_valid(m.data)
             AND json_extract(c.value, '$.type') = 'tool' AND json_extract(c.value, '$.name') = 'spin-out'",
        );
    }
    let mut found = Prompts::new();
    for sql in sql {
        let mut rows = conn.prepare(sql)?;
        let rows = rows.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, rusqlite::types::Value>(1)?,
                r.get::<_, rusqlite::types::Value>(2)?,
            ))
        })?;
        for row in rows {
            use rusqlite::types::Value::Text;
            let (at, Text(tool), Text(prompt)) = row? else {
                continue;
            };
            let given = (found.entry(Digest::of(prompt.as_bytes()))).or_insert((at, tool.clone()));
            if at < given.0 {
                *given = (at, tool);
            }
        }
    }
    Ok(found)
}

/// A session's user messages as lines, read in one transaction: as of one
/// moment, so a message and parts OpenCode wrote together are read together.
fn render(conn: &Connection, session: &str, prompts: &Prompts) -> rusqlite::Result<Vec<u8>> {
    let _snapshot = conn.unchecked_transaction()?;
    let (legacy, v2, table) = layers(conn)?;
    // A session is read from the newer table if it is there, the older if
    // not; its permission from the older if it is there, which alone keeps
    // the mark `opencode run` gives. One in neither cannot say whether it
    // is a sub-agent's, so it is not read.
    let row = |table: &str| {
        conn.query_row(
            &format!(
                "SELECT parent_id, directory, time_created, permission FROM {table} WHERE id = ?1"
            ),
            [session],
            |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            },
        )
        .optional()
    };
    let newer = row(table)?;
    let older = if table == "session" {
        None
    } else {
        row("session")?
    };
    let Some((parent, directory, created, permission)) = newer.or(older.clone()) else {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    };
    let permission = older.map_or(permission, |(.., older)| older);
    let data = |text: Option<String>| {
        text.and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null)
    };
    let about = json!({
        "parent": parent,
        "directory": directory,
        "created": created,
        "permission": data(permission),
    });
    // By id, so a message in both layers is one line.
    let mut lines: BTreeMap<String, (i64, Value)> = BTreeMap::new();
    if legacy {
        let mut messages = conn.prepare(
            "SELECT id, time_created, data FROM message WHERE session_id = ?1 ORDER BY time_created, id",
        )?;
        let mut parts = conn.prepare("SELECT data FROM part WHERE message_id = ?1 ORDER BY id")?;
        let rows = messages.query_map([session], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        for row in rows {
            let (id, at, text): (String, i64, String) = row?;
            let message = data(Some(text));
            let role = &message["role"];
            if role.as_str().is_some_and(|r| r != "user") {
                continue;
            }
            let parts = (parts.query_map([&id], |r| r.get::<_, String>(0))?)
                .map(|p| {
                    p.map(|p| {
                        let p = data(Some(p));
                        json!({"type": p["type"], "text": p["text"], "synthetic": p["synthetic"], "ignored": p["ignored"]})
                    })
                })
                .collect::<rusqlite::Result<Vec<Value>>>()?;
            let line = json!({"layer": "message", "id": id, "created": message["time"]["created"], "role": role, "parts": parts, "session": about});
            lines.insert(id, (at, line));
        }
    }
    if v2 {
        let mut rows = conn.prepare(
            "SELECT id, time_created, data FROM session_message WHERE session_id = ?1 AND type = 'user' ORDER BY time_created, id",
        )?;
        let rows = rows.query_map([session], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        for row in rows {
            let (id, at, text): (String, i64, String) = row?;
            let message = data(Some(text));
            let line = json!({"layer": "session_message", "id": id, "created": message["time"]["created"], "text": message["text"], "session": about});
            lines.entry(id).or_insert((at, line));
        }
    }
    let mut lines: Vec<(i64, String, Value)> = (lines.into_iter())
        .map(|(id, (at, line))| (at, id, line))
        .collect();
    lines.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    // The session's first message, or a text part of it, that is a prompt
    // an agent's tool started the session with, given before it was
    // created: marked with the tool's name.
    if let Some((_, _, first)) = lines.first_mut() {
        let at = first["created"].as_i64();
        let given = |text: &Value| {
            let given = text
                .as_str()
                .and_then(|t| prompts.get(&Digest::of(t.as_bytes())));
            match (given, at) {
                (Some((when, tool)), Some(at)) if *when <= at => Some(json!(tool)),
                _ => None,
            }
        };
        if let Some(tool) = given(&first["text"]) {
            first["prompt"] = tool;
        }
        if let Some(parts) = first.get_mut("parts").and_then(Value::as_array_mut) {
            for part in parts {
                if let Some(tool) = given(&part["text"]) {
                    part["prompt"] = tool;
                }
            }
        }
    }
    let mut bytes = Vec::new();
    for (_, _, line) in &lines {
        bytes.extend(line.to_string().into_bytes());
        bytes.push(b'\n');
    }
    Ok(bytes)
}

#[derive(Deserialize)]
struct Entry {
    layer: String,
    id: String,
    created: Option<i64>,
    role: Option<String>,
    text: Option<String>,
    prompt: Option<String>,
    #[serde(default)]
    parts: Vec<Part>,
    session: Session,
}

#[derive(Deserialize)]
struct Session {
    parent: Option<String>,
    directory: Option<String>,
    created: Option<i64>,
    permission: Option<Vec<Rule>>,
}

#[derive(Deserialize)]
struct Rule {
    permission: Option<String>,
    action: Option<String>,
}

#[derive(Deserialize)]
struct Part {
    #[serde(rename = "type")]
    kind: Option<String>,
    text: Option<String>,
    synthetic: Option<bool>,
    ignored: Option<bool>,
    prompt: Option<String>,
}

/// What one rendered line is, given his command templates.
pub fn line(bytes: &[u8], templates: &[String]) -> Result<His, Not> {
    let entry: Entry = serde_json::from_slice(bytes).map_err(|_| Not::Unparsed)?;
    let session = &entry.session;
    let (text, prompt) = match entry.layer.as_str() {
        "message" => message(&entry)?,
        "session_message" => (entry.text.unwrap_or_default(), entry.prompt),
        _ => return Err(Not::Unparsed),
    };
    let whose = whose(session, prompt);
    if text.is_empty() {
        return Err(Not::NoText);
    }
    let text = match (templates.iter()).find_map(|template| typed(template, &text)) {
        Some(Some(args)) => args,
        Some(None) => return Err(Not::Origin("a command's template".into())),
        None => text,
    };
    let at = entry.created.ok_or(Not::Time)?;
    Ok(His {
        at: Timestamp(at),
        entry: entry.id,
        session: None,
        cwd: session.directory.clone(),
        text,
        copy: session.created.is_some_and(|created| at < created),
        whose,
    })
}

/// Whose a send in `session` is, where `prompt` names the tool an agent
/// gave its words to start the session with.
fn whose(session: &Session, prompt: Option<String>) -> Whose {
    let whose = |who, evidence: &str| Whose {
        who,
        evidence: evidence.into(),
    };
    if let Some(tool) = prompt {
        let evidence = format!("the prompt an agent gave `{tool}` to start its session with");
        return whose(Who::Agent, &evidence);
    }
    if let Some(parent) = &session.parent {
        return whose(Who::Agent, &format!("a sub-agent's session, of {parent}"));
    }
    let run = (session.permission.iter().flatten()).any(|rule| {
        rule.permission.as_deref() == Some("question") && rule.action.as_deref() == Some("deny")
    });
    if run {
        return whose(
            Who::Program("opencode run".into()),
            "its session's permission denies `question`, as `opencode run` sets it",
        );
    }
    let directory = session.directory.as_deref().unwrap_or_default();
    if directory == "/tmp" || directory.starts_with("/tmp/") {
        return whose(
            Who::Unknown,
            "its session ran in /tmp, where programs and agents run OpenCode",
        );
    }
    Whose::default()
}

/// A command's template as OpenCode reads it from a `*.md` file: what
/// follows its front matter.
pub fn template(file: &str) -> String {
    let body = (file.strip_prefix("---\n"))
        .and_then(|rest| rest.split_once("\n---\n").map(|(_, body)| body));
    body.unwrap_or(file).to_owned()
}

/// Whether `text` is `template` expanded as OpenCode expands it: `$ARGUMENTS`
/// replaced by his arguments, or with no placeholder his arguments added
/// after a blank line, and the whole trimmed. `Some(Some(arguments))` when
/// it is and they can be cut out, `Some(None)` when it is with none or
/// none that can be, `None` when it is not.
fn typed(template: &str, text: &str) -> Option<Option<String>> {
    let cut = |head: &str, tail: &str| -> Option<String> {
        let args = text.strip_prefix(head)?.strip_suffix(tail)?;
        Some(args.to_owned())
    };
    let numbered = (1..10).any(|n| template.contains(&format!("${n}")));
    if numbered || template.contains("!`") {
        let head = template
            .split(['$', '!'])
            .next()
            .unwrap_or_default()
            .trim_start();
        return (!head.trim().is_empty() && text.starts_with(head)).then_some(None);
    }
    let args = match template.split_once("$ARGUMENTS") {
        Some((head, tail)) => {
            let (head, tail) = (head.trim_start(), tail.trim_end());
            if head.trim().is_empty() && tail.trim().is_empty() {
                return None;
            }
            cut(head, tail)?
        }
        None if text == template.trim() => String::new(),
        None => cut(format!("{template}\n\n").trim_start(), "")?,
    };
    Some((!args.trim().is_empty()).then_some(args))
}

/// The typed text in a `message` layer's user message, and the tool an
/// agent gave it to, if it did.
fn message(entry: &Entry) -> Result<(String, Option<String>), Not> {
    match entry.role.as_deref() {
        Some("user") => {}
        Some(role) => return Err(Not::Type(role.to_owned())),
        None => return Err(Not::Unparsed),
    }
    let parts = &entry.parts;
    let kind = |p: &Part| p.kind.as_deref().unwrap_or_default().to_owned();
    if let Some(part) =
        (parts.iter()).find(|p| matches!(kind(p).as_str(), "compaction" | "subtask"))
    {
        return Err(Not::Origin(kind(part)));
    }
    let texts = || parts.iter().filter(|p| kind(p) == "text");
    let typed = || {
        texts()
            .filter(|p| p.synthetic != Some(true) && p.ignored != Some(true))
            .filter(|p| p.text.as_deref().is_some_and(|t| !t.is_empty()))
    };
    let his: Vec<&str> = typed()
        .filter(|p| p.prompt.is_none())
        .filter_map(|p| p.text.as_deref())
        .collect();
    if his.is_empty() {
        if let Some(part) = typed().find(|p| p.prompt.is_some()) {
            let text = part.text.clone().unwrap_or_default();
            return Ok((text, part.prompt.clone()));
        }
        if texts().any(|p| p.synthetic == Some(true)) {
            return Err(Not::Origin("synthetic".into()));
        }
        if texts().any(|p| p.ignored == Some(true)) {
            return Err(Not::Origin("ignored".into()));
        }
    }
    Ok((his.join("\n"), None))
}
