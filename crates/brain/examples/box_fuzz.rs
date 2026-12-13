//! No record of the box can stop the brain (`crates/core/src/cut.rs`):
//! arbitrary cuts, places and sends, over arbitrary words, fold, are read
//! by everything that reads them, and replay to the same state. Run it with
//! `demos/box-fuzz.sh`.
//!
//! Each seed is a brain and one face of Max's, in memory. His face starts
//! a splitter, and a second while it runs, which is refused, and says
//! stretches to it; then, at random, the brain and his face state
//! cuts with ranges anywhere in or past the words (inside a character, out
//! of bounds, empty, only whitespace), carrying the right words, none or
//! others, to his chat, the splitter, nothing, a place that is not one
//! (`list`) or a task that does not exist; place and send pieces carrying the right text or other text;
//! and the splitter's `cut` tool runs on random input. After every record
//! the face's rows are drawn. At the end the brain is opened again from
//! what it stored, and must fold to the same state, and the pieces of every
//! saying must tile within it on character boundaries, each sent at most
//! once.
//!
//! ```text
//! box_fuzz [SEEDS] [STEPS]
//! ```

use std::collections::BTreeMap;
use std::env;

use harness_core::build::{BuildId, Launch, Launched};
use harness_core::cut::{Cut, Placed, SPLITTER, Sent, To, text};
use harness_core::delivery::Content;
use harness_core::draft::DraftEvent;
use harness_core::fact::{Batch, Fact};
use harness_core::id::{DeliveryId, EventId, ReplicaId, RoleId, TaskId, Time, Timestamp, ValueId};
use harness_core::role::Role;
use harness_core::schema::{Brain, Harness};
use harness_core::task::{Created, Mandate, Mode, Origin, Scope, TaskEvent};
use harness_core::value::Bytes;
use harness_core::words::{SayingId, Span};
use harness_substrate::{Log, Memory};

const BRAIN: ReplicaId = ReplicaId(0xb4a1_0000_0000_0001);
const FACE: ReplicaId = ReplicaId(0x9c00_0000_0000_0002);

/// An event no replica here makes: a task or piece that does not exist.
fn nobody() -> EventId {
    ReplicaId(7).origin().event(0)
}

/// xorshift64*: the same records for the same seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn pick<'a, T>(&mut self, of: &'a [T]) -> Option<&'a T> {
        (!of.is_empty()).then(|| &of[self.below(of.len())])
    }
}

/// Words of many widths: one-byte letters, two-, three- and four-byte
/// characters, spaces and line breaks.
fn words(rng: &mut Rng) -> String {
    const PARTS: [&str; 10] = ["a", "bc", " ", "\n", "é", "日本", "🙂", ".", "  ", "Thé "];
    (0..1 + rng.below(24))
        .map(|_| PARTS[rng.below(PARTS.len())])
        .collect()
}

struct World {
    brain: Brain<Memory<Harness>>,
    face: Log<Harness, Memory<Harness>>,
    clock: i64,
    values: BTreeMap<ValueId, Vec<u8>>,
    chat: TaskId,
    splitters: Vec<TaskId>,
    /// What happened to each record, by kind and outcome.
    tally: BTreeMap<String, u32>,
}

impl World {
    fn tick(&mut self) -> Timestamp {
        self.clock += 1000;
        Timestamp(self.clock)
    }

    fn keep(&mut self, bytes: &[Bytes]) {
        for b in bytes {
            self.values.insert(b.id(), b.to_vec());
        }
    }

    /// The brain states a batch; its own fold may refuse it.
    fn brain_says(&mut self, kind: &str, batch: impl FnOnce(Time) -> Batch) -> Option<Time> {
        let clock = self.tick();
        let mut values = Vec::new();
        let said = self.brain.say(clock, |at| {
            let batch = batch(at);
            values.clone_from(&batch.values);
            batch
        });
        self.keep(&values);
        let outcome = match &said {
            Ok(_) => "kept".to_string(),
            Err(harness_substrate::Error::Refused(r)) => refused(&r.why),
            Err(harness_substrate::Error::Storage(e)) => panic!("memory failed: {e:?}"),
        };
        *self
            .tally
            .entry(format!("{kind}, by the brain: {outcome}"))
            .or_default() += 1;
        self.draw();
        said.ok()
    }

