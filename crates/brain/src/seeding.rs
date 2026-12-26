//! Keeping seeds of the brain's state, so its next start folds little.
//!
//! The loop only takes a snapshot, which shares the state with it, and a
//! thread encodes that into a file ([`harness_store::Shelf`]), however long
//! it takes, while the loop goes on committing records. Once the file is
//! whole the loop names it a seed, in a commit as small as a record's
//! ([`Store::name`]), and a thread deletes the files it replaced. One seed is
//! written at a time: one falling due meanwhile is taken once that one ends,
//! as of the newest record then.
//!
//! Its first job is to ask the build that going back would start what it keys
//! its seeds by, which can take as long as a busy disk takes to read that
//! build, and then to delete the seeds that neither build will open.
//!
//! One that fails is tried again after [`RETRY`], and one that takes longer
//! than [`SLOW`] is given up. Each says so on stderr, as the kind `storage`
//! that `dev/signals` reads and `dev/tell` tells the harness's engineer
//! of. A write the disk never answers cannot be ended, only left: until it
//! ends, it holds its snapshot in memory, and no other seed is written.
//!
//! A brain shutting down for good writes one as of its last record, and
//! waits up to [`LAST`] for it, so its next start folds nothing. One handing
//! over gives up the seed it is writing, since every agent is waiting: the
//! seed before it stands, for a way back.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use harness_core::schema;
use harness_store::{Error, Shelf, Store, Written};

/// How many of its own records the brain writes between seeds: about the
/// most a restart folds.
pub const EVERY: u64 = 5_000;

/// How long after a seed failed the next is tried. Each writes the state
/// whole, so trying at once would keep a disk in trouble busy.
const RETRY: Duration = Duration::from_secs(10 * 60);

/// How long a seed may take to write. Work's, 430 MB, takes a minute or two
/// when the disk is busy.
const SLOW: Duration = Duration::from_secs(10 * 60);

/// How long a brain shutting down for good waits for its last seed.
const LAST: Duration = Duration::from_secs(2 * 60);

/// How long a brain handing over waits for the seed it gives up: far more
/// than a disk that answers takes to sync what was last written.
const GIVE_UP: Duration = Duration::from_secs(5);

/// How long it waits between looks at a thread it waits for.
const LOOK: Duration = Duration::from_millis(20);

/// Seeds of the brain's state, and the work on them in progress.
pub struct Seeding {
    shelf: Shelf,
    /// The fold of the build that going back would start, whose newest seed
    /// is kept; none while it isn't known, and every other fold's stay.
    back: Option<String>,
    every: u64,
    /// The record the newest seed kept is as of, if there is one.
    last: Option<u64>,
    /// When the last one failed, until one is kept.
    failed: Option<Instant>,
    job: Option<Job>,
}

/// A thread working on the shelf, and its stop.
struct Job {
    work: Work,
    started: Instant,
    stop: Arc<AtomicBool>,
}

enum Work {
    /// Asking the build that going back would start for its fold.
    Asking(JoinHandle<Option<String>>),
    Writing {
        /// The record it is a seed as of.
        n: u64,
        thread: JoinHandle<Result<Written, Error>>,
    },
    /// Deleting the files of seeds replaced.
    Sweeping(JoinHandle<()>),
}

impl Job {
    fn finished(&self) -> bool {
        match &self.work {
            Work::Asking(thread) => thread.is_finished(),
            Work::Writing { thread, .. } => thread.is_finished(),
            Work::Sweeping(thread) => thread.is_finished(),
        }
    }
}

impl Seeding {
    /// Seeds of `decider`'s state, one every `every` records from the one
    /// it opened from, beside the newest of the fold that `back` gives, on
    /// a thread of its own.
    pub fn new(
        decider: &schema::Brain<Store>,
        back: impl FnOnce() -> Option<String> + Send + 'static,
        every: u64,
    ) -> Seeding {
        Seeding {
            shelf: decider.storage().shelf(),
            back: None,
            every,
            last: decider.seeded(),
            failed: None,
            job: Some(Job {
                stop: Arc::new(AtomicBool::new(false)),
                started: Instant::now(),
                work: Work::Asking(thread::spawn(back)),
            }),
        }
    }

