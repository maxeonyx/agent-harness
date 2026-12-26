//! Facts: what the harness's replicas say, who said it, and why the brain
//! refuses what it refuses.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::build::Launched;
use crate::call::CallEvent;
use crate::delivery::{Content, Delivery};
use crate::draft::DraftEvent;
use crate::id::{
    CallId, DeliveryId, EventId, LimbId, ModelCallId, ReplicaId, Seq, TaskId, Time, Timestamp,
    ValueId,
};
use crate::limb::{Defined, Description, Prepared, Reach};
use crate::model_call::ModelCallEvent;
use crate::outside::{Blind, Person, Reading, Sweep, Tail};
use crate::page::PageEvent;
use crate::redaction::{Matcher, RedactionEvent};
use crate::resource::Change;
use crate::role::Role;
use crate::task::TaskEvent;
use crate::value::Bytes;
use crate::words::{Attributed, Said};

/// One fact as its decider folds it: where it took effect, the decider's
/// clock there, who stated it, and the fact's own identity.
///
/// **Concept.** The core's view of one fact of a
/// [`harness_substrate::Record`]. Every state anyone reads (a task's state,
/// the context tree, the tree Max watches, his queue, whether a prefix is
/// warm, a day's cost) is a fold of these: [`crate::state::State`]. Nothing
/// is recorded twice, so nothing can disagree with anything else, and only
/// the facts are a compatibility surface: every fold can be rewritten by a
/// self-modifying harness without migrating data.
///
/// What must be a fact: something becomes one when a participant acts on
/// it, recorded at the detail its consequences need. The model's
/// observation is kept exactly (the context it was sent, and what each
/// request newly included). Max's is kept as the view his face had shown
/// him ([`Fact::Seen`]). Streamed tokens are not facts ([`crate::live`])
/// until Max interrupts, when what he watched is kept with the abandoned
/// request.
///
/// **Vision.** "Strictly events + derived views" (`tech.md`); a brain that
/// "picks up where it left off" after a crash or a relaunch onto its own
/// new code; faces on several devices that resume exactly; analytics and
/// timesheets over session data; federated brains whose data stays "clear
/// where it came from".
///
/// Every participant is a replica with its own records;
/// the brain includes them into one order of its own, and folds each fact
/// with who stated it, which it derives from where the record came from.
#[derive(Clone, Debug)]
pub struct Stated<'a> {
    pub seq: Seq,
    pub at: Timestamp,
    /// When the replica that said it said it, on that replica's own clock:
    /// `at`, for the brain's own. A limb's clock may run ahead of the
    /// brain's or behind it, so only a fold that must say when something
    /// was seen outside reads it ([`crate::outside::Reading`]).
    pub said_at: Timestamp,
    pub by: Author,
    pub fact: &'a Fact,
    /// The fact's identity, and the id of whatever it creates. Its replica is
    /// where it was said: for Max's, the face.
    pub event: EventId,
    /// The brain time the view on Max's screen was as of: the record's
    /// [`Fact::Seen`], for a record of his.
    pub seen: Option<Time>,
    /// The bytes its record carries, for a fact whose value the fold parses
    /// ([`Fact::Reading`]'s [`crate::outside::Says`]).
    pub values: &'a [Bytes],
}

/// Who stated a fact, derived from the replica its record came from: never
/// stated, so never forged.
///
/// The brain states what it decides and observes: its own replica. A limb
/// states facts about its own calls and resources, and no others: the
/// replica the brain last connected it as ([`crate::limb::Reach`]).
/// Max states his words, his calls and his controls over the tree, from a replica the brain accepted as one of his faces
/// ([`Fact::Face`]). A record from any other replica is refused
/// ([`Rejected::Author`]). Which face is the record's own replica, and what
/// it had shown him is the record's [`Fact::Seen`]: both are in
/// [`Stated`], neither here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Author {
    Brain,
    Limb(LimbId),
    Max,
}

