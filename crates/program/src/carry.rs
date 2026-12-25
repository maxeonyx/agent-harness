//! A compaction, as the agent meets it ([`harness_core::task::Compaction`]).
//! First [`guide`]: what a compaction tool says when called with nothing
//! packed, which is how to pack and what there is to pack. Then [`carry`]:
//! the one message the new context opens with, holding how the task began,
//! the package the agent made (its note and its calls' results), and the
//! last that was said to it.
//!
//! What comes by itself is only what the agent may not have dealt with yet:
//! the mandate, and the last that was said to it ([`since`]). Everything older
//! comes when the agent picks it, so no old word stands in the new context as
//! if it were news. Whatever is said again is dated ([`crate::render::on`]).

use harness_core::call::{Caller, Outcome};
use harness_core::context::{Entry, EntryId, Note, Rendered};
use harness_core::delivery::Content;
use harness_core::id::{CallId, DeliveryId, TaskId, Timestamp, ValueId, WORDS};
use harness_core::message::Kin;
use harness_core::role::Binding;
use harness_core::state::State;
use harness_core::task::{Mode, Origin, Task};

use crate::filter;
use crate::history::{self, Local};
use crate::kept;
use crate::meta;
use crate::open;
use crate::page;
use crate::policy;
use crate::render::{
    Turn, Values, asked, briefing, carried, label, mandated, names, on, runs_on, said, text, told,
    told_words, words, wrote,
};
use crate::{said, settings};

/// How to pack, for an agent that has not packed yet.
const GUIDE: &str = include_str!("compaction-guide.md");

/// Opens what a compaction tool says to an agent whose instructions are from
/// before compacting took two steps ([`untold`]): what of them no longer holds.
const CHANGED: &str = "How compacting works has changed since this context began, so what your instructions say of it \
is out of date.";

/// How much of a message the list of them shows, in characters.
const OPENING: usize = 100;

/// A compaction to render: what the agent packed, or that the harness
/// started its context again.
pub struct Carry<'a> {
    pub why: Why,
    /// When it compacts.
    pub at: Timestamp,
    /// The checkpoint the new context goes back to; `None` for a new root.
    pub onto: Option<EntryId>,
    /// The tools the new context holds.
    pub binding: &'a Binding,
    /// The agent's note, for a compaction it made.
    pub note: Option<&'a str>,
    /// The round's other results, whose tool uses it replaced.
    pub calls: &'a [CallId],
    /// Where it moved with this compaction, or why it could not.
    pub moved: Option<Moved<'a>>,
}

/// A compaction's move to another directory ([`harness_core::task::Task::moving`]).
#[derive(Clone, Copy)]
pub enum Moved<'a> {
    /// The new context is rooted there.
    To(&'a std::path::Path),
    /// The limb could not make it, so the task stays where it was.
    Not {
        dir: &'a std::path::Path,
        why: &'a str,
    },
}

/// Who compacted.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The agent, with its package.
    Packed,
    /// The harness: the context no longer fit the model's window.
    Full,
    /// The harness: the provider refused its context, which the agent had
    /// just compacted to if it `packed`.
    Refused { packed: bool },
    /// The harness: a safety filter stopped the first response from the
    /// context the agent had just compacted to, or from one it resumed.
    Filtered,
    /// The harness: a standing task woke ([`harness_core::task::Mode::Standing`]).
    Woke,
}

/// Something said to a task: Max's words, or a script's, and when; its
/// owner's message; or the mandate that reopened a task it continues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    Words { words: ValueId, at: Timestamp },
    Told(DeliveryId),
    Mandate(TaskId),
}

/// What of a task's past comes by itself when it compacts.
struct Since {
    /// What was said to it, oldest first.
    said: Vec<Said>,
    /// The last compaction it made itself, if the walk reached it.
    packed: Option<CallId>,
    /// The task whose context it was forked with, if the walk reached it.
    forked: Option<TaskId>,
}

