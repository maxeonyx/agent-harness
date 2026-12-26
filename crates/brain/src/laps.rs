//! How long each step of the loop takes. Everyone waits for the loop, Max's
//! page included, so a step that holds it says so in the journal. One that
//! computed for a second is a fault in the harness, and `dev/signals` tells of
//! it once per kind of step. A shorter one is only written down: a virtual
//! machine's clock of what a thread computed counts the time its host gave to
//! others, and where the guest isn't told of that (WSL), the same work can seem
//! to take ten times as long. One that only waited, for the disk or for a turn
//! on the CPU, may be the machine's doing, so it is only written down too.
//!
//! One that never ends leaves every agent waiting, so systemd's watchdog
//! ends a brain that has ended no step for [`HUNG`], and starts it again.

use std::time::{Duration, Instant};

use harness_core::state::{State, Todo};
use harness_runtime::watchdog;

use crate::brain::Event;

/// How much computing in one step is said.
const COMPUTED: Duration = Duration::from_millis(200);
/// How much waiting in one step is said.
const WAITED: Duration = Duration::from_secs(1);

/// How long the loop may go without ending a step. The longest step on work's
/// brain was 5 s, over a day of a machine short of memory and disk (24 Dec
/// 2026). A record a full disk refuses is not one: it says it is alive as it
/// tries again.
pub const HUNG: Duration = Duration::from_secs(10 * 60);

/// The step under way: when it began, and what this thread had computed.
pub struct Laps(Instant, Duration);

impl Laps {
    pub fn begin() -> Laps {
        Laps(Instant::now(), computed())
    }

    /// End the step under way, which was `doing`, and begin the next.
    pub fn lap(&mut self, doing: impl FnOnce() -> String) {
        let Laps(at, before) = std::mem::replace(self, Laps::begin());
        watchdog::alive();
        let took = self.0.duration_since(at);
        let computed = self.1.saturating_sub(before);
        let waited = took.saturating_sub(computed);
        if computed >= COMPUTED {
            errln!(
                "harness-brain: everyone waited while it computed for {:.2} s, {}",
                computed.as_secs_f64(),
                doing()
            );
        } else if waited >= WAITED {
            errln!(
                "harness-brain: held up for {:.2} s by the disk or the CPU, {}",
                waited.as_secs_f64(),
                doing()
            );
        }
    }
}

/// How long this thread has run on a CPU.
fn computed() -> Duration {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: it writes only the timespec it is given. The clock exists on
    // every Linux; where it did not, the time would stay zero.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut time) };
    Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
}

/// What doing `todo` is called: a call by its tool.
pub fn todo(state: &State, todo: &Todo) -> String {
    match todo {
        Todo::Dispatch(call) | Todo::Settle(call) | Todo::Interrupt(call) => {
            let tool = state.call(*call).map_or("", |c| &c.call.tool);
            format!("on a call of `{tool}`")
        }
        _ => {
            let whole = format!("{todo:?}");
            let kind = whole.split(|c: char| !c.is_alphanumeric()).next();
            format!("on `{}`", kind.unwrap_or(&whole))
        }
    }
}

/// What hearing `event` is called.
pub fn event(event: &Event) -> &'static str {
    match event {
        Event::Link(..) => "hearing a limb",
        Event::FirstByte(_) => "hearing a request begin",
        Event::Finished(..) => "hearing a request end",
        Event::Usage(..) => "hearing the plan's usage",
        Event::Refreshed(..) => "hearing a context is kept cached",
        Event::Signal(_) => "hearing a signal",
        Event::Roles(_) => "hearing the role files",
        Event::Tab(_) => "hearing a tab",
        Event::Program(..) => "hearing a program",
        Event::Looked(..) => "hearing a look-up",
        Event::Swept(..) => "hearing a sweep",
        Event::Fetched(..) | Event::Searched(..) => "hearing the web",
    }
}
