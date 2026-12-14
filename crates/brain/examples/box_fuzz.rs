//! No record of the box can stop the brain (`crates/core/src/cut.rs`):
//! arbitrary cuts, places and sends, over arbitrary words, fold, are read
//! by everything that reads them, and replay to the same state. Run it with
//! `demos/box-fuzz.sh`.
//!
//! Each seed is a brain and one face of Max's, in memory, with two chats of
//! his. His face starts a splitter for each stretch; then, at random, the
//! brain and his face state cuts with ranges anywhere in or past the words
//! (inside a character, out of bounds, empty, only whitespace), of a
//! splitter's stretch or of a chat's mandate, on its words or other words,
//! carrying the right words, none or others, to a chat, a splitter, nothing
//! or a task that does not exist; the brain and his face place pieces; his
//! face sends pieces to the chat they are in or another, carrying the right
//! text or other text; and the splitter's `cut` tool runs on random input
//! for a splitter or a chat. After every record the face's rows are drawn,
//! and a record that stands is checked against what the box promises: only
//! his face places and sends, a piece is sent once, to the chat it was in,
//! and only a splitter's stretch is cut. At the end the brain is opened
//! again from what it stored and must fold to the same state; the pieces
//! of every stretch must tile it on character boundaries; each sent piece
//! must have been sent by exactly one record and heard by its chat once, as
//! its text; and enough must have been cut and sent for all that to mean
//! something.
//!
//! ```text
//! box_fuzz [SEEDS] [STEPS]
//! ```

use std::collections::BTreeMap;
use std::env;