/// The last that was said to `task`: everything Max or its owner said since
/// the start of the last turn in which either did, through its compactions
/// meanwhile. A turn ends where it gives the move away ([`State::yielded`]),
/// and a result, a script or the clock can begin the next, so the last turn
/// alone may hold nothing said, with what they asked still to do. A script's
/// notice is of the turn it came in. The round it compacts in ends no turn,
/// even if it presented its page in it.
///
/// Where it packs, what was said before its last package, and before a turn
/// it has ended since, is left out: it could pick that then, and can now.
///
/// With `unpacked` (it never got to pick), also everything since its own last
/// compaction, by it or a task it continues: a chat reopened since is one
/// chat. Only what came after `onto`, which the new context keeps, and
/// nothing said to a task it was forked from.
fn since(state: &State, task: &Task, onto: Option<EntryId>, why: Why, unpacked: bool) -> Since {
    let mut found = Since {
        said: Vec::new(),
        packed: None,
        forked: None,
    };
    let start = first(state, task).id;
    let (mut this_turn, mut turn, mut heard, mut unpacked) = (true, true, false, unpacked);
    let mut next = task.head();
    while let Some(id) = next
        && Some(id) != onto
    {
        let compacted = state.compacted(id);
        let by = state.made_by(id).or(compacted.map(|c| c.task));
        if let Some(by) = by.filter(|by| *by != task.id) {
            if !state.resumes(task.id, by) {
                found.forked = Some(by);
                break;
            }
            if !unpacked {
                break;
            }
        }
        if Some(id) != task.head() && state.yielded(id) {
            this_turn = false;
            turn = turn && !heard;
        }
        let mut spans = &[][..];
        if let Some(compacted) = compacted {
            if compacted.by.is_some() {
                if unpacked {
                    found.packed = compacted.by;
                    unpacked = false;
                } else if why == Why::Packed && !this_turn {
                    break;
                }
            }
            next = Some(compacted.from);
        } else if let Some(request) = state.request(id) {
            spans = &request.call.renders;
            next = Some(request.call.base);
        } else {
            next = state.entry(id).and_then(Entry::parent);
        }
        if !turn && !unpacked {
            break;
        }
        for span in spans.iter().rev() {
            let said = match span.from {
                Rendered::Delivery(id) => said_by_someone(state, id),
                // The mandates of the first and of this task come anyway.
                Rendered::Note(Note::Mandate) => (state.made_by(id))
                    .filter(|by| *by != task.id && *by != start)
                    .map(Said::Mandate),
                // Said again where a safety filter's stop dropped them.
                Rendered::Note(Note::Kept { words }) => (state.said_to(task.id, words))
                    .or(state.said(words))
                    .map(|at| Said::Words { words, at }),
                _ => None,
            };
            if let Some(said) = said
                && !found.said.contains(&said)
            {
                let notice =
                    matches!(said, Said::Words { words, at } if state.script(words, at).is_some());
                heard = heard || !notice;
                if !notice || this_turn || unpacked {
                    found.said.push(said);
                }
            }
        }
    }
    found.said.reverse();
    found
}

/// What a delivery said to the task, if it was Max's words, a script's or
/// its owner's message: another agent's is news it has read, and a prompt
/// is the harness's.
fn said_by_someone(state: &State, id: DeliveryId) -> Option<Said> {
    let delivered = state.delivery(id)?;
    match &delivered.delivery.content {
        Content::Words(words) => Some(Said::Words {
            words: *words,
            at: delivered.at.at,
        }),
        Content::Message(_) => (state.teller(delivered))
            .is_some_and(|(_, kin)| kin == Kin::Owner)
            .then_some(Said::Told(id)),
        Content::Prompt(_) => None,
    }
}

/// The task a resumed one began as, at any remove: itself, unless it is a
/// resume.
fn first<'a>(state: &'a State, task: &'a Task) -> &'a Task {
    let mut first = task;
    while let Origin::Resume { from } = first.origin
        && let Some(source) = state.task(from)
    {
        first = source;
    }
    first
}