    /// Max's face states a batch, and the brain includes it or refuses it.
    fn max_says(&mut self, kind: &str, batch: impl FnOnce(Time) -> Batch) -> Time {
        let clock = self.tick();
        let record = self.face.say(clock, batch).expect("memory");
        if let harness_substrate::What::Said(said) = &record.what {
            let values = said.values.clone();
            self.keep(&values);
        }
        let at = record.at;
        let clock = self.tick();
        self.brain.include(clock, record).expect("memory");
        let outcome = match self.brain.standing(FACE).status(at.n) {
            harness_substrate::Status::Refused(r) => refused(&r.why),
            _ => "kept".to_string(),
        };
        *self
            .tally
            .entry(format!("{kind}, by Max: {outcome}"))
            .or_default() += 1;
        self.draw();
        at
    }

    /// Everything that reads the box: every row a face is shown.
    fn draw(&self) {
        let value = |id: ValueId| self.values.get(&id).cloned();
        let now = Timestamp(self.clock);
        harness_face_web::rows(self.brain.state(), &value, &[], "fuzz", now);
    }

    fn sayings(&self) -> Vec<(TaskId, SayingId)> {
        let state = self.brain.state();
        (self.splitters.iter())
            .flat_map(|s| state.said_to(*s).map(move |id| (*s, id)))
            .collect()
    }

    fn text(&self, id: ValueId) -> String {
        String::from_utf8_lossy(&self.values[&id]).into_owned()
    }
}

/// A refusal's rule, without what it names.
fn refused(why: &harness_core::fact::Rejected) -> String {
    let rule = format!("{why:?}");
    format!("refused ({})", rule.split('(').next().unwrap_or(&rule))
}

fn main() {
    let args: Vec<u64> = env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
    let (seeds, steps) = (
        args.first().copied().unwrap_or(100),
        args.get(1).copied().unwrap_or(300),
    );
    let mut tally: BTreeMap<String, u32> = BTreeMap::new();
    let (mut pieces, mut sent) = (0, 0);
    for seed in 1..=seeds {
        let world = run(seed, steps as usize);
        for (k, n) in &world.tally {
            *tally.entry(k.clone()).or_default() += n;
        }
        let state = world.brain.state();
        for (_, saying) in world.sayings() {
            let words = world.text(saying.words);
            let mut end = 0;
            for p in state.pieces(&saying) {
                let r = &p.cut.span.range;
                let shown = text(&words, r)
                    .unwrap_or_else(|| panic!("seed {seed}: a piece outside its words"));
                assert!(r.start >= end, "seed {seed}: pieces overlap");
                assert!(!shown.is_empty(), "seed {seed}: a piece of only whitespace");
                assert_eq!(
                    p.words,
                    Bytes::from(shown).id(),
                    "seed {seed}: a piece's words are not its text"
                );
                end = r.end;
                pieces += 1;
                if let Some((delivery, _)) = p.sent {
                    sent += 1;
                    let heard = (state.deliveries())
                        .filter(|d| d.delivery.id == delivery)
                        .count();
                    assert_eq!(heard, 1, "seed {seed}: a sent piece not delivered once");
                    let words = (state.deliveries()).find(|d| d.delivery.id == delivery);
                    assert!(
                        words.is_some_and(|d| d.delivery.content == Content::Words(p.words)),
                        "seed {seed}: a chat heard other words than the piece's"
                    );
                }
            }
        }
        // Replay: the brain opened again on what it stored folds the same.
        let storage = world.brain.storage().clone();
        let (again, divergences) = Brain::open(BRAIN, storage).expect("memory");
        assert!(
            divergences.is_empty(),
            "seed {seed}: a record folds differently on replay"
        );
        assert!(
            again.state() == world.brain.state(),
            "seed {seed}: replay reached another state"
        );
    }
    println!(
        "{seeds} brains, {steps} records each: no panic, every replay folds to the same state."
    );
    println!(
        "{pieces} pieces stood at the end, each inside its words, none overlapping; {sent} sent, each heard once, as its row's text."
    );
    println!("What happened to the records:");
    for (k, n) in tally {
        println!("  {n:>6}  {k}");
    }
}

