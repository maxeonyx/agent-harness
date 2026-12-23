//! Model calls: one request to the provider, and what it cost.

use serde::{Deserialize, Serialize};

use crate::context::{Entry, EntryId, Message, Role, Span};
use crate::id::{TaskId, Timestamp, ValueId};
use crate::role::Effort;

/// One request to the provider, as sent.
///
/// **Concept.** The honest account of a nondeterministic step, from which
/// everything about cost and cache is derived rather than tracked: which
/// context it sent (its [`base`](ModelCall::base) and the messages it
/// [appended](ModelCall::appends), whose last is its [head](ModelCall::head)),
/// what those messages were rendered from ([`ModelCall::renders`]), where it
/// asked the provider to cache, when the response began and ended, how it
/// ended, and what the provider reported. Every turn and retry is one. A
/// request that only keeps a prefix cached adds no context and moves no
/// task, so it is not one: it is a fact of the request it repeats
/// ([`ModelCallEvent::Refreshed`]).
///
/// A request names its base and carries its new messages, so its head is
/// computed, never stated: it cannot claim a context that does not grow
/// from the one its task has, and the fold learns the new entries from it.
///
/// It is Bx's build record. The task's role and binding are the
/// definition, the head's [`EntryId`] is the resolved input's content
/// identity, the response is the output, and timing, usage and quota are
/// the execution evidence. Several model calls on one head (a retry after a
/// failure, a resend after a crash) expose the model's
/// nondeterminism instead of hiding it, as one Bx definition with several
/// records does; with the model or effort changed between them, they are
/// one input under two definitions. Unlike Bx,
/// the output can never be re-derived, so it *is* the history; and the
/// provider's cache is a store the harness neither owns nor can address, so
/// warmth is inferred from these records, not looked up.
///
/// **Provider wire** (spike, 2026-10-16, on the subscription):
/// - Only the parent's breakpoints write cache entries a child can read. A
///   child needs no breakpoint at the fork point: a breakpoint on its own
///   tail finds the parent's entry by lookback. So the fork point must be
///   marked on the parent's request, before anyone knows it will be forked;
///   placing breakpoints at the end of the root, at the latest branch point
///   on the head's chain, and at the tail covers it.
/// - An entry becomes readable when the writing response's `message_start`
///   arrives ([`ModelCallEvent::FirstByte`]). Requests sent before that all
///   miss and each pays a full write, so N siblings over a cold prefix are
///   sent one first, then the rest at its first byte.
/// - Prefixes under about 1k tokens are not cached, silently.
/// - Every response reports the plan's 5h and 7d utilisation ([`Quota`]).
///
/// **Vision.** Cache-aware forking; keep-alive vs cache-expiry compaction as
/// an expected-value decision (critique §4); analytics and timesheets; the
/// throbber's "sent, no first byte yet" vs "streaming"; restart (a request
/// sent by an earlier brain with no end was lost and is sent again, since
/// nothing it produced was appended); the subscription's usage window.
///
/// **Existing harnesses.** Oh My Pi's cache warmer refreshes a cache
/// shortly before expiry when the continuation probability times the miss
/// cost, minus the refresh cost, clears five cents
/// (`ref-oh-my-pi/packages/coding-agent/src/session/cache-warmer.ts:216`),
/// per session; Pi refreshes at 90% of the TTL
/// (`ref-pi/packages/coding-agent/src/core/cache-warmer.ts:27`); OpenCode
/// and Goose place breakpoints and count usage afterwards. Here the prefix,
/// not the session, is the thing that is warm, so the same decision sees
/// every task sharing it, and has two more options: compact now, or let a
/// fork's reads keep it warm.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCall {
    pub task: TaskId,
    /// The context this request extends: its task's head.
    pub base: EntryId,
    /// The model it named, when not the one its context's root names: Max
    /// tuned the task to another since that root
    /// ([`crate::role::Tuning`]). A request on another model reads
    /// none of its prefix's cache, so warmth is keyed by the model with the
    /// entry; and the response's model is on its record, for a face to
    /// show beside it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The messages this request appended to `base`, in order: the
    /// attachments' tool uses the harness writes, tool results, Max's words,
    /// notes. Empty for a retry of the same head.
    pub appends: Vec<Message>,
    /// What `appends` was rendered from, span by span in block order. A
    /// task has seen exactly what its requests rendered, so a request
    /// retried after a rate limit renders what arrived meanwhile, and
    /// nothing depends on the brain's positions.
    pub renders: Vec<Span>,
    /// The request's other parameters exactly as sent: `max_tokens`,
    /// thinking, and the effort its context began at.
    pub params: ValueId,
    /// Where the effort changed along the request's chain, in order: from
    /// after each entry, a user message, the level the model thinks at. The
    /// level this request ran at is the last, or with none, `params`'.
    ///
    /// Each is sent as a message in its place, and `params` keep their
    /// level, so the provider's cache of everything before it still holds.
    /// The provider binds what the model thinks to the messages before it, so
    /// each request on a context repeats the changes of the one before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub efforts: Vec<(EntryId, Effort)>,
    /// Where it asked the provider to cache: the prefix through each entry,
    /// each on the request's chain, for the provider's default lifetime. A
    /// longer lifetime is a field here when the brain's policy first asks
    /// for one.
    pub breakpoints: Vec<EntryId>,
}