/// The carry of a compaction: one user message. On a new root it opens with
/// how the task began. Then the package, between a line that says when it
/// was made and one that ends it: the note, then each call and its result.
/// Then the last that was said to the task.
pub fn carry(state: &State, values: Values, local: Local, task: &Task, carry: &Carry) -> Turn {
    let mut turn = Turn::default();
    if carry.onto.is_none() {
        began(state, values, local, task, &mut turn);
    }
    // A standing task ends each turn done with what woke it, so it opens
    // with no more for having been told more. One that packed as its old
    // instructions said counts on its Max's words coming, as they said.
    let unpacked = match carry.why {
        Why::Full | Why::Refused { .. } | Why::Filtered => true,
        Why::Woke => false,
        Why::Packed => untold(state, values, task),
    };
    let since = since(state, task, carry.onto, carry.why, unpacked);
    // What it last packed is all it has of the work before, where the
    // harness compacts it with no warning.
    let last = (since.packed)
        .filter(|_| matches!(carry.why, Why::Full | Why::Refused { .. } | Why::Filtered))
        .and_then(|call| {
            let record = state.call(call)?;
            match meta::compaction(&record.call.tool, &values(record.call.input)) {
                Ok(meta::Ask::Compact(ask)) => Some((ask.note, record.made.at)),
                _ => None,
            }
        });
    let when = on(local, carry.at);
    let mut framing = match (carry.why, &last) {
        (Why::Packed, _) => format!(
            "[harness] You compacted your work{}{when}. Here is the package you made then, up to the line that \
ends it: your note, then each call you made beside it, with its result as it was at that time.",
            match carry.onto {
                Some(_) => " after this point",
                None => "",
            }
        ),
        (Why::Full | Why::Refused { .. } | Why::Filtered, last) => format!(
            "[harness] {}. {} Check your workspace for what you had already done before carrying on.",
            match carry.why {
                Why::Refused { packed: false } => format!(
                    "The provider refused what your context held{when}, and refused it again when you were moved on, so \
the harness started it again without that"
                ),
                Why::Refused { packed: true } => format!(
                    "The provider refused the context you had compacted to{when}, so the harness started it again \
without the results you brought"
                ),
                Why::Filtered => format!(
                    "Anthropic's safety filter stopped your last reply{when}{}, and what it was reading probably set \
it off, so the harness started your context again without that. Don't fetch that material again: go on with the rest of \
your work, and say what you left out",
                    (task.head().and_then(|h| state.response(h)))
                        .and_then(|m| filter::stopped(&m.ended.as_ref()?.ending))
                        .map(|f| filter::given(&f))
                        .unwrap_or_default()
                ),
                _ => format!(
                    "Your context no longer fit the model's window{when}, so the harness started it again before you \
could pack"
                ),
            },
            match last {
                Some((_, at)) => format!(
                    "Here is your note from your last compaction, made{}: your work since is not in it, and the \
results of the calls you made beside it are left out.",
                    on(local, *at)
                ),
                None => "You had packed nothing before, so there is no note of yours.".to_owned(),
            }
        ),
        (Why::Woke, _) => format!(
            "[harness] Something you watch changed, so you started again from your role and your mandate{when}. \
Your instructions show what you watch as it is now, with what you did before as it left it."
        ),
    };
    match carry.moved {
        Some(Moved::To(dir)) => framing.push_str(&format!(
            " You now work in `{}`: that is where your tools work.",
            dir.display()
        )),
        Some(Moved::Not { dir, why }) => framing.push_str(&format!(
            " You could not move to `{}` ({why}), so you work where you did.",
            dir.display()
        )),
        None => {}
    }
    if let Some(renamed) = renamed(task, carry.binding) {
        framing.push_str(renamed);
    }
    let mut opening = vec![text(&framing)];
    if let Some(note) = carry.note.or(last.as_ref().map(|(note, _)| note.as_str())) {
        opening.push(text(&format!("What you carried:\n\n{note}")));
    }
    turn.push(Rendered::Note(Note::Compacted), opening);
    // A call moved to the background is still running. Its tool use is
    // gone, so what would have answered it is told.
    for &call in carry.calls {
        if state.call(call).is_some_and(|c| c.backgrounded.is_some()) {
            turn.push(
                Rendered::Note(Note::Backgrounded { call }),
                vec![text(&format!(
                    "{}: {}",
                    asked(state, values, "[harness] Your", call),
                    runs_on(state, values, local, call)
                ))],
            );
        } else {
            turn.push(
                Rendered::Call(call),
                carried(state, values, "[harness] Your", call),
            );
        }
    }
    let mut end = match carry.why {
        Why::Packed => vec!["That is the end of your package.".to_owned()],
        Why::Full | Why::Refused { .. } | Why::Filtered | Why::Woke => Vec::new(),
    };
    if let Some(running) = running(state, task) {
        end.push(format!(
            "Still running in the background, yours to `stop` or `pass`: {running}."
        ));
    }
    if let Some(effort) = task.tuning.effort
        && let Some(how) = settings::changes(carry.binding, "effort")
    {
        end.push(format!(
            "Your effort is `{effort}`{}.",
            match task.effort_by_max {
                true => ", which Max set".to_owned(),
                false => format!(": {how} changes it"),
            }
        ));
    }
    if task.mode == Mode::UserFacing
        && let Some(how) = settings::changes(carry.binding, "name")
    {
        end.push(match task.named_by_max {
            true => format!("This chat is called `{}`, and its name is Max's.", task.name),
            false => format!(
                "This chat is called `{}`: if that doesn't say what the work is, rename it with {how}.",
                task.name
            ),
        });
    }
    end.extend(kept::dropped(state, values, task));
    if carry.binding.limb(history::CONTEXT).is_some() {
        end.push(
            "Whatever else Max has said, and your own work that this replaced, can still be found with `find`."
                .to_owned(),
        );
    }
    if let Some(of) = since.forked.and_then(|of| state.task(of))
        && matches!(carry.why, Why::Full | Why::Refused { .. } | Why::Filtered)
    {
        end.push(format!(
            "You began as a fork of `{}`, and what was said to it before that, which you knew, is gone from here.",
            of.name
        ));
    }
    if !since.said.is_empty() {
        end.push(
            match carry.why {
                Why::Packed => {
                    "Next is the last that was said to you before you compacted, which you may not have dealt with yet:"
                }
                Why::Full | Why::Refused { .. } | Why::Filtered => {
                    "Next is what has been said to you since you last packed, some of which you may have dealt with:"
                }
                Why::Woke => {
                    "Next is the last that was said to you before this, which you have probably dealt with. Anything said \
to you earlier is left out:"
                }
            }
            .to_owned(),
        );
    }
    if !end.is_empty() {
        turn.push(
            Rendered::Note(Note::Compacted),
            vec![text(&format!("[harness] {}", end.join(" ")))],
        );
    }
    for said in since.said {
        match said {
            Said::Words { words: id, at } => {
                let framing = wrote(state, id, at, &on(local, at));
                let from = match state.script(id, at) {
                    // `Note::Kept` is for Max's words alone.
                    Some(_) => Note::Compacted,
                    None => Note::Kept { words: id },
                };
                let words = words(&values(id));
                // Words he sent empty, with only the answers he pressed.
                if !words.is_empty() {
                    let blocks = [text(&framing)].into_iter().chain(words).collect();
                    turn.push(Rendered::Note(from), blocks);
                }
            }
            Said::Mandate(of) => {
                if let Some(of) = state.task(of) {
                    turn.push(
                        Rendered::Note(from(state, of)),
                        mandated(state, values, local, of, true),
                    );
                }
            }
            Said::Told(id) => {
                if let Some(delivered) = state.delivery(id)
                    && let Content::Message(message) = &delivered.delivery.content
                {
                    let mut said = vec![text(&told(state, local, delivered, ""))];
                    said.extend(told_words(state, values, local, delivered, message));
                    // The fold takes only its own as delivered to it.
                    let from = match delivered.delivery.to == task.id {
                        true => Rendered::Delivery(id),
                        false => Rendered::Note(Note::Compacted),
                    };
                    turn.push(from, said);
                }
            }
        }
    }
    turn
}