/// What a fact says, and which identity it belongs to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Fact {
    /// A brain started writing.
    Launched(Launched),
    /// The brain writing the journal is going away, and must have exited
    /// `within` milliseconds of this fact ([`crate::cancel`]): it was asked
    /// by a signal (Ctrl-C, `SIGTERM`). Its tasks are not stopped; it starts
    /// nothing new, lets requests in flight finish until the deadline and
    /// cuts them at it, and closes its links to its limbs, whose calls run
    /// on for the next brain ([`crate::limb::Host`]). Stated again
    /// with less time to make it harder. A launch with no shutdown before
    /// the next one ended in a crash.
    Shutdown {
        within: u64,
    },
    Task(TaskId, TaskEvent),
    ModelCall(ModelCallId, ModelCallEvent),
    Call(CallId, CallEvent),
    /// Made once; included by a later request of its task.
    Delivery(Delivery),
    /// A resource moved to a new version.
    Change(Change),
    /// A new version of a role's definition. Read from `Environment`, its
    /// name before roles were the concept.
    #[serde(alias = "Environment")]
    Role(Role),
    /// A new version of a limb's definition, or one from before limbs were
    /// per machine.
    Limb(Defined),
    /// What a limb on a machine offers, on its current connection.
    Described {
        limb: LimbId,
        description: Description,
    },
    /// What a limb found making a working directory ready, as the brain
    /// named it ([`crate::limb::Workdir::dir`]): on its first making it
    /// ready, on each new link, and whenever its instructions change.
    Workdir {
        limb: LimbId,
        dir: PathBuf,
        prepared: Prepared,
    },
    /// What the brain knows of its connection to a limb, and which replica
    /// speaks for it.
    Reach {
        limb: LimbId,
        reach: Reach,
    },
    /// That a replica is one of Max's faces: a tab or a phone the brain
    /// accepted. Stated by the brain.
    Face(ReplicaId),
    /// The brain time the view on Max's screen was as of when he did what
    /// the rest of this record says. A face puts one in every record it acts
    /// in, so what he had seen is a fact, kept with the act.
    Seen(Time),
    /// A finished task was on Max's screen while he was there: its node
    /// drawn finished, legibly, in view of a face he was using, or its card
    /// open. Said by a face, about the tasks its rows mark as not shown
    /// yet; the brain keeps the earliest since the task last finished
    /// ([`crate::state::State::shown`]), which decides when finished work
    /// folds ([`crate::attention::Folds`]).
    Shown(TaskId),
    /// Max's words before they are a delivery.
    Draft(DeliveryId, DraftEvent),
    /// A word earlier builds said, which this one reads and ignores.
    Ranking(Ignored),
    /// A word earlier builds said, which this one reads and ignores: which
    /// task a face showed. Only each face's newest is kept
    /// ([`crate::schema::Key::Focus`]). What a face shows is stated on its
    /// link ([`crate::attention::Focus`]), never stored.
    Focus(Ignored),
    /// A task's page changed or was shown to Max ([`crate::page`]). Stated
    /// by the brain.
    Page(TaskId, PageEvent),
    /// The harness has a claude.ai login again: ends the wait that
    /// [`crate::model_call::Ending::SignedOut`] began, and any
    /// [`crate::model_call::Ending::Limited`] one, since the login may be
    /// another account. Stated by the brain.
    SignedIn,
    /// The harness has no claude.ai login at a launch: begins the same wait
    /// before any request is refused, so Max is asked to sign in at once.
    /// Stated by the brain, in its opening, unless every role runs on the
    /// scripted model, which needs no login.
    SignedOut,
    /// A reading of the plan's usage shows room in every window while a
    /// [`crate::model_call::Ending::Limited`] wait has not reached its end:
    /// the plan was reset early, so the wait ends now. Stated by the brain,
    /// from Max's reading at the gauges or its own while it waits.
    LimitLifted,
    /// What an outside source says about a thing, now that it changed.
    /// Stated by the limb whose description reads the source.
    Reading(Reading),
    /// One pass of a reader over a source. Stated as a reading is.
    Sweep(Sweep),
    /// How far an append-only outside log has been imported. Stated as a
    /// reading is, with the sayings it passes.
    Tail(Tail),
    /// Max said these words in another tool. Stated as a reading is, by the
    /// limb that reads the place's source.
    Said(Said),
    /// A source no code reads, or no longer a gap. Stated by Max, or by the
    /// brain for an agent.
    Blind(Blind),
    /// One person across sources. Stated as a blind is.
    Person(Person),
    /// Whose a session's sends, or one send's, are. Stated by Max.
    Attributed(Attributed),
    /// Something was taken out of the record, and is kept out
    /// ([`crate::redaction`]). It names no value: a value is masked where it
    /// is, under the name it has. Stated by the brain.
    Redaction(CallId, RedactionEvent),
    /// A fact a later build said in a word this one lacks: held as it was
    /// written and folded as nothing, whoever stated it, so this build reads
    /// a database a later one wrote; refused in a record arriving now
    /// ([`Batch`] says how one is told apart).
    #[serde(skip)]
    Unknown(Unknown),
}