impl ModelCall {
    /// The last entry sent: the identity of the whole context.
    pub fn head(&self) -> EntryId {
        self.appends
            .iter()
            .fold(self.base, |parent, message| message.id_after(parent))
    }

    /// The entries this request appended, each with its id, in order.
    pub fn entries(&self) -> Vec<(EntryId, Entry)> {
        let mut parent = self.base;
        self.appends
            .iter()
            .map(|message| {
                let id = message.id_after(parent);
                let entry = Entry::Message {
                    parent,
                    message: message.clone(),
                };
                parent = id;
                (id, entry)
            })
            .collect()
    }

    /// The entry a response with `content` is: an assistant message after
    /// the head.
    pub fn response(&self, content: ValueId) -> Entry {
        Entry::Message {
            parent: self.head(),
            message: Message {
                role: Role::Assistant,
                content,
            },
        }
    }

    pub(crate) fn values(&self, out: &mut Vec<ValueId>) {
        let ModelCall {
            task: _,
            base: _,
            model: _,
            appends,
            renders: _,
            params,
            efforts: _,
            breakpoints: _,
        } = self;
        out.extend(appends.iter().map(|m| m.content));
        out.push(*params);
    }
}

/// A fact in a model call's life.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ModelCallEvent {
    /// The request was sent. It moves its task's head to the request's head
    /// and clears what it rendered from the task's pending inputs.
    Sent(ModelCall),
    /// The response's `message_start` arrived: from here a cache entry this
    /// request wrote is readable by others.
    FirstByte,
    Ended {
        ending: Ending,
        /// What the provider reported, when it reported anything. An
        /// abandoned stream still counts what it had used.
        usage: Option<Usage>,
        quota: Option<Quota>,
    },
    /// Its prefix was sent again, for no answer, so that the provider keeps
    /// it cached while the task waits on work of its own: what that used.
    /// A build from before 24 Dec 2026 (NZDT) keeps this as
    /// [`crate::fact::Fact::Unknown`].
    Refreshed { usage: Usage },
}

impl ModelCallEvent {
    pub(crate) fn values(&self, out: &mut Vec<ValueId>) {
        match self {
            ModelCallEvent::Sent(call) => call.values(out),
            ModelCallEvent::FirstByte | ModelCallEvent::Refreshed { usage: _ } => {}
            ModelCallEvent::Ended {
                ending,
                usage: _,
                quota: _,
            } => match ending {
                Ending::Responded { content, .. } => out.push(*content),
                Ending::Cut { partial } => out.extend(*partial),
                Ending::Failed { .. }
                | Ending::Limited { .. }
                | Ending::SignedOut
                | Ending::Lost => {}
            },
        }
    }
}

impl Ending {
    /// Whether sending the same request again would fail the same way: a
    /// refusal the request is to blame for ([`crate::build::blames_build`]),
    /// or a response this build could not read. Such a request is never
    /// resent unchanged; its task fails at once, in the failure's words.
    pub fn recurs(&self) -> bool {
        match self {
            Ending::Failed {
                status, unreadable, ..
            } => *unreadable || status.is_some_and(crate::build::blames_build),
            _ => false,
        }
    }
}

