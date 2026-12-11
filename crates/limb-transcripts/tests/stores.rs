#![allow(clippy::unwrap_used, clippy::panic)]

//! Each store read through the seam the importer reads it by: what it
//! takes as Max's words, byte for byte, and what it tells apart as not
//! his, from real-shaped records with nothing private in them.

use std::path::{Path, PathBuf};

use harness_limb_transcripts::store::{Copies, His, Not, Store};
use rusqlite::Connection;

/// His words in the fixtures: what must come back byte for byte.
const HIS: &str = "Keep the plan short —\n  and quote me exactly: «café» 🌿  ";

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn store(config: serde_json::Value) -> Box<dyn Store> {
    let mut stores = harness_limb_transcripts::stores(&config.to_string()).unwrap();
    assert_eq!(stores.len(), 1);
    stores.remove(0)
}

/// Every line of every copy of every session, read as the importer reads
/// it: by session, the result of each line.
fn read(store: &mut dyn Store) -> Vec<(String, Result<His, Not>)> {
    let (sessions, unreachable) = store.sessions();
    assert_eq!(unreachable, Vec::<String>::new());
    let mut copies = Copies::default();
    let mut lines = Vec::new();
    for (session, found) in sessions {
        let (copy, diverged) = copies.pick(store, &session, found).unwrap();
        assert!(diverged.is_empty());
        let body = store.open(&session, &copy).unwrap();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut body.from(0).unwrap(), &mut bytes).unwrap();
        for line in bytes.split_inclusive(|b| *b == b'\n') {
            lines.push((session.clone(), store.line(line)));
        }
    }
    lines
}

/// The fixture's line for `case`.
fn claude_case(case: &str) -> Vec<u8> {
    let fixture = include_bytes!("../fixtures/claude-code.jsonl");
    let tag = format!("\"fixture\": \"{case}\"");
    (fixture.split(|b| *b == b'\n'))
        .find(|l| String::from_utf8_lossy(l).contains(&tag))
        .unwrap_or_else(|| panic!("no fixture {case}"))
        .to_vec()
}

#[test]
fn claude_code_takes_his_words_verbatim_with_when_where_and_which_entry() {
    let his = harness_limb_transcripts::claude::line(&claude_case("human-text")).unwrap();
    assert_eq!(his.text, HIS);
    assert_eq!(his.entry, "11111111-1111-4111-8111-111111111111");
    assert_eq!(his.cwd.as_deref(), Some("/home/max/project"));
    // 2026-10-15T04:01:16.512Z
    assert_eq!(his.at.0, 1_792_036_876_512);
}

#[test]
fn claude_code_his_words_in_each_shape() {
    let text = |case| harness_limb_transcripts::claude::line(&claude_case(case)).map(|h| h.text);
    assert_eq!(text("human-text"), Ok(HIS.into()));
    // His block beside an injected `<system-reminder>`: only his.
    assert_eq!(text("human-blocks"), Ok("TEXT".into()));
    // Sent while the agent worked: a queued command.
    assert_eq!(text("queued-human"), Ok(HIS.into()));
    // `/compact keep the plan`: his arguments.
    assert_eq!(text("command-args"), Ok("keep the plan".into()));
}

#[test]
fn claude_code_tells_apart_what_is_not_his() {
    let none = || Not::Origin("none".into());
    let cases = [
        ("command-noargs", none()),
        ("sidechain", Not::Sidechain),
        ("tool-result", none()),
        ("meta", none()),
        ("compact-summary", Not::Origin("plugin".into())),
        ("no-origin-prompt", none()),
        ("interrupted", none()),
        ("origin-peer", Not::Origin("peer".into())),
        ("origin-plugin", Not::Origin("plugin".into())),
        (
            "origin-task-notification",
            Not::Origin("task-notification".into()),
        ),
        ("queued-peer", Not::Origin("peer".into())),
        (
            "queued-task-notification",
            Not::Origin("task-notification".into()),
        ),
        ("queue-enqueue", Not::Type("queue-operation".into())),
        ("queue-dequeue", Not::Type("queue-operation".into())),
        ("queue-remove", Not::Type("queue-operation".into())),
        ("assistant", Not::Type("assistant".into())),
        ("bad-time", Not::Time),
        ("human-no-text", Not::NoText),
    ];
    for (case, not) in cases {
        let got = harness_limb_transcripts::claude::line(&claude_case(case));
        assert_eq!(got.map(|h| h.text), Err(not), "{case}");
    }
    // A line torn by a crash: NULs, then the end of another entry.
    let fixture = include_bytes!("../fixtures/claude-code.jsonl");
    let torn = fixture
        .split(|b| *b == b'\n')
        .find(|l| l.starts_with(&[0]))
        .unwrap();
    assert_eq!(
        harness_limb_transcripts::claude::line(torn),
        Err(Not::Unparsed)
    );
}

/// A transcript of one session: its id, and the lines of `case`s.
fn transcript(dir: &Path, project: &str, id: &str, cases: &[&str]) -> PathBuf {
    let dir = dir.join(project);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{id}.jsonl"));
    let mut bytes = Vec::new();
    for case in cases {
        bytes.extend(claude_case(case));
        bytes.push(b'\n');
    }
    std::fs::write(&path, bytes).unwrap();
    path
}