impl Fact {
    /// The values this fact names, each of which must be stored with it or
    /// before it. Written by full destructuring, so a field added to a fact
    /// cannot be missed here.
    pub fn values(&self) -> Vec<ValueId> {
        let mut values = Vec::new();
        match self {
            Fact::Launched(Launched {
                build: _,
                source: _,
                limbs: _,
                how: _,
                cap: _,
            })
            | Fact::Shutdown { within: _ }
            | Fact::SignedIn
            | Fact::SignedOut
            | Fact::LimitLifted => {}
            Fact::Task(_, event) => event.values(&mut values),
            Fact::ModelCall(_, event) => event.values(&mut values),
            Fact::Call(_, event) => event.values(&mut values),
            Fact::Delivery(Delivery {
                id: _,
                to: _,
                content,
            }) => match content {
                Content::Words(words) => values.push(*words),
                Content::Message(message) => {
                    values.push(message.words);
                    values.extend(&message.quotes);
                }
                Content::Prompt(_) => {}
            },
            Fact::Change(Change {
                resource: _,
                version: _,
                by: _,
                content,
                wakes: _,
            }) => values.extend(*content),
            Fact::Role(Role {
                id: _,
                name: _,
                description: _,
                prompt,
                model: _,
                params,
                tools: _,
                starts: _,
                source: _,
            }) => values.extend([*prompt, *params]),
            Fact::Limb(_) => {}
            Fact::Described {
                limb: _,
                description: _,
            } => {}
            Fact::Workdir {
                limb: _,
                dir: _,
                prepared: _,
            } => {}
            Fact::Reach { limb: _, reach: _ } => {}
            Fact::Face(_) | Fact::Seen(_) | Fact::Shown(_) => {}
            Fact::Draft(_, event) => match event {
                DraftEvent::Text(text) | DraftEvent::Send { text, .. } => values.push(*text),
                DraftEvent::Opened { session: _, at: _ } | DraftEvent::Discarded => {}
            },
            Fact::Ranking(Ignored {}) => {}
            Fact::Focus(Ignored {}) => {}
            Fact::Page(_, event) => event.values(&mut values),
            Fact::Reading(Reading {
                thing: _,
                says,
                changed_at: _,
                by,
            }) => {
                values.push(*says);
                by.values(&mut values);
            }
            Fact::Said(Said {
                words,
                at: _,
                place: _,
                by,
                whose: _,
            }) => {
                values.push(*words);
                by.values(&mut values);
            }
            Fact::Sweep(Sweep { by, .. })
            | Fact::Tail(Tail { by, .. })
            | Fact::Attributed(Attributed { by, .. }) => by.values(&mut values),
            Fact::Blind(Blind { source: _, why: _ }) => {}
            Fact::Redaction(
                _,
                RedactionEvent::Made(_) | RedactionEvent::Swept | RedactionEvent::Lifted { by: _ },
            ) => {}
            Fact::Person(Person {
                id: _,
                name: _,
                handles: _,
            }) => {}
            Fact::Unknown(_) => {}
        }
        values
    }
}

/// What an earlier build's word carried, read as nothing: a schema only
/// adds words ([`harness_substrate::What`]), so a build keeps reading one
/// it no longer says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ignored {}