use harness_core::build::{BuildId, Launch, Launched};
use harness_core::cut::{Cut, Placed, SPLITTER, Sent, To, text};
use harness_core::delivery::Content;
use harness_core::fact::{Batch, Fact};
use harness_core::id::{EventId, ReplicaId, RoleId, TaskId, Time, Timestamp, ValueId};
use harness_core::role::Role;
use harness_core::schema::{Brain, Harness};
use harness_core::state::State;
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
    chats: [TaskId; 2],
    splitters: Vec<TaskId>,
    /// How many sends of each piece stood.
    sends: BTreeMap<EventId, u32>,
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
        self.max_stood(kind, batch).0
    }

    /// As [`World::max_says`], and whether the brain included it.
    fn max_stood(&mut self, kind: &str, batch: impl FnOnce(Time) -> Batch) -> (Time, bool) {
        let clock = self.tick();
        let record = self.face.say(clock, batch).expect("memory");
        if let harness_substrate::What::Said(said) = &record.what {
            let values = said.values.clone();
            self.keep(&values);
        }
        let at = record.at;
        let clock = self.tick();
        self.brain.include(clock, record).expect("memory");
        let (outcome, stood) = match self.brain.standing(FACE).status(at.n) {
            harness_substrate::Status::Refused(r) => (refused(&r.why), false),
            _ => ("kept".to_string(), true),
        };
        *self
            .tally
            .entry(format!("{kind}, by Max: {outcome}"))
            .or_default() += 1;
        self.draw();
        (at, stood)
    }

    /// Everything that reads the box: every row a face is shown. Drawn
    /// again with no words at all, it shows every stretch still, each as
    /// missing its words.
    fn draw(&self) {
        let value = |id: ValueId| self.values.get(&id).cloned();
        let now = Timestamp(self.clock);
        let stretches = |value: &dyn Fn(ValueId) -> Option<Vec<u8>>| {
            let rows = harness_face_web::rows(self.brain.state(), value, &[], "fuzz", now);
            let boxed = rows.into_values().find_map(|row| match row {
                harness_face_tab::FaceRow::Box(boxed) => Some(boxed),
                _ => None,
            });
            boxed.expect("a box row")["stretches"]
                .as_array()
                .map_or(0, Vec::len)
        };
        assert_eq!(
            stretches(&value),
            stretches(&|_| None),
            "a stretch whose words are missing leaves the box"
        );
    }

    /// Each splitter's stretch.
    fn sayings(&self) -> Vec<(TaskId, SayingId)> {
        let state = self.brain.state();
        (self.splitters.iter())
            .filter_map(|s| state.task(*s).map(|t| (*s, State::stretch(t))))
            .collect()
    }

    /// A chat's mandate, which is no stretch.
    fn chat_saying(&self) -> SayingId {
        State::stretch(self.brain.state().task(self.chats[0]).expect("the chat"))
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
    let (mut pieces, mut sent) = (0u32, 0u32);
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
                    p.cut.span.version, saying.words,
                    "seed {seed}: a piece of other words than its stretch's"
                );
                assert_eq!(
                    p.words,
                    Bytes::from(shown).id(),
                    "seed {seed}: a piece's words are not its text"
                );
                end = r.end;
                pieces += 1;
                let sends = world.sends.get(&p.id).copied().unwrap_or(0);
                assert_eq!(
                    sends,
                    u32::from(p.sent.is_some()),
                    "seed {seed}: a piece sent by {sends} records"
                );
                if let Some((delivery, _)) = p.sent {
                    sent += 1;
                    let heard: Vec<_> = (state.deliveries())
                        .filter(|d| d.delivery.id == delivery)
                        .collect();
                    assert_eq!(
                        heard.len(),
                        1,
                        "seed {seed}: a sent piece not delivered once"
                    );
                    assert_eq!(
                        heard[0].delivery.content,
                        Content::Words(p.words),
                        "seed {seed}: a chat heard other words than the piece's"
                    );
                    assert_eq!(
                        To::Chat(heard[0].delivery.to),
                        p.cut.to,
                        "seed {seed}: a piece heard by another chat than its row's"
                    );
                }
            }
        }
        assert_eq!(
            state.pieces(&world.chat_saying()).count(),
            0,
            "seed {seed}: a chat's mandate was cut"
        );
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
    // Too few cuts or sends and the checks above check nothing.
    assert!(
        pieces >= 10 * seeds as u32 && sent >= seeds as u32,
        "too little happened to check: {pieces} pieces, {sent} sent"
    );
    println!(
        "{seeds} brains, {steps} records each: no panic, every replay folds to the same state, every box drawn shows each stretch with or without its words."
    );
    println!(
        "{pieces} pieces stood at the end, each inside its stretch, none overlapping, none of a chat's mandate; {sent} sent, each by one record, heard once by the chat its row named, as its text."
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
        chats: [TaskId(nobody()); 2],
        splitters: Vec::new(),
        sends: BTreeMap::new(),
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
    for (i, mandate) in ["Work on the page.", "Mind the build."].iter().enumerate() {
        let mandate = Bytes::from(*mandate);
        let at = w.max_says("setup", |at| create(at, worker, Mode::UserFacing, &mandate));
        w.chats[i] = TaskId(at.event(0));
    }
    let first = Bytes::from(words(&mut rng).as_str());
    let s = w.max_says("setup", |at| create(at, splitter, Mode::Autonomous, &first));
    w.splitters.push(TaskId(s.event(0)));

    for _ in 0..steps {
        let sayings = w.sayings();
        let saying = rng.pick(&sayings).copied();
        let ids: Vec<EventId> = (sayings.iter())
            .flat_map(|(_, s)| w.brain.state().pieces(s).map(|p| p.id).collect::<Vec<_>>())
            .collect();
        let to = match rng.below(7) {
            0 => To::Chat(w.chats[0]),
            1 | 2 => To::Chat(w.chats[1]),
            3 => To::Nothing,
            4 => To::Chat(*rng.pick(&w.splitters).unwrap()),
            _ => To::Chat(TaskId(nobody())),
        };
        match rng.below(7) {
            // Another stretch, to a splitter of its own.
            0 => {
                let text = Bytes::from(words(&mut rng).as_str());
                let at = w.max_says("stretch", |at| {
                    create(at, splitter, Mode::Autonomous, &text)
                });
                w.splitters.push(TaskId(at.event(0)));
            }
            // A cut anywhere, by the brain or his face.
            1 | 2 => {
                let Some((_, saying)) = saying else { continue };
                // Now and then, a chat's mandate, which is no stretch.
                let saying = match rng.below(10) {
                    0 => w.chat_saying(),
                    _ => saying,
                };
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
                // Now and then, a range of other words than the stretch's,
                // which the brain holds.
                let version = match rng.below(10) {
                    0 => w.chat_saying().words,
                    _ => saying.words,
                };
                let cut = Fact::Cut(Cut {
                    span: Span {
                        saying,
                        version,
                        range: a.min(b)..a.max(b),
                    },
                    to,
                });
                let open = match to {
                    To::Chat(chat) => w.brain.state().open_chat(chat),
                    To::Nothing => true,
                };
                let batch = |_| Batch {
                    values: carried,
                    facts: vec![cut],
                };
                let stood = if rng.below(2) == 0 {
                    w.brain_says("cut", batch).is_some()
                } else {
                    w.max_stood("cut", batch).1
                };
                assert!(
                    !stood || open,
                    "seed {seed}: a piece cut into a place that is not open"
                );
            }
            // He places a piece; or the brain tries to.
            3 => {
                let cut = rng.pick(&ids).copied().unwrap_or_else(nobody);
                let batch = |_| Batch {
                    values: vec![],
                    facts: vec![Fact::Placed(Placed { cut, to })],
                };
                if rng.below(5) == 0 {
                    let stood = w.brain_says("placed", batch);
                    assert!(stood.is_none(), "seed {seed}: the brain placed a piece");
                } else {
                    w.max_says("placed", batch);
                }
            }
            // His face sends a piece, with its text or other words.
            4 => {
                let cut = rng.pick(&ids).copied().unwrap_or_else(nobody);
                let piece = w.brain.state().piece(cut).cloned();
                let shown = piece.as_ref().and_then(|p| {
                    let words = w.text(p.cut.span.saying.words);
                    text(&words, &p.cut.span.range).map(Bytes::from)
                });
                let carried = match (shown, rng.below(5)) {
                    (Some(shown), 1..) => vec![shown],
                    _ => vec![Bytes::from(words(&mut rng).as_str())],
                };
                // To the chat its row shows, mostly; else the other.
                let row = piece.as_ref().and_then(|p| match p.cut.to {
                    To::Chat(chat) => Some(chat),
                    To::Nothing => None,
                });
                let to = match (row, rng.below(4)) {
                    (Some(chat), 1..) => chat,
                    _ => w.chats[rng.below(2)],
                };
                let open = w.brain.state().open_chat(to);
                let (_, stood) = w.max_stood("sent", |_| Batch {
                    values: carried,
                    facts: vec![Fact::Sent(Sent { cut, to })],
                });
                if stood {
                    let p = piece.expect("a send of no piece stood");
                    assert!(p.sent.is_none(), "seed {seed}: a piece sent twice");
                    assert_eq!(
                        p.cut.to,
                        To::Chat(to),
                        "seed {seed}: sent where its row was not"
                    );
                    assert!(open, "seed {seed}: sent to a chat that is not open");
                    *w.sends.entry(cut).or_default() += 1;
                }
            }
            // The splitter's tool, on whatever it is given.
            _ => {
                let Some((task, saying)) = saying else {
                    continue;
                };
                // Now and then, a chat calls it.
                let task = match rng.below(10) {
                    0 => w.chats[0],
                    _ => task,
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
                    2 => w.chats[1].to_string(),
                    _ => task.to_string(),
                };
                let pieces: Vec<_> = (0..rng.below(4))
                    .map(|_| serde_json::json!({ "ends": ends(&mut rng), "to": place }))
                    .collect();
                let input = serde_json::json!({ "pieces": pieces }).to_string();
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
