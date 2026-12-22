//! Tool sets: what a limb does, each opened from one of its definition's
//! offers ([`harness_core::limb::Offer`]).

use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use harness_core::call::{Call, Outcome, Owner};
use harness_core::id::CallId;
use harness_core::limb::{self, Moved, Offer};
use harness_runtime::Cancel;

use crate::{Limit, Report, Rows, Voice};

/// One tool set as a limb runs it: its tools, the instructions for using
/// them, and what it does with the brain's rows.
///
/// Each is opened from its offer on its own ([`Open`]), and every call
/// whose tool it has is dispatched to it by name. The limb runs each call
/// on a thread of its own, in the order its agent wrote them
/// ([`crate::Calls`]), and a panic in [`ToolSet::run`] settles the call as
/// failed; a panic anywhere else fails only that step of the set.
pub trait ToolSet: Send + Sync {
    /// Its tools and instructions: what a new link hears of it. A set whose
    /// description changes between links says so with
    /// [`crate::Voice::redescribe`], and the limb dispatches calls to the
    /// tools it last described.
    fn describe(&self) -> limb::ToolSet;

    /// The sets it runs besides its own ([`limb::part_of`] it).
    fn parts(&self) -> Vec<limb::ToolSet> {
        Vec::new()
    }

    /// Take a new version of its offer's settings, which may still be
    /// those it has.
    fn define(&self, _config: &str) -> Result<(), String> {
        Ok(())
    }

    /// Act on the brain's rows as they now stand, other than the calls:
    /// the resources to watch, the directories to make ready. `connected`:
    /// the rows begin a link. Never blocks on a call.
    fn apply(&self, _rows: &Rows, _connected: bool) {}

    /// Whether running `tool` again, after an instance was cut off while
    /// running it, is the same as running it once.
    fn rerun(&self, _tool: &str) -> bool {
        false
    }

    /// What of a program's calls of `tool` runs one after another, in the
    /// order it made them: those with the same answer here. The rest run
    /// side by side.
    fn line(&self, _tool: &str, _input: &[u8]) -> Option<String> {
        None
    }

    /// Run one call to its outcome, or, once [`Running::moving`] is
    /// requested, to a point where all it waits on is outside the limb's
    /// memory, if its tool [`ToolSet::moves`].
    fn run(&self, call: &Running<'_>, report: &mut Report) -> Ran;

    /// Whether a running call of `tool` can move onto another build
    /// ([`harness_core::limb::Moved`]): its [`ToolSet::run`] answers
    /// [`Running::moving`] with [`Ran::Moved`] within moments, and
    /// [`ToolSet::resume`] runs it on. A call of any other tool keeps the
    /// limb on its build until it settles.
    fn moves(&self, _tool: &str) -> bool {
        false
    }

    /// Why the limb must stay on its build for now, if it must: something
    /// it does that cannot move, such as a clone being made.
    fn stays(&self) -> Option<String> {
        None
    }

    /// Once no call of it runs, as the limb moves onto another build: stop
    /// its own threads and say everything it holds only in memory, which
    /// the new build's set opens with ([`Opening::carried`]).
    fn carry(&self) -> Result<String, String> {
        Ok(String::new())
    }

    /// Run on a call that moved from an earlier image or build, from the
    /// `state` and descriptors its [`Ran::Moved`] gave, as `run` would
    /// have.
    fn resume(
        &self,
        _call: &Running<'_>,
        _state: &str,
        _fds: Vec<OwnedFd>,
        report: &mut Report,
    ) -> Ran {
        Ran::Settled(report.failed("This build of the limb cannot run on a call that moved."))
    }

    /// Once no call runs and the limb is ending: end what it started, and
    /// wait until it has.
    fn close(&self) {}
}

/// How a call ran: settled, or stopped to move onto another build.
pub enum Ran {
    Settled(Outcome),
    /// Stopped where all it waits on is outside the limb's memory: what
    /// its set needs to run it on ([`harness_core::limb::Moved::state`]),
    /// and the descriptors it holds.
    Moved {
        state: String,
        fds: Vec<OwnedFd>,
    },
}

impl From<Outcome> for Ran {
    fn from(outcome: Outcome) -> Ran {
        Ran::Settled(outcome)
    }
}

/// How a tool set is opened from its offer: what it returns on failure is
/// why, which the limb says in the set's description.
pub type Open = fn(&Offer, &Opening) -> Result<Arc<dyn ToolSet>, String>;

/// Whether a set of this build can open on what another build's set
/// carried, and run on its moved calls: `--check`, which reads and touches
/// nothing else.
pub type Check = fn(&Offer, &str, &[&Moved]) -> Result<(), String>;

/// A kind of tool set a limb's build can open, by name.
pub struct Kind {
    pub name: &'static str,
    pub open: Open,
    pub check: Check,
}

/// The [`Check`] of a set that carries nothing and moves no call.
pub fn carries_nothing(offer: &Offer, _state: &str, moved: &[&Moved]) -> Result<(), String> {
    match moved.first() {
        None => Ok(()),
        Some(m) => Err(format!(
            "the set `{}` cannot run on the call {} that moved",
            offer.set, m.id
        )),
    }
}

/// What a tool set opens with.
pub struct Opening {
    pub voice: Arc<Voice>,
    /// Its own directory in the limb's state, made.
    pub state: PathBuf,
    /// What it carried from the image or build the limb moved from
    /// ([`ToolSet::carry`]), if it moved.
    pub carried: Option<String>,
    /// The calls that moved with it, which [`ToolSet::resume`] runs on:
    /// what they hold is theirs, not left over.
    pub moved: Vec<CallId>,
}

/// One call as a tool set runs it.
pub struct Running<'a> {
    pub id: CallId,
    pub call: &'a Call,
    /// The call's arguments: its input without its [`harness_core::call::SUMMARY`].
    pub input: &'a [u8],
    /// Who the call is for now ([`harness_core::limb::LimbRow::Call`]).
    pub owner: Option<Owner>,
    /// The caller's working directory, as the brain named it.
    pub dir: Option<&'a Path>,
    /// Stop it, gracefully, by the cancel's deadline.
    pub cancel: &'a Cancel,
    /// Requested when the limb moves onto another build: a call of a tool
    /// that [`ToolSet::moves`] returns [`Ran::Moved`] within moments, and
    /// one already ending just settles.
    pub moving: &'a Cancel,
    pub limit: &'a Limit,
    pub(crate) shutting_down: &'a AtomicBool,
}

impl Running<'_> {
    /// Whether the limb is shutting down, which is why a call stopped.
    pub fn shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::SeqCst)
    }
}

/// The offer of the tool set `set` with `settings`, as its `config`.
pub fn offer(set: &str, settings: &impl serde::Serialize) -> Result<Offer, String> {
    Ok(Offer {
        set: set.into(),
        config: serde_json::to_string(settings)
            .map_err(|e| format!("the settings of `{set}`: {e}"))?,
    })
}

/// An offer's settings: its `config` as JSON, the default when it is empty.
pub fn settings<T: serde::de::DeserializeOwned + Default>(config: &str) -> Result<T, String> {
    if config.trim().is_empty() {
        return Ok(T::default());
    }
    serde_json::from_str(config).map_err(|e| format!("its settings: {e}"))
}