/// Facts one replica states together, with the bytes they name: what a
/// record of the harness says ([`crate::schema::Harness`]).
///
/// **Concept.** The unit of atomicity: folded whole or refused whole. A response and the calls of its tool uses; a
/// spawn's dispatch and its members; a settlement, its output and the
/// changes the call made. Values travel with the facts that name them, from
/// whoever produced the bytes (the provider's response, a remote limb's
/// command output, Max's pasted image), into the one value store.
///
/// A fact that uses a word this build lacks, an enum variant a later build
/// added at any depth, reads as [`Fact::Unknown`] and is written back as it
/// was read, so going back a build keeps the record and folds the rest of
/// it. A fact in words this build has that does not parse still fails the
/// record ([`harness_substrate::Unread`]): a schema only adds words.
///
/// This is the substrate's `Unread` again, one level down. `Unread` holds a
/// whole record whose payload a build can't read, in any schema, and skips
/// it; a harness record batches unrelated facts (a face's `Seen` with Max's
/// act), so skipping all of it for one new word would lose the rest, and
/// the brain's gate fails on any skipped record. Both stay: `Unread` for
/// what no schema-level rule can read, `Unknown` so one new fact costs
/// nothing else.
///
/// So that an older build keeps a newer fact whole, a new fact names no
/// value that only it brings ([`Fact::values`] is empty for an unknown one,
/// so nothing would keep such a value for it). `Shown` names a task only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Batch {
    pub values: Vec<Bytes>,
    #[serde(with = "facts")]
    pub facts: Vec<Fact>,
}

impl Batch {
    /// Take out what `matcher` finds, as is done to every batch before it is
    /// folded or stored: from its values, which keep their names, and from
    /// what its facts say themselves, such as a chat's name, which is its
    /// first words.
    pub fn redact<M: AsRef<str>>(&mut self, matcher: &Matcher<M>) -> Taken {
        let mut taken = Taken::default();
        for value in &mut self.values {
            taken.any |= value.redact(matcher);
        }
        for fact in &mut self.facts {
            match fact.masked(matcher) {
                Ok(Some(masked)) => {
                    *fact = masked;
                    taken.any = true;
                }
                Ok(None) => {}
                Err(Unmaskable) => taken.left += 1,
            }
        }
        taken
    }
}

/// What [`Batch::redact`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    /// Whether it took anything out.
    pub any: bool,
    /// How many facts hold a text and can't be masked ([`Unmaskable`]): each
    /// is left as it is.
    pub left: usize,
}

/// A fact holds a text to take out, and can't lose it and stay the same fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmaskable;

impl Fact {
    /// This with what `matcher` finds taken out of its own words, or `None` if
    /// that is nothing.
    ///
    /// The text may also be part of what is no words: an id, or one of the
    /// words facts are written in, such as a field's name. Masked, an id
    /// doesn't parse, and a field is read as missing. So what is read back
    /// must be, to the letter, what was masked, of the same values.
    pub fn masked<M: AsRef<str>>(&self, matcher: &Matcher<M>) -> Result<Option<Fact>, Unmaskable> {
        if let Fact::Unknown(Unknown(raw)) = self {
            let Some(json) = matcher.mask_text(raw.get()) else {
                return Ok(None);
            };
            let masked = RawValue::from_string(json).map_err(|_| Unmaskable)?;
            return Ok(Some(Fact::Unknown(Unknown(masked))));
        }
        let json = serde_json::to_string(self).map_err(|_| Unmaskable)?;
        let Some(json) = matcher.mask_text(&json) else {
            return Ok(None);
        };
        let masked: Fact = serde_json::from_str(&json).map_err(|_| Unmaskable)?;
        let same = masked.values() == self.values()
            && serde_json::to_string(&masked).is_ok_and(|again| again == json);
        if same {
            Ok(Some(masked))
        } else {
            Err(Unmaskable)
        }
    }
}

/// A fact as a later build wrote it, in a word this build lacks.
#[derive(Clone, Debug)]
pub struct Unknown(pub Box<RawValue>);

impl PartialEq for Unknown {
    fn eq(&self, other: &Unknown) -> bool {
        self.0.get() == other.0.get()
    }
}

/// How a [`Batch`]'s facts read and write, each one this build lacks a
/// word for as [`Fact::Unknown`].
mod facts {
    use serde::de::Error as _;
    use serde::ser::SerializeSeq;
    use serde::{Deserialize, Deserializer, Serializer};
    use serde_json::value::RawValue;

    use super::{Fact, Unknown};