const A: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const B: &str = "bbbbbbbb-0000-4000-8000-000000000002";
const C: &str = "cccccccc-0000-4000-8000-000000000003";

#[test]
fn claude_code_reads_each_session_once_across_live_and_mirror() {
    let dir = scratch("claude-copies");
    let (live, mirror) = (dir.join("projects"), dir.join("archive"));
    let a = transcript(&live, "-home-max-project", A, &["human-text", "assistant"]);
    // The mirror holds A as a hard link, a B the live store has deleted,
    // and an older copy of A, a prefix of it, under a dated directory.
    let mirrored = mirror.join("current/-home-max-project");
    std::fs::create_dir_all(&mirrored).unwrap();
    std::fs::hard_link(&a, mirrored.join(format!("{A}.jsonl"))).unwrap();
    transcript(
        &mirror.join("current"),
        "-home-max-other",
        B,
        &["queued-human"],
    );
    transcript(
        &mirror.join("superseded/2026-12-02"),
        "-home-max-project",
        A,
        &["human-text"],
    );
    // A sub-agent's transcript is never read.
    let sub = live.join(format!("-home-max-project/{A}/subagents"));
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join(format!("{C}.jsonl")), claude_case("human-text")).unwrap();

    let before = std::fs::read(&a).unwrap();
    let mut claude = store(serde_json::json!({"projects": [live, mirror]}));
    let lines = read(claude.as_mut());
    let his: Vec<_> = (lines.iter())
        .filter_map(|(s, l)| l.as_ref().ok().map(|h| (s.as_str(), h.text.as_str())))
        .collect();
    assert_eq!(his, [(A, HIS), (B, HIS)]);
    assert_eq!(
        std::fs::read(&a).unwrap(),
        before,
        "the source is never altered"
    );
}

#[test]
fn claude_code_reads_a_rewritten_copy_beside_the_longest() {
    let dir = scratch("claude-diverged");
    let live = dir.join("projects");
    let old = dir.join("superseded");
    transcript(&live, "p", A, &["human-text", "assistant", "assistant"]);
    // The older copy holds words the rewritten one dropped.
    transcript(&old, "p", A, &["queued-human"]);
    let mut claude = store(serde_json::json!({"projects": [live, old]}));
    let (sessions, _) = claude.sessions();
    let found = sessions[A].clone();
    let (read, diverged) = Copies::default().pick(claude.as_mut(), A, found).unwrap();
    assert!(read.path.starts_with(&live));
    assert_eq!(diverged.len(), 1);
    assert!(diverged[0].path.starts_with(&old));
}