/// How a request ended.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Ending {
    /// The response's `content`, which is the assistant entry after the
    /// request's head ([`ModelCall::response`]). Its tool uses are the calls
    /// made for its task while the request was in flight, in the order they
    /// were made (in the same batch as this, so a crash mid-stream leaves no
    /// effect of a response the model never finished).
    ///
    /// A response the output limit ([`Stop::MaxTokens`]) cut partway
    /// through a tool use's input is still a response: `content` keeps the
    /// blocks before it, and the cut use, which was never whole, is left
    /// out and never run. `dropped` names its tool, so the next request can
    /// tell the model what did not happen.
    Responded {
        content: ValueId,
        stop: Stop,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dropped: Option<String>,
        /// What the provider said of a safety filter's stop
        /// ([`Stop::Refused`]). A record from before 23 Dec 2026 (NZDT)
        /// lacks it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filtered: Option<Filtered>,
    },
    /// The provider refused or failed this request. `retry` when it said
    /// when; that is about this request, and how long to wait before sending
    /// its task's next one is the brain's policy. `unreadable` when the
    /// provider answered (a 200) with a stream this build could not read
    /// into a response: resent unchanged it would fail the same way
    /// ([`Ending::recurs`]).
    Failed {
        status: Option<u16>,
        message: String,
        retry: Option<Timestamp>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        unreadable: bool,
    },
    /// The subscription's limit refused it: every task on the account waits
    /// until `until`, or until a reading of the plan's usage shows room
    /// ([`crate::fact::Fact::LimitLifted`]). Not the task's failure, so it never counts towards
    /// giving up on it.
    Limited { until: Timestamp },
    /// Nothing was sent: the harness has no claude.ai login, never signed in
    /// or its refresh token rejected. Every task on the account waits until
    /// the brain sees one again ([`crate::fact::Fact::SignedIn`]). Not the
    /// task's failure either.
    SignedOut,
    /// The harness cut it: Max interrupted, the task is abandoned, or the
    /// brain is shutting down. Nothing was kept as the model's; the visible
    /// text Max may have been reacting to is kept here and quoted to the
    /// model next.
    Cut { partial: Option<ValueId> },
    /// Sent by an earlier brain, which ended before it did. Nothing from it
    /// was kept.
    Lost,
}

/// A response the provider's safety filter stopped: the provider's
/// `stop_details`, and what of the response is left out of its `content`,
/// which holds no tool use, whole or cut, since none is run.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filtered {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explanation: Option<String>,
    /// The tools of the uses left out, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unrun: Vec<String>,
}

/// Why the model stopped, in the terms the fold and the brain decide on.
///
/// Only [`Stop::EndTurn`] ends a turn: it is what completes an autonomous
/// task or gives Max the move. Every other stop without tool uses leaves the
/// task ready, and the brain's policy reads it off the last turn: carry on
/// after `MaxTokens` or `PauseTurn`, root anew after `ContextWindow`, go back
/// to before what was stopped after `Refused`. So a stopped response is never
/// mistaken for a result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stop {
    EndTurn,
    ToolUse,
    /// The output limit; hidden thinking counts against it. A tool use it
    /// cut is left out of the response ([`Ending::Responded`]).
    MaxTokens,
    /// The provider paused a long turn; it continues if sent again.
    PauseTurn,
    /// The provider's safety filter stopped the response
    /// ([`Ending::Responded`]'s `filtered`).
    Refused,
    /// The context no longer fits the model's window.
    ContextWindow,
    /// A reason this build does not know, as the provider named it.
    Other(String),
}

/// The provider's usage report, in tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub input: u64,
    pub cache_read: u64,
    pub cache_write_short: u64,
    pub cache_write_long: u64,
    pub output: u64,
}

impl Usage {
    /// How many tokens the context holds once this response is in: what
    /// was sent, and what came back, thinking included.
    pub fn context(&self) -> u64 {
        self.input + self.cache_read + self.cache_write_short + self.cache_write_long + self.output
    }
}

/// The subscription's usage as one response reported it: a free gauge on
/// every response that reports it. The provider reads its own headers;
/// nothing outside it knows their names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quota {
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
}

/// How much of each of the plan's windows Max lets the harness reach, in
/// percent: at or over one, every task waits until that window resets
/// ([`crate::state::Hold::Capped`]).
///
/// **Concept.** A hard governor, apart from agents being frugal: "it's
/// what would let me leave it running". The plan is shared with everything
/// else Max runs on it, and the harness sees the whole account's
/// utilisation on each response ([`Quota`]), so the cap is on the account:
/// what is left above it is his. A window with no cap is not held. Said at
/// each launch ([`crate::build::Launched::cap`]), by `harness-brain --cap`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cap {
    pub five_hour: Option<u8>,
    pub seven_day: Option<u8>,
}

impl Cap {
    /// `FIVE_HOUR/WEEK` in percent, either side empty for no cap on that
    /// window: `60/50`, `/50`.
    pub fn parse(s: &str) -> Result<Cap, String> {
        let (five_hour, seven_day) = s
            .split_once('/')
            .ok_or("expected FIVE_HOUR/WEEK in percent, as 60/50")?;
        let percent = |s: &str| match s {
            "" => Ok(None),
            s => match s.parse::<u8>() {
                Ok(p) if p <= 100 => Ok(Some(p)),
                _ => Err(format!("{s} is not a percentage from 0 to 100")),
            },
        };
        Ok(Cap {
            five_hour: percent(five_hour)?,
            seven_day: percent(seven_day)?,
        })
    }
}

/// One of the plan's usage windows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    /// The fraction used, 0 to 1.
    pub used: f64,
    /// When it resets.
    pub resets: Option<Timestamp>,
}