    /// Take in what a thread finished, give up a write that is too slow,
    /// and start a seed if one is due and nothing is in progress.
    pub fn tend(&mut self, decider: &schema::Brain<Store>) {
        self.settle(decider);
        if let Some(job) = &self.job
            && job.started.elapsed() > SLOW
            && !job.stop.swap(true, Ordering::Relaxed)
        {
            let slow = format!(
                "after {} minutes; until the disk answers, no other is written",
                SLOW.as_secs() / 60
            );
            match job.work {
                // It has a limit of its own, and says so.
                Work::Asking(_) => {}
                Work::Writing { n, .. } => self.kept_none(
                    n,
                    &format!("it is not written {slow}, and it stays in memory"),
                ),
                Work::Sweeping(_) => {
                    errln!("harness-brain: old seeds of its state are not deleted {slow}")
                }
            }
        }
        let due = decider.head().n - self.last.unwrap_or(0) >= self.every;
        let waits = self.failed.is_some_and(|at| at.elapsed() < RETRY);
        if self.job.is_none() && due && !waits {
            self.start(decider);
        }
    }

    /// Keep a seed as of the newest record, waiting up to [`LAST`] for it.
    pub fn finish(&mut self, decider: &schema::Brain<Store>) {
        // One written whole just now may be as of the newest record.
        self.settle(decider);
        self.ask_no_more();
        let head = decider.head().n;
        if self.last.is_none_or(|last| head > last) {
            if !self.stop(LAST) {
                return;
            }
            self.start(decider);
        }
        let until = Instant::now() + LAST;
        while self.job.is_some() {
            self.settle(decider);
            if Instant::now() >= until {
                // Deleting files can be left to the next start.
                if self.last != Some(head) {
                    self.kept_none(
                        head,
                        &format!("it is not written after {}s", LAST.as_secs()),
                    );
                }
                return;
            }
            thread::sleep(LOOK);
        }
    }

    /// Give up what is in progress, for a brain handing over.
    pub fn give_up(&mut self) {
        self.ask_no_more();
        self.stop(GIVE_UP);
    }

    /// Leave the build asked for its fold to itself, for a brain that stops:
    /// it touches nothing here, and the next start asks again.
    fn ask_no_more(&mut self) {
        self.job.take_if(|job| matches!(job.work, Work::Asking(_)));
    }

    /// Stop what is in progress, if anything is, and wait until its thread
    /// touches nothing more. False if the disk holds it for longer than
    /// `within`: it is left to itself, and touches nothing once the disk
    /// answers but the file it was writing, which no other process uses.
    fn stop(&mut self, within: Duration) -> bool {
        let Some(job) = self.job.take() else {
            return true;
        };
        job.stop.store(true, Ordering::Relaxed);
        let until = Instant::now() + within;
        while !job.finished() && Instant::now() < until {
            thread::sleep(LOOK);
        }
        if let Work::Writing { n, .. } = &job.work {
            errln!("harness-brain: gave up a seed of its state as of record {n}, to stop");
        }
        let finished = job.finished();
        if !finished {
            errln!(
                "harness-brain: its disk has not answered a seed's thread for {}s: it goes on \
                 without it",
                within.as_secs()
            );
        }
        finished
    }