/// What a context with `binding`, opened from one that held `edit`, is told
/// of the names that its package, or its note, may still use.
fn renamed(task: &Task, binding: &Binding) -> Option<&'static str> {
    let gone = |tool: &str| {
        task.context()?
            .binding
            .limb(tool)
            .filter(|_| binding.limb(tool).is_none())
    };
    match gone(page::PAGE_EDIT) {
        Some(_) => Some(
            " Your tools have changed: `edit` is gone, so `write` whole what you change, and your page is \
`page:staged`, where `page` is now a file.",
        ),
        None => gone(open::EDIT)
            .map(|_| " Your tools have changed: `edit` is gone, so `write` whole what you change."),
    }
}

/// How the task began, onto a new root: the brief and Max's quoted words
/// its spawner gave it, and its mandate. A resumed task opens with how the
/// task it continues began, too: what it was resumed with often makes no
/// sense without it.
fn began(state: &State, values: Values, local: Local, task: &Task, turn: &mut Turn) {
    let first = first(state, task);
    if first.id != task.id {
        if let Some(brief) = briefing(state, values, local, first) {
            turn.push(Rendered::Note(Note::Brief), brief);
        }
        turn.push(
            Rendered::Note(from(state, first)),
            mandated(state, values, local, first, true),
        );
        turn.push(
            Rendered::Note(Note::Compacted),
            vec![text(&format!(
                "[harness] That is how you began, and it is finished. Your task now, given to you{}:",
                on(local, given(state, task))
            ))],
        );
    }
    if let Some(brief) = briefing(state, values, local, task) {
        turn.push(Rendered::Note(Note::Brief), brief);
    }
    let said = mandated(state, values, local, task, true);
    turn.push(Rendered::Note(Note::Mandate), said);
}

