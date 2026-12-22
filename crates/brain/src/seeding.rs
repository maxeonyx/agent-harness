//! Keeping seeds of the brain's state, so its next start folds little.
//!
//! The loop only takes a snapshot, which shares the state with it. A thread
//! encodes and writes that ([`harness_store::Shelf`]), however long it
//! takes, while the loop goes on committing records. One seed is written at
//! a time: one falling due meanwhile is taken once that one ends, as of the
//! newest record then.
//!
//! A brain shutting down for good writes one as of its last record, and
//! waits for it, so its next start folds nothing. One handing over gives up
//! the seed it is writing, since every agent is waiting: the seed before it
//! stands, for a way back.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use harness_core::schema;
use harness_store::{Shelf, Store};

/// How many of its own records the brain writes between seeds: about the
/// most a restart of its build folds.
pub const EVERY: u64 = 5_000;

/// Seeds of the brain's state, and the one being written.
pub struct Seeding {
    shelf: Shelf,
    every: u64,
    /// The record the newest seed taken is as of, 0 with none.
    last: u64,
    writing: Option<Writing>,
}

struct Writing {
    thread: JoinHandle<()>,
    stop: Arc<AtomicBool>,
}

impl Seeding {
    /// Seeds of `decider`'s state, one every `every` records from the one
    /// it opened from. It first deletes the seeds nothing will open, which
    /// can hold up a commit, so it comes before the brain serves.
    pub fn new(decider: &schema::Brain<Store>, every: u64) -> Seeding {
        let shelf = decider.storage().shelf(decider.build());
        if let Err(why) = shelf.tidy() {
            errln!("harness-brain: old seeds of its state are left on disk: {why}");
        }
        Seeding {
            shelf,
            every,
            last: decider.seeded().unwrap_or(0),
            writing: None,
        }
    }

    /// Start writing a seed if one is due and none is being written.
    pub fn tend(&mut self, decider: &schema::Brain<Store>) {
        let busy = (self.writing.as_ref()).is_some_and(|w| !w.thread.is_finished());
        if !busy && decider.head().n - self.last >= self.every {
            self.start(decider);
        }
    }

    /// Keep a seed as of the newest record, and wait for it.
    pub fn finish(&mut self, decider: &schema::Brain<Store>) {
        if decider.head().n > self.last {
            self.give_up();
            self.start(decider);
        }
        self.wait();
    }

    /// Give up the seed being written, if one is, and wait until its thread
    /// touches nothing more: at most the sync of what it last wrote.
    pub fn give_up(&mut self) {
        if let Some(writing) = &self.writing {
            writing.stop.store(true, Ordering::Relaxed);
        }
        self.wait();
    }

    fn wait(&mut self) {
        if let Some(writing) = self.writing.take() {
            // A panic there has said so, and cost only the seed.
            let _ = writing.thread.join();
        }
    }

    fn start(&mut self, decider: &schema::Brain<Store>) {
        let snapshot = decider.snapshot();
        let stop = Arc::new(AtomicBool::new(false));
        self.last = snapshot.n();
        let thread = thread::spawn({
            let (shelf, stop) = (self.shelf.clone(), Arc::clone(&stop));
            move || {
                yield_to_the_loop();
                let started = Instant::now();
                match shelf.keep(snapshot.n(), &stop, |to| snapshot.write(to)) {
                    Ok(()) => errln!(
                        "harness-brain: kept a seed of its state in {:.1}s, as of record {}",
                        started.elapsed().as_secs_f64(),
                        snapshot.n()
                    ),
                    Err(_) if stop.load(Ordering::Relaxed) => errln!(
                        "harness-brain: gave up a seed of its state as of record {}, to stop",
                        snapshot.n()
                    ),
                    Err(why) => errln!(
                        "harness-brain: kept no seed of its state as of record {} ({why}), so a \
                         restart folds the records since the one before",
                        snapshot.n()
                    ),
                }
            }
        });
        self.writing = Some(Writing { thread, stop });
    }
}

/// Give this thread's turns at the CPU and the disk to the brain's others.
/// The disk's idle class would go further, but the filesystem makes a
/// record's sync wait for a seed's bytes, which other work could then
/// starve.
fn yield_to_the_loop() {
    // SAFETY: setpriority takes three integers and touches no memory. 0 is
    // the calling thread.
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 19) };
    crate::disk_priority(0, true);
}