    /// Take in the thread in progress, if it has finished: delete the seeds
    /// that nothing will open, now that the way back's fold is known, or
    /// name the seed it wrote, and delete those that replaces.
    fn settle(&mut self, decider: &schema::Brain<Store>) {
        let Some(job) = self.job.take_if(|job| job.finished()) else {
            return;
        };
        let store = decider.storage();
        let (n, thread) = match job.work {
            Work::Asking(thread) => {
                // If it panicked, which it said, the fold isn't known.
                self.back = thread.join().ok().flatten();
                if let Err(why) = store.tidy(decider.fold(), self.back.as_deref()) {
                    errln!("harness-brain: old seeds of its state stay in its database: {why}");
                }
                return self.sweep(decider);
            }
            Work::Writing { n, thread } => (n, thread),
            Work::Sweeping(_) => return,
        };
        let kept = match thread.join() {
            Ok(Ok(written)) => (store.name(&written, decider.fold(), self.back.as_deref()))
                .map_err(|why| format!("naming it: {why}")),
            Ok(Err(why)) => Err(why.to_string()),
            Err(_) => Err("its thread panicked, as said above".into()),
        };
        match kept {
            Ok(()) => {
                self.last = Some(n);
                self.failed = None;
                errln!(
                    "harness-brain: kept a seed of its state in {:.1}s, as of record {n}",
                    job.started.elapsed().as_secs_f64()
                );
            }
            // Given up as too slow, which it said then.
            Err(_) if job.stop.load(Ordering::Relaxed) => self.failed = Some(Instant::now()),
            Err(why) => self.kept_none(n, &why),
        }
        self.sweep(decider);
    }

    /// Something was taken out of the state's record: give up a seed being
    /// written, which may hold it, and keep a new one soon, in place of those
    /// the sweep deletes.
    pub fn redacted(&mut self) {
        if let Some(Job {
            work: Work::Writing { .. },
            stop,
            ..
        }) = &self.job
        {
            stop.store(true, Ordering::Relaxed);
        }
        self.last = None;
        self.failed = Some(Instant::now());
    }

    /// A seed failed: say so, with what it costs.
    fn kept_none(&mut self, n: u64, why: &str) {
        self.failed = Some(Instant::now());
        let folds = match self.last {
            Some(last) => format!("the records since {last}, the newest seed's"),
            None => "every record, since there is no other".into(),
        };
        errln!(
            "harness-brain: kept no seed of its state as of record {n}: {why}. A restart folds \
             {folds}; it tries again {} minutes on if it still runs",
            RETRY.as_secs() / 60
        );
    }

    fn start(&mut self, decider: &schema::Brain<Store>) {
        let snapshot = decider.snapshot();
        let shelf = self.shelf.clone();
        let stop = Arc::new(AtomicBool::new(false));
        self.job = Some(Job {
            stop: Arc::clone(&stop),
            started: Instant::now(),
            work: Work::Writing {
                n: snapshot.n(),
                thread: thread::spawn(move || {
                    crate::yield_this_thread();
                    shelf.write(snapshot.n(), &stop, |to| snapshot.write(to))
                }),
            },
        });
    }

    /// Start deleting the files here that no seed names: seeds replaced,
    /// and what a write cut short left. Those that hold what was taken out of
    /// the record go too: the state in memory may hold words of its own (a
    /// tab's address, say) until it is folded again.
    fn sweep(&mut self, decider: &schema::Brain<Store>) {
        let keeps_out = decider.state().keeps_out();
        let named = match decider.storage().named() {
            Ok(named) => named,
            Err(why) => return errln!("harness-brain: old seeds of its state stay on disk: {why}"),
        };
        let shelf = self.shelf.clone();
        let stop = Arc::new(AtomicBool::new(false));
        self.job = Some(Job {
            stop: Arc::clone(&stop),
            started: Instant::now(),
            work: Work::Sweeping(thread::spawn(move || {
                crate::yield_this_thread();
                match shelf.sweep(&named, keeps_out.as_ref(), &stop) {
                    Ok(0) => {}
                    Ok(_) => outln!(
                        "harness-brain: swept a seed of its state, which held what was redacted: until \
                         one doesn't, a restart folds every record"
                    ),
                    Err(Error::Stopped) => {}
                    Err(why) => {
                        errln!("harness-brain: old seeds of its state stay on disk: {why}");
                    }
                }
            })),
        });
    }
}
