//! Counts what the importer would make of every store on this machine,
//! reading each store through the same seam and rules, and writing
//! nothing anywhere:
//!
//!   transcripts-census SETTINGS [lines]
//!
//! SETTINGS is the set's offer settings as JSON (`{"projects": [...],
//! "opencode": [...]}`). Per store it prints
//! the sessions, their lines, the sends and the distinct sayings they
//! make, the sends by whose the store says they are (the record judges
//! further, across sessions), what was skipped by reason, the earliest and latest send, and the
//! copies that are not a prefix of the copy read, which are read as well,
//! with the sayings only they hold; then the sayings found in more than
//! one store. With `lines`, every line that is a send or is left out for
//! anything but its type is printed to stderr as JSON, never with its
//! words: its store, copy, session, line number and entry id, and what
//! the importer made of it. A sample drawn from them can be judged against
//! the sources by someone who has not read these rules.

use std::collections::{BTreeMap, BTreeSet};
use std::io::BufRead;
use std::process::ExitCode;

use harness_core::words::Who;
use harness_limb_transcripts::store::{Copies, Copy, His, Not, Store};

/// A send as the record keys it: when, and its words.
type Saying = (i64, String);

#[derive(Default)]
struct Census {
    sessions: u64,
    copies: u64,
    lines: u64,
    his: u64,
    /// Sends marked as copies, and the sayings with a place not a copy.
    copied: u64,
    typed: BTreeSet<Saying>,
    sayings: BTreeSet<Saying>,
    /// Sends by whose the store says they are.
    whose: BTreeMap<String, u64>,
    not: BTreeMap<Not, u64>,
    errors: Vec<String>,
    diverged: Vec<(String, u64)>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let config = args.first().map_or("", String::as_str);
    let lines = args.get(1).is_some_and(|a| a == "lines");
    let mut stores = match harness_limb_transcripts::stores(config) {
        Ok(stores) => stores,
        Err(e) => {
            eprintln!("transcripts-census: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut seen: BTreeMap<Saying, BTreeSet<&'static str>> = BTreeMap::new();
    for store in &mut stores {
        let census = count(store.as_mut(), lines);
        let tool = store.tool();
        for saying in &census.sayings {
            seen.entry(saying.clone()).or_default().insert(tool);
        }
        report(tool, &census);
    }
    let shared = seen.values().filter(|tools| tools.len() > 1).count();
    println!("sayings in more than one store: {shared}");
    ExitCode::SUCCESS
}

fn count(store: &mut dyn Store, lines: bool) -> Census {
    let mut census = Census::default();
    let (sessions, unreachable) = store.sessions();
    census.errors.extend(unreachable);
    let mut copies = Copies::default();
    for (session, found) in sessions {
        census.sessions += 1;
        census.copies += found.len() as u64;
        let (copy, diverged) = match copies.pick(store, &session, found.clone()) {
            Ok(picked) => picked,
            Err(e) => {
                census.errors.push(format!("{session}: {e}"));
                continue;
            }
        };
        let read = sends(store, &session, &copy, &mut census, lines);
        let Ok(read) = read else {
            continue;
        };
        for other in diverged {
            let Ok(theirs) = sends(store, &session, &other, &mut census, lines) else {
                continue;
            };
            let only = theirs.difference(&read).count() as u64;
            census
                .diverged
                .push((format!("{} ({session})", other.path.display()), only));
        }
    }
    census
}

/// Read one copy's lines into the census; its sayings.
fn sends(
    store: &mut dyn Store,
    session: &str,
    copy: &Copy,
    census: &mut Census,
    show: bool,
) -> Result<BTreeSet<Saying>, ()> {
    let body = store.open(session, copy).map_err(|e| {
        census.errors.push(format!("{}: {e}", copy.path.display()));
    })?;
    let mut sayings = BTreeSet::new();
    let began = (body.from(0).ok()).and_then(|mut head| store.begun(&mut *head));
    let mut lines = body
        .from(0)
        .map_err(|e| census.errors.push(e.to_string()))?;
    let mut number = 0u64;
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = match lines.read_until(b'\n', &mut line) {
            Ok(n) => n,
            Err(e) => {
                census.errors.push(format!("{}: {e}", copy.path.display()));
                break;
            }
        };
        if n == 0 || line.last() != Some(&b'\n') {
            break;
        }
        census.lines += 1;
        number += 1;
        let made = store.line(&line, began);
        if show && !matches!(made, Err(Not::Type(_))) {
            let entry = serde_json::from_slice::<serde_json::Value>(&line).ok();
            let entry = entry.as_ref().and_then(|v| v.get("uuid").or(v.get("id")));
            let verdict = match &made {
                Ok(his) => format!(
                    "{}, placed in {}{}",
                    who(&his.whose.who),
                    his.session.as_deref().unwrap_or(session),
                    if his.copy { " as a copy" } else { "" }
                ),
                Err(not) => not.to_string(),
            };
            let line = serde_json::json!({
                "store": store.tool(),
                "copy": copy.path,
                "session": session,
                "line": number,
                "entry": entry,
                "verdict": verdict,
            });
            eprintln!("{line}");
        }
        match made {
            Ok(His {
                at,
                text,
                copy,
                whose,
                ..
            }) => {
                census.his += 1;
                *census.whose.entry(who(&whose.who).into()).or_default() += 1;
                if copy {
                    census.copied += 1;
                } else {
                    census.typed.insert((at.0, text.clone()));
                }
                sayings.insert((at.0, text));
            }
            Err(not) => *census.not.entry(not).or_default() += 1,
        }
    }
    census.sayings.extend(sayings.iter().cloned());
    Ok(sayings)
}

/// Who, in a word.
fn who(who: &Who) -> &'static str {
    match who {
        Who::Max => "his",
        Who::Program(_) => "a program's",
        Who::Agent => "an agent's",
        Who::Unknown => "not known",
    }
}

fn report(tool: &str, c: &Census) {
    let when = |ms: Option<&Saying>| ms.map_or("-".to_owned(), |(ms, _)| (ms / 1000).to_string());
    println!("{tool}:");
    println!(
        "  sessions {}, copies {}, lines {}",
        c.sessions, c.copies, c.lines
    );
    println!(
        "  sends {}, distinct sayings {}, earliest {} latest {} (unix seconds)",
        c.his,
        c.sayings.len(),
        when(c.sayings.first()),
        when(c.sayings.last())
    );
    println!(
        "  of the sends, copies {}; sayings whose only places are copies {}",
        c.copied,
        c.sayings.difference(&c.typed).count()
    );
    let whose: Vec<String> = (c.whose.iter())
        .map(|(who, n)| format!("{who} {n}"))
        .collect();
    println!("  sends by whose the store says: {}", whose.join(", "));
    let skipped: u64 = c.not.values().sum();
    println!(
        "  skipped {skipped} (lines = sends + skipped: {})",
        c.lines == c.his + skipped
    );
    for (why, n) in &c.not {
        println!(
            "    {n:>7}  {why}{}",
            if why.lost() { "  (lost)" } else { "" }
        );
    }
    println!(
        "  copies not a prefix of the copy read: {}",
        c.diverged.len()
    );
    for (path, only) in &c.diverged {
        println!("    {path}: {only} sayings only it holds");
    }
    println!("  could not read: {}", c.errors.len());
    for e in &c.errors {
        println!("    {e}");
    }
}
