//! Live progress beside the facts: what each running thing has streamed so
//! far, kept until it ends so a tab that relinks can resume from its offset.

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use harness_core::live::Live;
pub use harness_face_tab::{Running, Stream};

/// The most of one running thing's text kept, in bytes: past it, only the
/// newest half stays, so a command that prints for ever costs no more. No
/// reply is this long.
const KEPT: usize = 1 << 20;

/// Every running thing's progress so far: one text per [`Stream`].
///
/// The brain [starts](Feed::start) one before its first fact is appended,
/// [pushes](Feed::push) each piece as it arrives, and [ends](Feed::end) it
/// once the record that completes it is stored, which holds what
/// matters of it. Nothing here is a fact, and a restart loses it all: each
/// start is a new attempt, numbered from the clock as the feed was made,
/// so a restarted brain's offsets never read as the old one's. Each change
/// rings whoever [listens](Feed::listen).
#[derive(Clone)]
pub struct Feed(Arc<Inner>);

struct Inner {
    streams: Mutex<Streams>,
    bell: Bell,
}

/// What runs now, each with its stream and its text so far.
pub(crate) struct Streams {
    next: u64,
    pub(crate) running: HashMap<Running, (Stream, String)>,
}

impl Default for Feed {
    /// A feed whose first attempt is the clock's microseconds now, later
    /// than any a brain that ran before on this machine numbered (it would
    /// have to start more streams than microseconds passed), and within the
    /// integers a page's JSON reads exactly (2^53, for two centuries more).
    fn default() -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_micros()).unwrap_or(u64::MAX));
        Feed(Arc::new(Inner {
            streams: Mutex::new(Streams {
                next: now,
                running: HashMap::new(),
            }),
            bell: Bell::default(),
        }))
    }
}

impl Feed {
    pub fn start(&self, running: Running) {
        let mut streams = self.lock();
        let attempt = streams.next;
        streams.next += 1;
        streams
            .running
            .insert(running, (Stream { running, attempt }, String::new()));
    }

    pub fn push(&self, live: Live) {
        let of = Running::of(&live);
        let (Live::Model { chunk: piece, .. } | Live::Call { chunk: piece, .. }) = live;
        let Streams { next, running } = &mut *self.lock();
        if let Some((stream, text)) = running.get_mut(&of) {
            text.push_str(&piece);
            if text.len() > KEPT {
                // Offsets into it begin again, so it is a new attempt.
                stream.attempt = *next;
                *next += 1;
                text.drain(..text.ceil_char_boundary(text.len() - KEPT / 2));
            }
            self.0.bell.ring(|| Wake::Live);
        }
    }

    pub fn end(&self, running: Running) {
        if self.lock().running.remove(&running).is_some() {
            self.0.bell.ring(|| Wake::Live);
        }
    }

    /// What `running` has streamed so far, as much of it as is kept.
    pub fn so_far(&self, running: Running) -> Option<String> {
        let streams = self.lock();
        streams.running.get(&running).map(|(_, text)| text.clone())
    }

    /// Wake `link` on each change from now on, until it hangs up.
    pub(crate) fn listen(&self, link: Sender<Wake>) {
        self.0.bell.listen(link);
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Streams> {
        self.0.streams.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Why a link wakes.
pub(crate) enum Wake {
    /// The rows moved on, or the face closed or opened.
    Shown,
    /// A stream grew or ended.
    Live,
    /// Its tab said something.
    Tab(tungstenite::Message),
    /// Its tab's socket ended.
    Gone,
}

/// The links to wake on a change: each a sender, dropped once its link has
/// hung up.
#[derive(Default)]
pub(crate) struct Bell(Mutex<Vec<Sender<Wake>>>);

impl Bell {
    pub(crate) fn listen(&self, link: Sender<Wake>) {
        self.lock().push(link);
    }

    /// Wake every link, saying `why`.
    pub(crate) fn ring(&self, why: fn() -> Wake) {
        self.lock().retain(|link| link.send(why()).is_ok());
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Sender<Wake>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}
