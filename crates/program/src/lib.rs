//! A session's program: everything that decides and renders a session's
//! requests beyond what the core's fold fixes. The brain only calls it.
//!
//! - [`render`]: what a request renders beyond the results it must, and
//!   the wording of everything the harness says to a model.
//! - [`looking`]: Max's words, with what filled his window as he said them.
//! - [`carry`]: a compaction: what the agent is told before it packs, and
//!   the message its new context opens with.
//! - [`onward`]: what a task whose turn it is to send does next, from how
//!   its last request ended.
//! - [`policy`]: retries and backoff, breakpoint placement, fan-out gating
//!   on first byte, and how long things get to stop.
//! - [`filter`]: what a task goes back to when a safety filter stops its
//!   response, and what it is told.
//! - [`meta`], [`max`], [`web`], [`history`]: the tool sets the brain implements itself,
//!   their tools and what their calls mean.
//! - [`redact`]: taking a secret out of all that is stored, for good.
//! - [`kept`]: what an agent's programs keep for its later ones.
//! - [`open`]: `read` and `write`, which open what each set gives.
//!
//! **The boundary.** The crate does no I/O: no files, processes, sockets,
//! clocks or entropy, only functions of the state, values and times it is
//! given. It depends on nothing that does, so it builds for `wasm32`,
//! like the core it is written against. A session's program can then
//! become a module of its own (Max: "WASM modules later [...] we should
//! try to do the separation, but we can keep it Rust") by moving this
//! seam, not by finding it.
//!
//! What the provider requires of a request (its identity line) is the
//! provider's, and given to [`render::root`] by the caller.

pub mod carry;
pub mod filter;
pub mod history;
pub mod kept;
pub mod letters;
pub mod limit;
pub mod looking;
pub mod max;
pub mod meta;
pub mod onward;
pub mod open;
pub mod page;
pub mod policy;
pub mod redact;
pub mod render;
pub mod run;
pub mod said;
pub mod settings;
pub mod shown;
pub mod warm;
pub mod web;
