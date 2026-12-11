//! Counts what the importer would make of every store on this machine,
//! reading each store through the same seam and rules, and writing
//! nothing anywhere:
//!
//!   transcripts-census [SETTINGS] [SAMPLE]
//!
//! SETTINGS is the set's offer settings as JSON (`{"projects": [...],
//! "opencode": [...]}`; empty for the usual places). Per store it prints
//! the sessions, their lines, Max's sends and the distinct sayings they
//! make, what was skipped by reason, the earliest and latest send, and the
//! copies that are not a prefix of the copy read, which are read as well,
//! with the sayings only they hold; then the sayings found in more than
//! one store. With SAMPLE, every
//! SAMPLE-th send is printed to stderr with where it is (copy, byte
//! offset, entry), for checking against its source by hand.

use std::collections::{BTreeMap, BTreeSet};
use std::io::BufRead;
use std::process::ExitCode;

use harness_limb_transcripts::store::{Body, Copies, Copy, His, Not, Store};

/// A send as the record keys it: when, and its words.
type Saying = (i64, String);

#[derive(Default)]
struct Census {
    sessions: u64,
    copies: u64,
    lines: u64,
    his: u64,
    sayings: BTreeSet<Saying>,
    not: BTreeMap<Not, u64>,
    errors: Vec<String>,
    diverged: Vec<(String, u64)>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let config = args.first().map_or("", String::as_str);
    let every: u64 = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(0);
    let mut stores = match harness_limb_transcripts::stores(config) {
        Ok(stores) => stores,
        Err(e) => {
            eprintln!("transcripts-census: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut seen: BTreeMap<Saying, BTreeSet<&'static str>> = BTreeMap::new();
    let mut nth = 0;
    for store in &mut stores {
        let census = count(store.as_mut(), every, &mut nth);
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

fn count(store: &mut dyn Store, every: u64, nth: &mut u64) -> Census {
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
        let read = sends(store, &session, &copy, &mut census, every, nth);
        let Ok(read) = read else {
            continue;
        };
        for other in diverged {
            let Ok(theirs) = sends(store, &session, &other, &mut census, every, nth) else {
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
    every: u64,
    nth: &mut u64,
) -> Result<BTreeSet<Saying>, ()> {
    let body = store.open(session, copy).map_err(|e| {
        census.errors.push(format!("{}: {e}", copy.path.display()));
    })?;
    let mut sayings = BTreeSet::new();
    let mut lines = body
        .from(0)
        .map_err(|e| census.errors.push(e.to_string()))?;
    let mut at = 0u64;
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
        match store.line(&line) {
            Ok(His {
                at: when,
                entry,
                text,
                ..
            }) => {
                census.his += 1;
                if every > 0 {
                    *nth += 1;
                    if (*nth).is_multiple_of(every) {
                        let shown: String = text.chars().take(100).collect();
                        let file = match body {
                            Body::File(_) => copy.path.display().to_string(),
                            Body::Bytes(_) => format!("{} session {session}", copy.path.display()),
                        };
                        eprintln!("{} {file} @{at} {entry} {} {shown:?}", store.tool(), when.0);
                    }
                }
                sayings.insert((when.0, text));
            }
            Err(not) => *census.not.entry(not).or_default() += 1,
        }
        at += n as u64;
    }
    census.sayings.extend(sayings.iter().cloned());
    Ok(sayings)
}

fn report(tool: &str, c: &Census) {
    let when = |ms: Option<&Saying>| ms.map_or("-".to_owned(), |(ms, _)| (ms / 1000).to_string());
    println!("{tool}:");
    println!(
        "  sessions {}, copies {}, lines {}",
        c.sessions, c.copies, c.lines
    );
    println!(
        "  his sends {}, distinct sayings {}, earliest {} latest {} (unix seconds)",
        c.his,
        c.sayings.len(),
        when(c.sayings.first()),
        when(c.sayings.last())
    );
    let skipped: u64 = c.not.values().sum();
    println!(
        "  skipped {skipped} (lines = his + skipped: {})",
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
