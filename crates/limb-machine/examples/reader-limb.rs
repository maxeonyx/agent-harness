//! `harness-limb` with one more tool set, `reader`: a scripted reader of
//! outside sources, for demos. Its offer's config names the sources it
//! offers to read and a file; each line appended to the file is what one
//! pass of code reading a source would find, and the set states it:
//!
//!   {"reading": {"thing": "github.com/pr:octo-org/widgets#12", "says": {..Says..}, "changed_at": MS}}
//!   {"sweep": {"source": "github.com", "read": ["github.com/pr:octo-org/widgets#12"]}}
//!   {"sweep": {"source": "github.com", "unseen": {"SignedOut": "gh: Bad credentials"}}}
//!   {"sweep": {"source": "github.com", "read": [..], "withheld": [{"asked": "..", "count": 2, "why": ".."}]}}
//!   {"sweep": {"source": "github.com", "read": [..], "unread": {"github.com/pr:octo-org/widgets#13": "NotFound"}}}
//!   {"tail": {"log": "claude-code.HOST/session:0f1e2d3c", "said": [{"words": "..", "at": MS, "entry": ".."}]}}
//!
//! A reading's `says` is stated as given, so a line can carry bytes the
//! brain cannot parse as a [`harness_core::outside::Says`]. A `read` sweep confirms each thing at
//! the version of the newest reading this instance stated of it, taken or
//! not, as a real reader's pass finds the source's state. It states every
//! line, unlike a real reader, which states a reading only when it differs
//! from the version in the brain's watch row: so a demo can show the brain
//! skipping a restated one. A tail line states the watermark and the
//! sayings it passes in one batch.
//!
//! A brain meets it as its machine's limb with `--limbs DIR`, where
//! `DIR/harness-limb` is this example, and offers it with
//! `--offer 'reader={"reads": [{"source": "github.com", "every": 60000}], "inbox": PATH}'`.
//! `demos/outside-fold.sh` is how.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use harness_core::build::BuildId;
use harness_core::fact::{Batch, Fact};
use harness_core::id::{Digest, Timestamp, ValueId};
use harness_core::limb::{self, Offer};
use harness_core::outside::{self, Performer, Prefix, Reading, Sight, Source, Thing, Unseen};
use harness_core::value::Bytes;
use harness_core::words::{Place, Said};
use harness_limb::{Kind, Opening, Ran, Report, Running, ToolSet, Voice};
use serde::Deserialize;

const SETS: &[Kind] = &[
    Kind {
        name: harness_limb_workspace::WORKSPACE,
        open: harness_limb_workspace::open,
        check: harness_limb_workspace::check,
    },
    Kind {
        name: harness_limb_workspace::config::SET,
        open: harness_limb_workspace::config::open,
        check: harness_limb::carries_nothing,
    },
    Kind {
        name: "reader",
        open,
        check: harness_limb::carries_nothing,
    },
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    harness_limb::main(&args, SETS)
}

#[derive(Deserialize)]
struct Settings {
    reads: Vec<outside::Reads>,
    inbox: PathBuf,
}

/// One line of the inbox.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Line {
    Reading {
        thing: String,
        says: serde_json::Value,
        #[serde(default)]
        changed_at: Option<Timestamp>,
    },
    Sweep {
        source: Source,
        #[serde(default)]
        read: BTreeSet<String>,
        #[serde(default)]
        withheld: Vec<outside::Withheld>,
        /// Things asked for and not read, each with why.
        #[serde(default)]
        unread: BTreeMap<String, outside::Unread>,
        unseen: Option<Unseen>,
    },
    Tail {
        log: String,
        said: Vec<Words>,
    },
}

#[derive(Deserialize)]
struct Words {
    words: String,
    at: Timestamp,
    entry: String,
}