/// What the mandate of a task that another continues is told from: the page
/// draws a mandate as the compacted task's own, so another task's is told by
/// whoever wrote it.
fn from(state: &State, task: &Task) -> Note {
    match task.by {
        None if (state.script(task.mandate.text, task.created.at)).is_some() => Note::Compacted,
        None => Note::Kept {
            words: task.mandate.text,
        },
        Some(_) => Note::Brief,
    }
}

/// The background work `task` still owns, by name.
pub(crate) fn running(state: &State, task: &Task) -> Option<String> {
    let running: Vec<String> = (task.background.iter())
        .filter_map(|c| Some((*c, state.call(*c)?)))
        .map(|(id, c)| match &c.call.caller {
            Caller::Background { name, .. } => format!("`{name}` (`{}`)", c.call.tool),
            _ => format!("`{}` (`{}`)", id.label(), c.call.tool),
        })
        .collect();
    (!running.is_empty()).then(|| running.join(", "))
}

/// Whether `task`'s instructions are from before compacting took two steps,
/// and nothing in its context has said so yet: they have it pack only its
/// work since a checkpoint, and count on Max's words coming by themselves. Its
/// next compaction call compacts nothing, and says what changed instead
/// ([`guide`]). A compaction still accepted in such a context is one the build
/// before accepted.
///
/// Its root says which it is: the schema it was sent requires a note.
pub fn untold(state: &State, values: Values, task: &Task) -> bool {
    predates(state, values, task)
        && !spans(state, task, None).iter().any(
            |(_, _, from)| matches!(from, Rendered::Call(call) if told_changed(state, values, *call)),
        )
}

/// Whether the root of `task`'s context has a compaction tool that requires
/// a note, so its instructions are from before compacting took two steps.
pub fn predates(state: &State, values: Values, task: &Task) -> bool {
    let root = task.head().map(|head| state.context(head));
    let Some((_, Entry::Root(root))) = root.as_ref().and_then(|chain| chain.first()) else {
        return false;
    };
    let tools: serde_json::Value = serde_json::from_slice(&values(root.tools)).unwrap_or_default();
    tools.as_array().into_iter().flatten().any(|tool| {
        tool["name"].as_str().is_some_and(meta::compacts)
            && (tool["input_schema"]["required"].as_array())
                .is_some_and(|required| required.iter().any(|field| field == "carry"))
    })
}

/// Whether `call` asked to compact and was told how compacting changed
/// instead, whatever it packed.
pub fn told_changed(state: &State, values: Values, call: CallId) -> bool {
    state.call(call).is_some_and(|record| {
        meta::compacts(&record.call.tool)
            && matches!(record.outcome(), Some(Outcome::Completed(output))
                if said::said(&values(output.model)).starts_with(CHANGED))
    })
}

