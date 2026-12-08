//! `harness-limb` with one more tool set, `reader`: a scripted reader of
//! outside sources, for demos. Its offer's config names the sources it
//! reads and a file; each line appended to the file is one reading or
//! sweep, which the set states as code reading a source would:
//!
//!   {"reading": {"thing": "github.com/pr:octo-org/widgets#12", "says": {..Says..}}}
//!   {"sweep": {"source": "github.com", "outcome": {"Read": {"confirmed": [..]}}, "turned": true}}
//!
//! A brain meets it as its machine's limb with `--limbs DIR`, where
//! `DIR/harness-limb` is this example, and offers it with
//! `--offer 'reader={"reads": [{"source": "github.com", "every": 60000}], "inbox": PATH}'`.
//! `demos/outside-fold.sh` is how.

use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Once};
use std::time::Duration;

use harness_core::build::BuildId;
use harness_core::call::Outcome;
use harness_core::fact::{Batch, Fact};
use harness_core::id::ValueId;
use harness_core::limb::{self, Offer};
use harness_core::outside::{self, Performer, Reading, Says, Sight, Source, Thing};
use harness_core::value::Bytes;
use harness_limb::{Open, Opening, Report, Rows, Running, ToolSet, Voice};
use serde::Deserialize;

const SETS: &[(&str, Open)] = &[
    (
        harness_limb_workspace::WORKSPACE,
        harness_limb_workspace::open,
    ),
    (
        harness_limb_workspace::config::SET,
        harness_limb_workspace::config::open,
    ),
    ("reader", open),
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
    Reading { thing: String, says: Box<Says> },
    Sweep(Swept),
}

#[derive(Deserialize)]
struct Swept {
    source: Source,
    outcome: outside::Outcome,
    turned: bool,
}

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
    Ok(Arc::new(Reader {
        sight: Sight {
            reads: settings.reads,
        },
        inbox: settings.inbox,
        mark: opening.state.join("read-to"),
        voice: opening.voice.clone(),
        by,
        following: Once::new(),
    }))
}

struct Reader {
    sight: Sight,
    inbox: PathBuf,
    mark: PathBuf,
    voice: Arc<Voice>,
    by: Performer,
    following: Once,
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

    /// Starts reading once a brain has linked, so the limb's description,
    /// which makes it the writer of its sources, comes before its readings.
    fn apply(&self, _rows: &Rows, _connected: bool) {
        self.following.call_once(|| {
            let (inbox, mark) = (self.inbox.clone(), self.mark.clone());
            let (voice, by) = (self.voice.clone(), self.by.clone());
            std::thread::spawn(move || follow(&inbox, &mark, &voice, &by));
        });
    }

    fn run(&self, _call: &Running<'_>, report: &mut Report) -> Outcome {
        report.failed("The reader has no tools.")
    }
}

/// State each line appended to `inbox` for as long as the limb runs, from
/// where `mark` says the last instance got to. A line that does not parse
/// is said on stderr and skipped.
fn follow(inbox: &Path, mark: &Path, voice: &Voice, by: &Performer) {
    let read = |m| std::fs::read_to_string(m).ok()?.trim().parse().ok();
    let mut at: u64 = read(mark).unwrap_or(0);
    loop {
        if let Ok(mut file) = std::fs::File::open(inbox)
            && file.seek(SeekFrom::Start(at)).is_ok()
        {
            let mut lines = BufReader::new(file);
            let mut line = String::new();
            while lines.read_line(&mut line).is_ok_and(|n| n > 0) && line.ends_with('\n') {
                at += line.len() as u64;
                match batch(&line, by) {
                    Ok(batch) => voice.say(batch),
                    Err(why) => eprintln!("reader: {}: {why}", line.trim_end()),
                }
                if let Err(why) = std::fs::write(mark, at.to_string()) {
                    eprintln!("reader: {}: {why}", mark.display());
                }
                line.clear();
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn batch(line: &str, by: &Performer) -> Result<Batch, String> {
    let by = by.clone();
    Ok(
        match serde_json::from_str(line).map_err(|e| e.to_string())? {
            Line::Reading { thing, says } => {
                let thing: Thing = thing.parse().map_err(|e| format!("{e}"))?;
                let bytes = serde_json::to_vec(&says).map_err(|e| e.to_string())?;
                Batch {
                    facts: vec![Fact::Reading(Reading {
                        thing,
                        says: ValueId::of(&bytes),
                        changed_at: None,
                        by,
                    })],
                    values: vec![Bytes(bytes)],
                }
            }
            Line::Sweep(Swept {
                source,
                outcome,
                turned,
            }) => Batch {
                facts: vec![Fact::Sweep(outside::Sweep {
                    source,
                    outcome,
                    turned,
                    by,
                })],
                values: Vec::new(),
            },
        },
    )
}