/// Opens the set and starts following its inbox. The limb's runtime holds
/// what it says until the limb has described itself, so its description,
/// which offers the source, comes first.
fn open(offer: &Offer, opening: &Opening) -> Result<Arc<dyn ToolSet>, String> {
    let settings: Settings =
        serde_json::from_str(&offer.config).map_err(|e| format!("its settings: {e}"))?;
    let exe = std::env::current_exe().map_err(|e| format!("its own executable: {e}"))?;
    let bytes = std::fs::read(&exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    let by = Performer::Code {
        name: "reader".into(),
        rules: 1,
        build: BuildId::of(&bytes),
    };
    let (inbox, state) = (settings.inbox, opening.state.clone());
    let voice = opening.voice.clone();
    std::thread::spawn(move || follow(&inbox, &state, &voice, &by));
    Ok(Arc::new(Reader {
        sight: Sight {
            reads: settings.reads,
        },
    }))
}

struct Reader {
    sight: Sight,
}

impl ToolSet for Reader {
    fn describe(&self) -> limb::ToolSet {
        limb::ToolSet {
            name: "reader".into(),
            instructions: Vec::new(),
            tools: Vec::new(),
            sight: self.sight.clone(),
        }
    }

    fn run(&self, _call: &Running<'_>, report: &mut Report) -> Ran {
        report.failed("The reader has no tools.").into()
    }
}

/// State each line appended to `inbox` for as long as the limb runs, from
/// where the last instance got to, with the versions it found: both kept
/// in the set's `state` directory, so a sweep after a restart confirms
/// what the last instance read. A line that does not parse is said on
/// stderr and skipped.
fn follow(inbox: &Path, state: &Path, voice: &Voice, by: &Performer) {
    let (mark, kept) = (state.join("read-to"), state.join("found.json"));
    let read = |m: &Path| std::fs::read_to_string(m).ok();
    let mut at: u64 = read(&mark).and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    let mut found: BTreeMap<Thing, ValueId> = read(&kept)
        .and_then(|s| serde_json::from_str::<Vec<(Thing, ValueId)>>(&s).ok())
        .map_or_else(BTreeMap::new, |pairs| pairs.into_iter().collect());
    loop {
        if let Ok(mut file) = std::fs::File::open(inbox)
            && file.seek(SeekFrom::Start(at)).is_ok()
        {
            let mut lines = BufReader::new(file);
            let mut line = String::new();
            while lines.read_line(&mut line).is_ok_and(|n| n > 0) && line.ends_with('\n') {
                at += line.len() as u64;
                match batch(&line, by, &mut found) {
                    Ok(batch) => voice.say(batch),
                    Err(why) => harness_runtime::errln!("reader: {}: {why}", line.trim_end()),
                }
                let pairs: Vec<_> = found.iter().collect();
                let pairs = serde_json::to_string(&pairs).unwrap_or_default();
                for (file, text) in [(&mark, at.to_string()), (&kept, pairs)] {
                    if let Err(why) = std::fs::write(file, text) {
                        harness_runtime::errln!("reader: {}: {why}", file.display());
                    }
                }
                line.clear();
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The batch one line states. `found` is the version of each thing's
/// newest reading stated.
fn batch(
    line: &str,
    by: &Performer,
    found: &mut BTreeMap<Thing, ValueId>,
) -> Result<Batch, String> {
    let by = by.clone();
    Ok(
        match serde_json::from_str(line).map_err(|e| e.to_string())? {
            Line::Reading {
                thing,
                says,
                changed_at,
            } => {
                let thing = parse(&thing)?;
                let bytes = serde_json::to_vec(&says).map_err(|e| e.to_string())?;
                let says = ValueId::of(&bytes);
                found.insert(thing.clone(), says);
                Batch {
                    facts: vec![Fact::Reading(Reading {
                        thing,
                        says,
                        changed_at,
                        by,
                    })],
                    values: vec![Bytes::from(bytes)],
                }
            }
            Line::Sweep {
                source,
                read,
                withheld,
                unread,
                unseen,
            } => {
                let outcome = match unseen {
                    Some(why) => outside::Outcome::Unseen(why),
                    None => outside::Outcome::Read {
                        unread: (unread.into_iter())
                            .map(|(t, why)| Ok((parse(&t)?, why)))
                            .collect::<Result<_, String>>()?,
                        withheld,
                        confirmed: (read.into_iter())
                            .map(|t| {
                                let t = parse(&t)?;
                                let version = *found.get(&t).ok_or(format!("{t} is unread"))?;
                                Ok((t, version))
                            })
                            .collect::<Result<_, String>>()?,
                    },
                };
                Batch {
                    facts: vec![Fact::Sweep(outside::Sweep {
                        source,
                        outcome,
                        by,
                        account: None,
                    })],
                    values: Vec::new(),
                }
            }
            Line::Tail { log, said } => {
                let log = parse(&log)?;
                let mut facts = Vec::new();
                let mut values = Vec::new();
                let mut len = 0;
                for words in said {
                    let bytes = words.words.into_bytes();
                    len += bytes.len() as u64;
                    facts.push(Fact::Said(Said {
                        words: ValueId::of(&bytes),
                        at: words.at,
                        place: Place {
                            thing: log.clone(),
                            entry: words.entry,
                            cwd: None,
                            copy: false,
                        },
                        by: by.clone(),
                        whose: Default::default(),
                    }));
                    values.push(Bytes::from(bytes));
                }
                let last = values.last().map_or(Digest::of(&[]), |b| Digest::of(b));
                facts.push(Fact::Tail(outside::Tail {
                    thing: log,
                    upto: Prefix { len, last },
                    by,
                    unreadable: Vec::new(),
                }));
                Batch { facts, values }
            }
        },
    )
}

fn parse(thing: &str) -> Result<Thing, String> {
    thing.parse().map_err(|e| format!("{thing}: {e}"))
}
