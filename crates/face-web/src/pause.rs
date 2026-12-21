//! Max's pause, which a relaunch waits for before it switches builds: when
//! he last acted on the page, and the build waiting, if one is.
//!
//! What he does reaches the face as a record from his tab (a draft as he
//! types, a message he sends) or as a dictation, so the face is where his
//! input is seen; how many dictations it relays is [`Face::dictating`].
//! Reading is not input: opening or scrolling a chat sends nothing, and a
//! switch leaves the page as it is.
//!
//! A relaunch whose build is ready asks `POST /pause?waiting=COMMIT` about
//! once a second while it waits, and the page shows that build with a
//! button; a click on it (`POST /switch`) says to switch now, which the
//! relaunch reads at its next ask. An ask without `waiting` says it waits
//! no longer, and a build not asked about for [`LAPSE`] is no longer
//! waiting: its relaunch ended.
//!
//! [`Face::dictating`]: crate::Face::dictating

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// How long a waiting build is shown with no ask from its relaunch.
const LAPSE: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(crate) struct Pause(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    /// When Max last acted, if he has since this face began.
    input: Option<Instant>,
    waiting: Option<Waiting>,
}

struct Waiting {
    commit: String,
    asked: Instant,
    /// Max clicked to switch now.
    switch: bool,
}

impl Pause {
    /// Max acted now.
    pub(crate) fn acted(&self) {
        self.lock().input = Some(Instant::now());
    }

    /// A relaunch's ask, with the build it waits to switch to, if it still
    /// waits, while `dictating` dictations are relayed: how long Max has
    /// been quiet, in seconds (`null` if he hasn't acted since this face
    /// began), how many dictations are open, and whether he clicked to
    /// switch now. And whether what the page shows changed.
    pub(crate) fn ask(&self, waiting: Option<&str>, dictating: usize) -> (Value, bool) {
        let mut inner = self.lock();
        let before = shown(&inner);
        let now = Instant::now();
        inner.waiting = match (waiting, inner.waiting.take()) {
            (Some(commit), Some(w)) if w.commit == commit => Some(Waiting { asked: now, ..w }),
            (Some(commit), _) => Some(Waiting {
                commit: commit.into(),
                asked: now,
                switch: false,
            }),
            (None, _) => None,
        };
        let answer = json!({
            "quiet": inner.input.map(|at| at.elapsed().as_secs()),
            "dictating": dictating,
            "switch": inner.waiting.as_ref().is_some_and(|w| w.switch),
        });
        (answer, shown(&inner) != before)
    }

    /// Max clicked to switch now: whether a build was waiting.
    pub(crate) fn switch(&self) -> bool {
        let mut inner = self.lock();
        inner.waiting.as_mut().map(|w| w.switch = true).is_some()
    }

    /// Forget a waiting build its relaunch stopped asking about: whether
    /// there was one.
    pub(crate) fn lapse(&self) -> bool {
        let mut inner = self.lock();
        let lapsed = inner.waiting.as_ref().is_some_and(|w| w.asked.elapsed() > LAPSE);
        if lapsed {
            inner.waiting = None;
        }
        lapsed
    }

    /// What the page shows: the build waiting, and whether Max clicked to
    /// switch to it, or `null`.
    pub(crate) fn shown(&self) -> Value {
        shown(&self.lock())
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn shown(inner: &Inner) -> Value {
    match &inner.waiting {
        Some(w) => json!({ "commit": w.commit, "switching": w.switch }),
        None => Value::Null,
    }
}