fn run(seed: u64, steps: usize) -> World {
    let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let (brain, _) = Brain::open(BRAIN, Memory::default()).expect("memory");
    let face = Log::open(FACE, Memory::default()).expect("memory");
    let mut w = World {
        brain,
        face,
        clock: 1_792_000_000_000,
        values: BTreeMap::new(),
        chat: TaskId(nobody()),
        splitters: Vec::new(),
        tally: BTreeMap::new(),
    };
    let role = |at: Time, name: &str, prompt: &Bytes| {
        Fact::Role(Role {
            id: RoleId(at.event(0)),
            name: name.into(),
            prompt: prompt.id(),
            model: "scripted".into(),
            params: Bytes::from("{}").id(),
            tools: vec![],
            starts: vec![],
            source: None,
            description: String::new(),
        })
    };
    let prompt = Bytes::from("You work.");
    let params = Bytes::from("{}");
    w.brain_says("setup", |_| Batch {
        values: vec![],
        facts: vec![
            Fact::Launched(Launched {
                build: BuildId::of(b"fuzz"),
                source: None,
                limbs: Default::default(),
                how: Launch::Started,
                cap: Default::default(),
            }),
            Fact::Face(FACE),
        ],
    });
    let (p, q) = (prompt.clone(), params.clone());
    let splitter = w.brain_says("setup", |at| Batch {
        values: vec![p.clone(), q],
        facts: vec![role(at, SPLITTER, &p)],
    });
    let (p, q) = (prompt.clone(), params);
    let worker = w.brain_says("setup", |at| Batch {
        values: vec![p.clone(), q],
        facts: vec![role(at, "worker", &p)],
    });
    let (splitter, worker) = (
        RoleId(splitter.unwrap().event(0)),
        RoleId(worker.unwrap().event(0)),
    );
    let create = |at: Time, role: RoleId, mode: Mode, mandate: &Bytes| Batch {
        values: vec![mandate.clone()],
        facts: vec![Fact::Task(
            TaskId(at.event(0)),
            TaskEvent::Created(Box::new(Created {
                tuning: Default::default(),
                name: "a chat".into(),
                by: None,
                scope: Scope::Max,
                origin: Origin::Fresh {
                    role,
                    workdir: None,
                    places: BTreeMap::new(),
                },
                mode,
                mandate: Mandate {
                    text: mandate.id(),
                    brief: None,
                    quotes: vec![],
                },
            })),
        )],
    };
    let chat = Bytes::from("Work on the page.");
    w.chat = TaskId(
        w.max_says("setup", |at| create(at, worker, Mode::UserFacing, &chat))
            .event(0),
    );
    let first = Bytes::from(words(&mut rng).as_str());
    let s = w.max_says("setup", |at| create(at, splitter, Mode::Standing, &first));
    w.splitters.push(TaskId(s.event(0)));
    // A second tab starting a splitter while one runs is refused.
    let second = Bytes::from(words(&mut rng).as_str());
    w.max_says("a second splitter", |at| {
        create(at, splitter, Mode::Standing, &second)
    });

    for _ in 0..steps {
        let sayings = w.sayings();
        let saying = rng.pick(&sayings).copied();
        let ids: Vec<EventId> = (sayings.iter())
            .flat_map(|(_, s)| w.brain.state().pieces(s).map(|p| p.id).collect::<Vec<_>>())
            .collect();
        let to = match rng.below(6) {
            0 | 1 => To::Chat(w.chat),
            2 | 3 => To::Nothing,
            4 => To::Chat(*rng.pick(&w.splitters).unwrap()),
            _ => To::Chat(TaskId(nobody())),
        };
        match rng.below(7) {
            // Another stretch, to a splitter.
            0 => {
                let session = *rng.pick(&w.splitters).unwrap();
                let text = Bytes::from(words(&mut rng).as_str());
                w.max_says("stretch", |at| Batch {
                    values: vec![text.clone()],
                    facts: vec![
                        Fact::Draft(
                            DeliveryId(at.event(0)),
                            DraftEvent::Opened { session, at: None },
                        ),
                        Fact::Draft(
                            DeliveryId(at.event(0)),
                            DraftEvent::Send {
                                text: text.id(),
                                presses: vec![],
                            },
                        ),
                    ],
                });
            }
            // A cut anywhere, by the brain or his face.
            1 | 2 => {
                let Some((_, saying)) = saying else { continue };
                let len = w.values[&saying.words].len() as u32;
                let (a, b) = (
                    rng.below(len as usize + 3) as u32,
                    rng.below(len as usize + 3) as u32,
                );
                let carried = match rng.below(10) {
                    0 => vec![],
                    1 => vec![Bytes::from(words(&mut rng).as_str())],
                    _ => vec![Bytes::from(w.values[&saying.words].clone())],
                };
                let cut = Fact::Cut(Cut {
                    span: Span {
                        saying,
                        version: saying.words,
                        range: a.min(b)..a.max(b),
                    },
                    to,
                    about: String::new(),
                });
                let batch = |_| Batch {
                    values: carried,
                    facts: vec![cut],
                };
                if rng.below(2) == 0 {
                    w.brain_says("cut", batch);
                } else {
                    w.max_says("cut", batch);
                }
            }
            // He places a piece.
            3 => {
                let cut = rng.pick(&ids).copied().unwrap_or_else(nobody);
                w.max_says("placed", |_| Batch {
                    values: vec![],
                    facts: vec![Fact::Placed(Placed { cut, to })],
                });
            }
            // His face sends a piece, with its text or other words.
            4 => {
                let cut = rng.pick(&ids).copied().unwrap_or_else(nobody);
                let shown = (w.brain.state().piece(cut)).and_then(|p| {
                    let words = w.text(p.cut.span.saying.words);
                    text(&words, &p.cut.span.range).map(Bytes::from)
                });
                let carried = match (shown, rng.below(5)) {
                    (Some(shown), 1..) => vec![shown],
                    _ => vec![Bytes::from(words(&mut rng).as_str())],
                };
                w.max_says("sent", |_| Batch {
                    values: carried,
                    facts: vec![Fact::Sent(Sent { cut })],
                });
            }
            // The splitter's tool, on whatever it is given.
            _ => {
                let Some((task, saying)) = saying else {
                    continue;
                };
                let words = w.text(saying.words);
                let ends = |rng: &mut Rng| -> String {
                    let cs: Vec<char> = words.chars().collect();
                    let a = rng.below(cs.len() + 1);
                    let b = (a + 1 + rng.below(4)).min(cs.len());
                    cs[a.min(b)..b].iter().collect()
                };
                let place = match rng.below(4) {
                    0 => "list".to_string(),
                    1 => "nothing".to_string(),
                    2 => w.chat.to_string(),
                    _ => task.to_string(),
                };
                let pieces: Vec<_> = (0..rng.below(4))
                    .map(
                        |_| serde_json::json!({ "ends": ends(&mut rng), "to": place, "about": "" }),
                    )
                    .collect();
                let name = match rng.below(5) {
                    0 => String::new(),
                    _ => harness_program::render::label(saying.words),
                };
                let input = serde_json::json!({ "words": name, "pieces": pieces }).to_string();
                let values = |id: ValueId| w.values.get(&id).cloned().unwrap_or_default();
                let ran = harness_program::cut::run(
                    w.brain.state(),
                    &values,
                    task,
                    "cut",
                    input.as_bytes(),
                );
                match ran {
                    Ok((facts, values, _)) => {
                        w.brain_says("the splitter's cut", |_| Batch { values, facts });
                    }
                    Err(_) => {
                        *w.tally
                            .entry("the splitter's cut: told why not".into())
                            .or_default() += 1
                    }
                }
            }
        }
    }
    w
}