/// An OpenCode database with both layers, as OpenCode lays them out.
fn opencode_db(path: &Path) -> Connection {
    let db = Connection::open(path).unwrap();
    db.execute_batch(
        "CREATE TABLE session (id text PRIMARY KEY, parent_id text, directory text NOT NULL);
         CREATE TABLE session_v2 (id text PRIMARY KEY, parent_id text, directory text NOT NULL);
         CREATE TABLE message (id text PRIMARY KEY, session_id text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
         CREATE TABLE part (id text PRIMARY KEY, message_id text NOT NULL, session_id text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
         CREATE TABLE session_message (id text PRIMARY KEY, session_id text NOT NULL, type text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL, seq integer NOT NULL);",
    )
    .unwrap();
    db
}

fn session(db: &Connection, id: &str, parent: Option<&str>) {
    for table in ["session", "session_v2"] {
        db.execute(
            &format!("INSERT INTO {table} VALUES (?1, ?2, '/home/max/boat')"),
            (id, parent),
        )
        .unwrap();
    }
}

/// A user message in the `message` layer with its parts' data.
fn message(db: &Connection, session: &str, id: &str, at: i64, parts: &[serde_json::Value]) {
    let data = serde_json::json!({"role": "user", "time": {"created": at}, "agent": "build", "model": {"providerID": "anthropic", "modelID": "claude"}});
    db.execute(
        "INSERT INTO message VALUES (?1, ?2, ?3, ?3, ?4)",
        (id, session, at, data.to_string()),
    )
    .unwrap();
    for (i, part) in parts.iter().enumerate() {
        db.execute(
            "INSERT INTO part VALUES (?1, ?2, ?3, ?4, ?4, ?5)",
            (format!("prt_{id}_{i}"), id, session, at, part.to_string()),
        )
        .unwrap();
    }
}

/// A row of the `session_message` layer.
fn row(db: &Connection, session: &str, id: &str, kind: &str, at: i64, text: &str) {
    let data =
        serde_json::json!({"time": {"created": at}, "text": text, "files": [], "agents": []});
    db.execute(
        "INSERT INTO session_message VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?4)",
        (id, session, kind, at, data.to_string()),
    )
    .unwrap();
}

#[test]
fn opencode_takes_his_words_and_tells_apart_what_is_not_his() {
    use serde_json::json;
    let dir = scratch("opencode");
    let db = opencode_db(&dir.join("opencode.db"));
    let (root, sub) = ("ses_root", "ses_sub");
    session(&db, root, None);
    session(&db, sub, Some(root));
    let text = |t: &str| json!({"type": "text", "text": t});
    message(&db, root, "msg_01", 1_000, &[text(HIS)]);
    // An `@` mention: his text, the file, and OpenCode's read of it.
    message(
        &db,
        root,
        "msg_02",
        2_000,
        &[
            text("Look at @notes.md"),
            json!({"type": "file", "mime": "text/plain", "filename": "notes.md", "url": "file:///home/max/boat/notes.md"}),
            json!({"type": "text", "synthetic": true, "text": "Called the Read tool with the following input: {}"}),
        ],
    );
    message(
        &db,
        root,
        "msg_03",
        3_000,
        &[
            json!({"type": "text", "synthetic": true, "text": "Continue if you have next steps", "metadata": {"compaction_continue": true}}),
        ],
    );
    message(
        &db,
        root,
        "msg_04",
        4_000,
        &[json!({"type": "text", "ignored": true, "text": "Recovery window complete."})],
    );
    message(
        &db,
        root,
        "msg_05",
        5_000,
        &[json!({"type": "compaction", "auto": true})],
    );
    message(
        &db,
        root,
        "msg_06",
        6_000,
        &[
            json!({"type": "subtask", "prompt": "You are a code reviewer.", "description": "review", "agent": "review", "command": "review"}),
        ],
    );
    message(
        &db,
        root,
        "msg_07",
        7_000,
        &[
            json!({"type": "file", "mime": "image/png", "filename": "shot.png", "url": "data:image/png;base64,AAAA"}),
        ],
    );
    message(
        &db,
        sub,
        "msg_08",
        8_000,
        &[text("You are a sub-agent. Say hi.")],
    );
    // The same message in both layers is read once.
    row(&db, root, "msg_01", "user", 1_001, HIS);
    // The newer layer alone, and its rows that are not his.
    row(&db, root, "msg_09", "user", 9_000, "and one more thing");
    row(&db, root, "msg_10", "synthetic", 10_000, "<instructions>");
    drop(db);

    let mut opencode = store(json!({"opencode": [dir]}));
    let results: Vec<_> = read(opencode.as_mut())
        .into_iter()
        .map(|(_, r)| r.map(|h| (h.entry, h.at.0, h.cwd, h.text)))
        .collect();
    let his = |id: &str, at, t: &str| {
        Ok((
            id.to_owned(),
            at,
            Some("/home/max/boat".to_owned()),
            t.to_owned(),
        ))
    };
    assert_eq!(
        results,
        [
            his("msg_01", 1_000, HIS),
            his("msg_02", 2_000, "Look at @notes.md"),
            Err(Not::Origin("synthetic".into())),
            Err(Not::Origin("ignored".into())),
            Err(Not::Origin("compaction".into())),
            Err(Not::Origin("subtask".into())),
            Err(Not::NoText),
            his("msg_09", 9_000, "and one more thing"),
            Err(Not::Sidechain),
        ]
    );
}

#[test]
fn opencode_lines_only_grow_as_a_session_goes_on() {
    use serde_json::json;
    let dir = scratch("opencode-grow");
    let path = dir.join("opencode.db");
    let db = opencode_db(&path);
    session(&db, "ses_a", None);
    message(
        &db,
        "ses_a",
        "msg_01",
        1_000,
        &[json!({"type": "text", "text": "first"})],
    );
    let mut opencode = store(json!({"opencode": [path]}));
    let open = |store: &mut dyn Store| {
        let (sessions, _) = store.sessions();
        let copy = sessions["ses_a"][0].clone();
        let mut bytes = Vec::new();
        let body = store.open("ses_a", &copy).unwrap();
        std::io::Read::read_to_end(&mut body.from(0).unwrap(), &mut bytes).unwrap();
        (copy.mark, bytes)
    };
    let (mark, before) = open(opencode.as_mut());
    row(&db, "ses_a", "msg_02", "user", 2_000, "second");
    let (moved, after) = open(opencode.as_mut());
    assert_ne!(mark, moved);
    assert!(after.starts_with(&before) && after.len() > before.len());
}

#[test]
fn opencode_refuses_a_session_it_cannot_place() {
    use serde_json::json;
    let dir = scratch("opencode-orphan");
    let path = dir.join("opencode.db");
    let db = opencode_db(&path);
    // Messages of a session with no row: it could be a sub-agent's.
    message(
        &db,
        "ses_gone",
        "msg_01",
        1_000,
        &[json!({"type": "text", "text": "You are a sub-agent."})],
    );
    drop(db);
    let mut opencode = store(json!({"opencode": [path]}));
    let (sessions, _) = opencode.sessions();
    let copy = sessions["ses_gone"][0].clone();
    let refused = opencode
        .open("ses_gone", &copy)
        .err()
        .map(|e| e.to_string());
    assert!(refused.is_some_and(|e| e.contains("ses_gone is in no session table")));
}
