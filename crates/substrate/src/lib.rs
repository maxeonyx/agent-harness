//! The data flow substrate: the one way state moves between the parts of
//! the harness.
//!
//! The brain, every limb and every browser tab is a replica, named by a
//! [`ReplicaId`]: one timeline of its own, in its own storage. What a replica says is a
//! [`Record`]: a time at that replica, its clock, and what happened. Nothing
//! else crosses between replicas. There are no requests, replies or
//! refusals on a wire: a replica ships its own records to the replica that
//! decides what they are about, and that replica ships back a view of what
//! they amount to.
//!
//! - **Up: facts go to whoever decides.** A follower (a tab, a limb) keeps
//!   its own records in a [`Log`] until its decider has included them, and
//!   ships every one its decider has not.
//! - **The decider orders them, in band.** A [`Decider`] (the brain) takes
//!   each record in, folds it into its state with the schema's rules, and
//!   writes an [`Included`] record of its own saying so: "my record `n`
//!   includes your record `m`". A record that breaks a rule is still held
//!   and still included, with the refusal in the [`Included`]: an invalid
//!   act stays a fact. The decider's own timeline is the only order of
//!   concurrent acts there is, so every replica agrees on who sent first.
//! - **Down: views go to whoever looks.** The decider derives, for each
//!   follower, the rows it wants, as of one of the decider's times, with the
//!   follower's [`Standing`]: how far the decider has included it and what
//!   it refused. A [`Publisher`] ships the rows that changed; a [`Mirror`]
//!   holds them. So a follower knows its own act is in when it holds a view
//!   as of a decider time that includes it: "sent" is derived, never told.
//! - **Never-stored data takes no time.** Streamed tokens and command
//!   output are [`Live`]: shipped on the same link after the record they
//!   follow, never stored, never included, superseded by the record that
//!   ends them.
//! - **Durability is declared per record by the schema**
//!   ([`Durability`]): kept, or only the latest per key. Collection follows
//!   it alone, so no follower, however long away, holds anything back: a
//!   follower that returns says what it holds and gets what differs; one
//!   that says nothing gets a whole view.
//! - **A decider reopens from a seed.** A [`Seed`] is its whole
//!   working state as of one of its records. The embedding takes a
//!   [`Snapshot`], which costs no more than sharing the state, and writes it
//!   where and when it likes while the decider goes on. Code that
//!   folds as the code that wrote it did reopens from the newest and folds
//!   only the records after it; any other folds every record.
//!   [`Open::Refold`] does both and compares them, so a rehearsal shows that
//!   a seed opens to what the records say.
//!
//! The substrate knows nothing of tasks or calls: a [`Schema`] supplies what
//! a replica says, how it folds, why a fold refuses, and how long a record
//! lasts. `harness-core` is one schema. The crate uses no threads, files,
//! clocks, randomness or database, so it builds for `wasm32` and anything
//! may embed it: the embedding supplies the clock, the entropy for a new
//! replica, the transport and the [`Storage`].
//!
//! # Vision
//!
//! "A and B contain filtered replicas of each other [...] unidirectionally
//! synced and then A can do a reduction or derivation over both"; no message
//! protocol between processes; the browser is a replica; a record is "a
//! time and a place, and a fact" (a replica); which times include which is in band;
//! invalid actions stay facts; durability kinds declared in band; a draft
//! has identity from its creation in the browser and its sent status is
//! derived from causality. From Max's database notes: "derived views run on
//! the backend's copy of all clients synchronized records, producing derived
//! state as at some transaction timestamp; the result is replicated back out
//! to the clients", and "I don't count my newly submitted state as valid
//! [...] until I've received the results of my streaming query *as at* a
//! time strictly later".
//!
//! # Not built yet
//!
//! - A "kept until processed" durability, which seeds make possible: a
//!   record behind a seed could be collected, but a build that folds it
//!   differently could then not refold it, so every folded record is kept.
//! - A follower that runs the decider's fold itself ("if desired, the
//!   derived part can run on any client"): the follower would hold the
//!   decider's records rather than its rows. The types allow it; nothing
//!   uses it.
//! - Incremental views: a [`Publisher`] is given whole row sets. It passes
//!   over what two of them share, which is only what the embedding kept from
//!   one to the next.

mod decider;
mod log;
mod record;
mod storage;
mod time;
mod view;

pub use decider::{Decider, Diverged, Divergence, Error, Open, Opened, Snapshot, Standing, Status};
pub use log::{Log, Restored};
pub use record::{Durability, Folding, Included, Live, Record, Schema, Unread, What};
pub use storage::{Memory, Seed, Seeds, Storage};
pub use time::{EventId, ParseError, ReplicaId, Time, Timestamp};
pub use view::{
    Digested, Down, Hold, Mirror, Missed, Never, Publisher, RowDigest, Step, Up, View, Want,
};