/// What `tool`, called with nothing packed, says: how to pack, then what
/// there is now to pack. Nothing has been compacted. It opens with what
/// changed, for a task [`untold`] it.
pub fn guide(
    state: &State,
    values: Values,
    local: Local,
    window: u64,
    task: &Task,
    tool: &str,
) -> String {
    let holds = |tool: &str| {
        task.context()
            .is_some_and(|c| c.binding.limb(tool).is_some())
    };
    let onto = policy::keeps(state, task, window);
    let context = holds(history::CONTEXT);
    let guide = GUIDE
        .trim_end()
        .replace(
            "{carry}",
            match tool {
                meta::COMPACT_AND_REPORT => "`carry` and `report`",
                _ => "`carry`",
            },
        )
        .replace(
            "{page}",
            match holds(page::PAGE_READ) {
                true => "your page, ",
                false => "",
            },
        )
        .replace(
            "{words}",
            match context {
                true => {
                    "**Bring Max's words that you'd go wrong without:** open them by their labels. They come dated, with what he was answering."
                }
                false => {
                    "**Bring Max's words that you'd go wrong without,** copied exactly into `carry` with their dates."
                }
            },
        )
        .replace(
            "{left}",
            match context {
                true => " Whatever you leave can still be found.",
                false => "",
            },
        );
    let mut facts = Vec::new();
    if onto.is_some() {
        let mut stays = "You are a fork: what you were forked with stays in your context as it is, and so does the \
mandate that came with it. Pack only what came after that, your earlier notes included: they go."
            .to_owned();
        if tool == meta::COMPACT_AND_CONTINUE
            && (state.role(task.role)).is_some_and(|r| r.works_in_a_directory())
        {
            stays.push_str(
                " Unless you move with `dir`: then none of it stays, so bring what you need of that too.",
            );
        }
        facts.push(stays);
    }
    let since = since(state, task, onto, Why::Packed, false);
    facts.extend(his(state, values, local, task, onto, &since, context));
    facts.extend(owners(state, values, local, task, onto, &since));
    if let Some(running) = running(state, task) {
        facts.push(format!(
            "Still running in the background, and still yours in the new context: {running}."
        ));
    }
    facts.extend(kept::standing(state, values, task));
    if holds(page::PAGE_WRITE) {
        facts.push(page::standing(state, local, task));
    }
    let changed = untold(state, values, task).then(|| match onto {
        Some(_) => format!(
            "{CHANGED} You now choose which of Max's words to bring: apart from the last he said, none come by \
themselves. What you just passed was not used."
        ),
        None => format!(
            "{CHANGED} A compaction now replaces this whole context, not only your work since a checkpoint: your \
earlier notes go too, and you choose which of Max's older words to bring. So pack for all of it, not only the last \
step. What you just passed was not used."
        ),
    });
    let facts = (!facts.is_empty()).then(|| format!("---\n\n{}", facts.join("\n\n")));
    (changed.into_iter().chain([guide]).chain(facts))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Max's messages in the context past `onto`, oldest first, each by its
/// label with when he wrote it and its opening words, and whether it comes
/// by itself.
fn his(
    state: &State,
    values: Values,
    local: Local,
    task: &Task,
    onto: Option<EntryId>,
    since: &Since,
    context: bool,
) -> Option<String> {
    let mut found: Vec<(ValueId, Timestamp)> = Vec::new();
    let mut hear = |words: ValueId, at: Option<Timestamp>| {
        let Some(at) = at.filter(|_| state.said(words).is_some()) else {
            return;
        };
        match found.iter_mut().find(|(w, _)| *w == words) {
            Some((_, last)) => *last = at.max(*last),
            None => found.push((words, at)),
        }
    };
    for (by, at, from) in spans(state, task, onto) {
        match from {
            Rendered::Delivery(id) => {
                let Some(delivered) = state.delivery(*id) else {
                    continue;
                };
                let at = delivered.at.at;
                match &delivered.delivery.content {
                    Content::Words(words) => {
                        hear(
                            *words,
                            Some(at).filter(|at| state.script(*words, *at).is_none()),
                        );
                    }
                    Content::Message(message) => {
                        for quote in &message.quotes {
                            hear(*quote, state.said_by(*quote, at));
                        }
                    }
                    Content::Prompt(_) => {}
                }
            }
            Rendered::Note(Note::Mandate) if by.by.is_none() => {
                hear(by.mandate.text, Some(given(state, by)));
            }
            Rendered::Note(Note::Brief) => {
                for quote in &by.mandate.quotes {
                    hear(*quote, state.said_by(*quote, by.created.at));
                }
            }
            Rendered::Note(Note::Kept { words }) => hear(*words, state.said_by(*words, at)),
            // Words of his it picked before.
            Rendered::Call(id) => {
                let picked = state.call(*id).filter(|r| {
                    r.call.tool == history::CONTEXT
                        && matches!(r.outcome(), Some(Outcome::Completed(_)))
                });
                if let Some(record) = picked {
                    let labels = history::labels(&values(record.call.input));
                    for label in labels.iter().filter(|l| l.starts_with(WORDS)) {
                        let named = names(label);
                        for words in state.words().filter(|words| named(*words)) {
                            hear(words, state.said_by(words, at));
                        }
                    }
                }
            }
            Rendered::Note(_) => {}
        }
    }
    if found.is_empty() {
        return None;
    }
    found.sort_by_key(|(_, at)| *at);
    let mut comes: Vec<ValueId> = (since.said.iter())
        .filter_map(|s| match s {
            Said::Words { words, at } if state.script(*words, *at).is_none() => Some(*words),
            _ => None,
        })
        .collect();
    if onto.is_none() {
        for t in [first(state, task), task] {
            comes.push(t.mandate.text);
            comes.extend(&t.mandate.quotes);
        }
    }
    let lines: Vec<String> = (found.iter())
        .map(|(words, at)| {
            format!(
                "- {}`{}`, {}: {}",
                match comes.contains(words) {
                    true => "(comes by itself) ",
                    false => "",
                },
                label(*words),
                local(*at),
                opening(&said::said(&values(*words)))
            )
        })
        .collect();
    let rest = match context {
        true => "The others come only if you bring them.",
        false => "The others are gone unless you write them down.",
    };
    Some(format!(
        "Max's messages in this context, oldest first. The marked ones come by themselves, and so does anything said \
to you before you compact. {rest}\n{}",
        lines.join("\n")
    ))
}

/// What an owner told in earlier turns, which does not come by itself: the
/// task's own, its mandates between its first and this one included, and, in
/// a context it was forked with, that of the agent it was forked from.
fn owners(
    state: &State,
    values: Values,
    local: Local,
    task: &Task,
    onto: Option<EntryId>,
    since: &Since,
) -> Option<String> {
    let comes = [first(state, task).id, task.id];
    let mut lines: Vec<String> = Vec::new();
    for (by, _, from) in spans(state, task, onto) {
        let (at, words) = match from {
            Rendered::Note(Note::Mandate) if by.by.is_some() && !comes.contains(&by.id) => {
                (given(state, by), by.mandate.text)
            }
            Rendered::Delivery(id) => {
                let Some(told @ Said::Told(_)) = said_by_someone(state, *id) else {
                    continue;
                };
                match state.delivery(*id) {
                    Some(delivered) if !since.said.contains(&told) => {
                        let Content::Message(message) = &delivered.delivery.content else {
                            continue;
                        };
                        (delivered.at.at, message.words)
                    }
                    _ => continue,
                }
            }
            _ => continue,
        };
        let to = match state.resumes(task.id, by.id) {
            true => String::new(),
            false => format!(", to `{}`, which you were forked from", by.name),
        };
        let line = format!("- {}{to}: {}", local(at), opening(&said(values, words)));
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    (!lines.is_empty()).then(|| {
        format!(
            "What the agent that started you told you before, which does not come by itself: write what still holds \
in `carry`.\n{}",
            lines.join("\n")
        )
    })
}

/// What the entries of the task's context past `onto` were rendered from,
/// oldest first, each with the task that rendered it and when.
fn spans<'a>(
    state: &'a State,
    task: &Task,
    onto: Option<EntryId>,
) -> Vec<(&'a Task, Timestamp, &'a Rendered)> {
    let chain = task.head().map(|h| state.context(h)).unwrap_or_default();
    let past = chain.iter().rposition(|(id, _)| Some(*id) == onto);
    let mut out = Vec::new();
    for (id, _) in &chain[past.map_or(0, |i| i + 1)..] {
        let (by, at, spans) = if let Some(c) = state.compacted(*id) {
            let made = c.by.and_then(|call| state.call(call));
            (c.task, made.map(|r| r.made.at), &c.renders)
        } else if let Some(request) = state.request(*id) {
            let call = &request.call;
            (call.task, Some(request.sent.at), &call.renders)
        } else {
            continue;
        };
        if let Some(by) = state.task(by) {
            let at = at.unwrap_or(by.created.at);
            out.extend(spans.iter().map(|s| (by, at, &s.from)));
        }
    }
    out
}

/// When the task's mandate was given to it: when Max wrote it, which an edit
/// of it since makes later, or when it was started.
pub fn given(state: &State, task: &Task) -> Timestamp {
    (state.said_to(task.id, task.mandate.text)).unwrap_or(task.created.at)
}

/// The start of what someone said, on one line.
fn opening(said: &str) -> String {
    let line = said.split_whitespace().collect::<Vec<_>>().join(" ");
    history::cut(&line, OPENING)
}