    pub fn serialize<S: Serializer>(facts: &[Fact], serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(facts.len()))?;
        for fact in facts {
            match fact {
                Fact::Unknown(Unknown(raw)) => seq.serialize_element(raw)?,
                fact => seq.serialize_element(fact)?,
            }
        }
        seq.end()
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Fact>, D::Error> {
        let raws = Vec::<Box<RawValue>>::deserialize(deserializer)?;
        (raws.into_iter())
            .map(|raw| match serde_json::from_str(raw.get()) {
                Ok(fact) => Ok(fact),
                // How serde names a variant its enum lacks, at any depth.
                Err(why) if why.to_string().starts_with("unknown variant") => {
                    Ok(Fact::Unknown(Unknown(raw)))
                }
                Err(why) => Err(D::Error::custom(why)),
            })
            .collect()
    }
}

/// Why the brain refuses a fact, because accepting it would break the model:
/// end something twice, leave a tool use unanswered, move a context off the
/// tree, outlive an owner, or address something that cannot hear it.
///
/// Each variant is one rule, so whoever is refused (Max at his face, a limb,
/// an engineer reading a log) learns which rule fired, and a face can act on
/// one by matching it rather than its wording. A refusal of the brain's own
/// facts is a bug in the brain. A refusal of Max's or a limb's is a race the
/// rules answer (he stops a task that has just finished), and it stays in
/// band: the brain holds the refused record and says why in the
/// [`harness_substrate::Included`] that took it in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rejected {
    /// Names an identity the brain has never seen, or, arriving now, says
    /// a fact in a word this build lacks ([`Fact::Unknown`]).
    Unknown,
    /// Creates an identity that already exists, a second role or limb of
    /// one name, or runs a call the brain runs a second time.
    Exists,
    /// Addresses a task that is done, a call that has settled, or a scope
    /// that has closed.
    Finished,
    /// Resumes a task that has not finished.
    NotFinished,
    /// Max continuing an autonomous task that has finished: its result went
    /// to its owner, which alone continues it.
    NotMax,
    /// The task has no context yet: its limbs are still connecting.
    Starting,
    /// Not at a point that accepts this: the task is thinking or acting and
    /// this waits for its move, a spawn's scope still has members running,
    /// or a call was never sent.
    Busy,
    /// The task is draining, so it may start nothing new.
    Draining,
    /// A stop of a member whose deadline is later than its owner's: nothing
    /// a task owns may outlive it.
    Late,
    /// A draft edit from a face that had not seen another face's newest
    /// text of it: it becomes a draft of its own.
    Concurrent,
    /// A stop's expiry before its deadline.
    Early,
    /// A request that leaves a tool use of the previous response unanswered.
    Unanswered,
    /// A standing task outside Max's scope, a task joining a scope its
    /// creator's call did not open, or an aside outside the scope its
    /// source is waiting on.
    WrongScope,
    /// A task created by something other than a running agent's meta call,
    /// or something its creator cannot start: a fresh task in a role its
    /// own does not start, a fork of another task, a resume of a task it
    /// did not own, an aside or a standing task.
    CannotStart,
    /// A route to a limb that hosts none of its task's tool sets for it, or
    /// an attachment its context does not route.
    WrongEnvironment,
    /// A fresh task without a working directory in a role that works in
    /// one, carrying `workspace`, so whoever started it learns what to
    /// give; or with one in a role that does not, carrying nothing.
    Unplaced(Vec<String>),
    /// A route, or a call of Max's, naming a tool its limb's current
    /// description does not offer that caller in a set the task holds, or a
    /// limb that has not described itself.
    Unoffered,
    /// A dispatch of a call no limb runs: its tool is not in its context.
    Unroutable,
    /// A dispatch of a call to a limb from before that is now nothing (Max,
    /// when he was a limb): nothing is sent.
    ForMax,
    /// A dispatch to, or a description or working directory from, a limb
    /// not connected to this brain.
    Unreached,
    /// A binding that routes one tool name to two limbs.
    Ambiguous,
    /// A new version of a limb that changes its host, or of a limb from
    /// before that changes its kind.
    Redefined,
    /// A head or breakpoint that is not on the task's chain, or a move back
    /// to an entry the task has not been at.
    Detached,
    /// Routed to a task or limb it does not concern.
    NotForTask,
    /// A quote that is not Max's words, or a
    /// done or abandon on his say-so ([`crate::task::TaskEvent::Close`], an
    /// abandon's `said`) citing words he did not say to that task, or that
    /// none of its requests has read.
    Unheard,
    /// About Max's words a task has not read, when a request has read them
    /// all: an interrupt with none of his words waiting
    /// ([`crate::task::Drain::Interrupt`]), or taking back words a request
    /// has rendered ([`crate::task::TaskEvent::Unsent`]).
    Read,
    /// Its author may not state it, or it comes from a replica that is no
    /// one's, or claims Max had seen a view the brain has not yet shown.
    Author,
    /// Creates something under an id its own event did not mint.
    Minted,
    /// Names a value that is neither stored nor in its batch.
    Missing(ValueId),
    /// Names a value in its batch larger than [`Bytes::LIMIT`].
    TooLarge(ValueId),
    /// Names a value, carried in its batch as it must be, whose bytes are
    /// not what the fact says they are: a reading whose [`crate::outside::Says`] does not
    /// parse.
    Malformed(ValueId),
    /// The change would leave an autonomous task waiting on nothing, so it
    /// would never move again: say something with the change, or abandon
    /// it.
    Idle,
    /// A message to a task that is not its sender's kin: not its owner, a
    /// live agent it started, or another of Max's chats when it is one
    /// ([`crate::message::Kin`]).
    Unreachable,
}

impl std::fmt::Display for Rejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let said = match self {
            Rejected::Missing(value) => {
                return write!(f, "value {value} is neither stored nor sent");
            }
            Rejected::TooLarge(value) => {
                return write!(f, "value {value} is larger than the limit");
            }
            Rejected::Malformed(value) => {
                return write!(
                    f,
                    "value {value} does not parse as what its fact says it is"
                );
            }
            Rejected::Unplaced(sets) if sets.is_empty() => {
                "its role has no working directory, so none may be given"
            }
            Rejected::Unplaced(sets) => {
                return write!(
                    f,
                    "its role needs a working directory, for: {}",
                    sets.join(", ")
                );
            }
            Rejected::Unknown => "names something the brain has never seen",
            Rejected::Exists => "creates something that already exists",
            Rejected::Finished => "addresses something already finished",
            Rejected::NotFinished => "resumes a task that has not finished",
            Rejected::NotMax => {
                "it has finished, and its result went to the agent that started it: only that agent can continue it"
            }
            Rejected::Starting => "the task has not started: its limbs are still connecting",
            Rejected::Busy => {
                "not now: the task is thinking or acting, or the call is not at that point"
            }
            Rejected::Draining => "the task is draining and may start nothing new",
            Rejected::Late => "a member's stop may not end later than its owner's",
            Rejected::Concurrent => {
                "another device changed this draft meanwhile: these words are a new draft beside it"
            }
            Rejected::Early => "the deadline has not come",
            Rejected::Unanswered => "leaves a tool use unanswered",
            Rejected::WrongScope => "not allowed in that scope",
            Rejected::CannotStart => {
                "an agent may start only a fork of itself, a resume of an agent it started, or a fresh agent in a role its own role starts"
            }
            Rejected::WrongEnvironment => "outside the task's tool sets",
            Rejected::Unoffered => "the limb does not offer that tool to that caller",
            Rejected::Unroutable => "no limb runs that tool in its context",
            Rejected::ForMax => "nothing runs calls on that limb any more",
            Rejected::Unreached => "the limb is not connected",
            Rejected::Ambiguous => "one name used twice",
            Rejected::Redefined => "a limb's new version changes its host or kind",
            Rejected::Detached => "not on the task's chain",
            Rejected::NotForTask => "does not concern what it is routed to",
            Rejected::Unheard => {
                "quotes words that are not Max's, or cites ones he did not say to the task"
            }
            Rejected::Read => "a request has already read his words",
            Rejected::Author => "its author may not state it",
            Rejected::Minted => "creates something under an id its event did not mint",
            Rejected::Idle => {
                "the task would wait on nothing; say something with the change, or abandon it"
            }
            Rejected::Unreachable => "a message to a task its sender cannot reach",
        };
        f.write_str(said)
    }
}

/// Why the brain did not fold a record: which of its facts broke which rule.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    /// The index of the fact in its batch.
    pub fact: u32,
    pub why: Rejected,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.why.fmt(f)
    }
}
