//! The `meta` tool set: the lifecycle tools the brain itself implements,
//! as calls.
//!
//! `spawn` opens a scope: one call whose members are forks of the caller,
//! fresh agents in the roles its role starts, or resumes of its
//! finished children, or a chat for Max, and which settles with every member's result once
//! the last is done. `compact_and_continue`, called with nothing, says how
//! to pack for a compaction ([`crate::carry::guide`]); with a note, it
//! compacts the caller's context once its round is over
//! ([`harness_core::task::Compaction`]). `compact_and_report` does the same
//! and ends the caller's turn with its report. A report that cites a call
//! as `[call:…]` is followed by that call's recorded output ([`evidence`]).
//! A call with the
//! [`BACKGROUND`] option is one no round waits on: its result arrives as a
//! message, and its owner cannot finish until it has. `wait` waits in a
//! round on some of that work, and its output is their results, or, naming
//! none, for words ([`harness_core::call::Wait`]), and no later than its own
//! time ([`wait_ends`]).
//! Its settings are the caller's to read, and some to change ([`crate::settings`]).
//! `message` tells one of the caller's kin something, in the batch that
//! settles it ([`harness_core::message::Message`]). `stop`
//! abandons one of those calls and answers with how it ended, and `pass` hands one up the tree
//! ([`harness_core::call::Owner`]). Their effects (the members' `Created`
//! facts) are appended in the same batch as the `Dispatched`, so a crash leaves both or
//! neither, and a restart never spawns twice.

use std::collections::BTreeMap;

use harness_core::call::BACKGROUND_SAYS;
use harness_core::call::Outcome as CallOutcome;
pub use harness_core::call::{BACKGROUND, WAIT};
use harness_core::call::{Call, Caller, Owner, RUN, SUMMARY, Until, Wait};
use harness_core::context::{Entry, Rendered};
use harness_core::delivery::Content;
use harness_core::id::{CALL, CallId, Digest, LimbId, TaskId, Timestamp, ValueId, canonical};
use harness_core::limb::{Audience, Instruction, TEXT, Tool, ToolSet};
use harness_core::message::{Kin, MESSAGE};
use harness_core::resource::{Observation, ResourceKey, Version};
use harness_core::role::{Effort, Role, UnknownEffort};
use harness_core::state::State;
pub use harness_core::task::SPAWN;
use harness_core::task::{Called, Mode, OPEN_CHAT, Outcome, PRESENT, Phase, Scope, Task};
use harness_core::value::Bytes;
use serde_json::{Value, json};

use crate::render::{Values, blocks, carried, text, visible, writers};

pub const COMPACT_AND_CONTINUE: &str = "compact_and_continue";
pub const COMPACT_AND_REPORT: &str = "compact_and_report";
/// Whether `tool` is a compaction tool.
pub fn compacts(tool: &str) -> bool {
    [COMPACT_AND_CONTINUE, COMPACT_AND_REPORT].contains(&tool)
}

/// How a `spawn` starts its agent: [`FORK`], [`RESUME`], or fresh in a role.
const AS: &str = "as";
const FORK: &str = "fork";
const RESUME: &str = "resume";
/// The option of a `spawn` whose agent is a chat for Max.
const FOR_MAX: &str = "for_max";
/// The same in a `spawn` that lists its agents ([`one`]).
const CHAT: &str = "chat";
pub const STOP: &str = "stop";
pub const PASS: &str = "pass";
/// What a context from before [`evidence`] declares to do the same.
pub const ATTACH: &str = "attach";
/// In contexts from before `wait` took a time.
pub const WAKE: &str = "wake";
/// What `read` runs for a call's label ([`crate::open::output`]).
pub const OUTPUT: &str = "output";

/// The most of one call's text that a report brings: about what a cut tool
/// output shows.
const ATTACHED: usize = 16 * 1024;
/// The most that all the calls a report names bring.
const EVIDENCE: usize = 4 * ATTACHED;

/// The tool set's name, as roles hold it.
pub const SET: &str = "meta";

/// The `meta` set the brain `limb` gives a root in a role that starts
/// `roles`; `dir` when the task has a working directory, which a fresh
/// agent works in unless told otherwise; and `facing` when the task talks
/// with Max, and so can open a chat for him.
pub fn set(limb: LimbId, roles: &[&Role], dir: bool, facing: bool) -> ToolSet {
    let forks_only = roles.is_empty();
    // What only a role that can start fresh agents is told of them.
    let fresh = |said: &'static str| if forks_only { "" } else { said };
    // Whether one of them could take on work of the agent's own: `blank`,
    // which holds nothing, only answers.
    let hands = roles.iter().any(|r| r.works_in_a_directory());
    let mut said = format!(
        "All the calls of one response start together, and you get all of their results together, once the last \
has finished. So no call sees another's result from the same response: a call that needs one goes in your next \
response. Calls to your workspace or your browser are the exception: each starts once the calls you wrote before it \
to the same place have ended, so you can write a file and commit it in one response. So is `run`: it starts once \
every call before it has ended, and the calls after it wait for it. The calls after a `wait` wait for it too, and are \
not run if something else cut it short. They do run when its time came, or the work it waited for has failed, so put \
what needs it to succeed in one `run` with the `wait`, and look at `ok` there.\n\n\
You can start other agents with `spawn`. One call starts a scope: a list of tasks that run at the same time, \
and its result is each one's result (its last message), once every one of them has finished. Your other calls in \
the same response run alongside it, and their results wait with its. While they run you wait, so put everything \
that can run in parallel into one call.\n\n\
Fork for parts that can run at the same time, and for sequential steps too: a step whose details you will not \
need afterwards, only its result (an exploration, a search, a build and its checks), is a fork of one task, and your \
own context keeps just that result. Do a step yourself when what you learn in it carries into the next.{larger}\n\n\
Each member is {kinds}, and each kind has its own key. \
A fork (`fork`) continues from this exact point of your context: it knows everything you know, Max's words included, so its mandate can be short, \
and it shares your cache, so it is cheap. It works in your directory with you. \
A resume (`resume`) continues the context of an agent you started before that has finished, with a new mandate, so a follow-up question keeps everything it learned. \
{from_nothing}\
Each of Max's messages, mandates and answers is labelled `max:…`: name it in `quotes` to give his words verbatim, rather than retelling them, \
to {fresh_or}a resume, which has not heard what he said to you since it finished.\n\n\
A fork can itself spawn{and_start}. A spawn reports once, when its last task has finished, so \
start separately, each in a background `spawn` of its own, the pieces of work you will act on separately.",
        larger = match hands {
            true => " Start a fresh agent for a larger task, or for work in another role.",
            false => "",
        },
        kinds = match forks_only {
            true => "a fork of you or a resume",
            false => "a fork of you, a resume, or a fresh agent",
        },
        from_nothing = fresh(
            "A fresh agent (`start`, under its role) starts from nothing but its role, the `brief` and `quotes` its `start` shares, and its mandate, so say everything it needs. "
        ),
        fresh_or = fresh("fresh agents, or to "),
        and_start = fresh(", and start the roles you can"),
    );
    let chats = facing && roles.iter().any(|r| !r.tools.is_empty());
    if chats {
        said.push_str(
            "\n\nA `chat` is Max's own, with a fresh agent, for when he should talk to one himself rather than through \
you. It appears in his queue and waits on him whenever its turn ends. It is background work of yours under its name, so \
the call returns at once, and when he marks it done, its last message comes to you.",
        );
    }
    if forks_only {
        said.push_str("\n\nYou cannot start fresh agents, only forks of yourself.");
    } else {
        said.push_str("\n\nThe roles you can start fresh, and the tool sets each holds:\n");
        for role in roles {
            let sets: Vec<String> = role.tools.iter().map(|t| format!("`{t}`")).collect();
            said.push_str(&format!(
                "\n- `{}` ({}): {}",
                role.name,
                match sets.is_empty() {
                    true => "none".into(),
                    false => sets.join(", "),
                },
                role.description
            ));
        }
    }
    if hands {
        said.push_str(match dir {
            true => "\n\nA fresh agent in a role that works in a directory works in yours, as a fork does, or in the `dir` you give it: \
relative to yours, absolute, or `~/…`. It starts, as a resume does, once the calls to your workspace written before its `spawn` have ended, whether or not they worked. \
So to give it a clone of its own, make the clone just before the `spawn`, in the same response if you like, name it as its `dir`, \
and say in its mandate which repository and branch it should find there.",
            false => "\n\nA fresh agent in a role that works in a directory works in the `dir` you give it: absolute, or `~/…`.",
        });
    }
    said.push_str(
        "\n\nYour context grows as you work, and every response reads all of it again. When you really switch from one task \
to another, or it has grown long, start it again with `compact_and_continue`, in two calls. Called with nothing, it \
compacts nothing: it tells you how to pack, and what is in your context to choose from. Tidy up between the two: work \
you do then is work well timed. Called with `carry`, it replaces your context once the other calls of that response \
have run, and you carry on in the same turn. The new context opens with your role, how your work began, your note from \
`carry`, each of those calls with its result, and the last that was said to you. Nothing else comes with you, so \
bring plenty: you are leaving behind what you don't need, not rationing what you do. That includes what your report \
will need: the friction you hit, your decisions and why, and the evidence. A fork also keeps the context it was \
forked with, unless it moves to another directory.\n\n\
When your work is done, call `compact_and_report` with `carry` and your report: it compacts too, and ends your turn with \
the report as your last message, right after what you packed, which is what you go on from if the work is picked up \
again. Called with nothing it tells you how to pack, but go straight to your report when you know. Max reads it, or, \
if you were started by another agent, it is your result, and the calls you make beside it reach that agent with it. \
Put everything the reader needs in the report: they never see what you carried.",
    );
    said.push_str(
        " Your report is the message itself, even where other instructions ask for an HTML page: say everything in \
it, rather than building one and linking to it. An image may still be linked.",
    );
    if dir {
        said.push_str(
            "\n\nWhen the work belongs in another directory (a clone you made, a workspace Max names, a directory he \
tells you to work in), move there by giving `compact_and_continue` its `dir` with `carry`: your new context starts \
there, with that directory's instructions. You can move right after another compaction.",
        );
    }
    said.push_str(
        "\n\nEach result of a call you make ends with its label, `[call:…]`. Put that in your report, brackets and all, and the \
agent it goes to gets that call's real output after your words, as the harness recorded it. So where the output itself is \
the evidence (the log line, the command's output), cite it rather than retelling it. It can be a call of yours, or of an \
agent you started. Without the brackets, a label only names the call.",
    );
    said.push_str(
        "\n\nWhere a tool takes a `background` name, give one and the call returns at once, while the work goes on. Say what you \
are starting. When you have nothing to do until it lands, `wait`: each result comes whole and is given you only there. \
Never `sleep` on your own work. A result that lands while you are not waiting reaches you as a message, and starts a new \
turn if yours has ended. Words, Max's or another agent's message, end a wait, saying what still runs.\n\n\
End your turn when your work is done, with your result. You cannot finish while background work you own still \
runs: `wait` for it, and when words end a wait, answer them and wait again. `stop` background work when you no longer need it, \
or `pass` it to the agent that started you (to Max, if he started you), who owns it from then on: do that only for \
what someone will still use after you finish, such as a dev server or a browser tab, and say why.\n\n\
To look at something again later, `wait` for a time. To be woken after your turn has ended, leave a program waiting, and \
what it returns wakes you: `run` in the `background` with `await wait({ after: \"2h\" }); return \"Check the deploy.\"`.",
    );
    let spawn = json!({
        "name": SPAWN,
        "description": "Start agents to do parts of your work, together or a step at a time, and wait for all of their results.",
        "input_schema": members_schema(roles, dir, chats)
    });
    let carry = json!({ "type": "string", "description": "Your note to yourself: what only you know, and no call can fetch. Left out, nothing is compacted, and you are told how to pack." });
    let mut continues = json!({ "carry": carry });
    if dir {
        continues["dir"] = json!({ "type": "string", "description": "Move to this directory: your new context starts there, with its instructions, and your tools work there from then on. Relative to yours, absolute, or `~/…`; made if it does not exist." });
    }
    let compact_and_continue = json!({
        "name": COMPACT_AND_CONTINUE,
        "description": "Start your context again with only what you bring, and carry on in the same turn. Each time, first call it with nothing: that compacts nothing, and tells you how to pack and what is there to bring now. Then tidy up, and call it with `carry`, beside every call whose result you want to open with.",
        "input_schema": {
            "type": "object",
            "properties": continues
        }
    });
    let compact_and_report = json!({
        "name": COMPACT_AND_REPORT,
        "description": "When your work is done: start your context again with only what you bring, as `compact_and_continue` does, and end your turn with your report as its last message. Give `carry` and `report` together, beside every call whose result should come with them. Called with nothing, it tells you how to pack.",
        "input_schema": {
            "type": "object",
            "properties": {
                "carry": carry,
                "report": { "type": "string", "description": "Your report: what the reader (Max, or the agent that started you) needs to know. It is your last message; they never see what you carried." }
            }
        }
    });
    let wait = json!({
        "name": WAIT,
        "description": "Wait for your own background work, for words, or for a time: until the first of the work lands, or `all` of it, or the time comes. The results come whole in this call's output. A result you haven't been given, from work it isn't on or from before you waited, ends it at once and comes right after it. Any words end it early, Max's or another agent's message, saying what still runs.",
        "input_schema": {
            "type": "object",
            "properties": {
                "on": { "type": "array", "items": { "type": "string" }, "description": "The work's names, or their labels (`call:…`), work you started before it in the same response included. Default: whatever you have running." },
                "all": { "type": "boolean", "description": "Until all of it has landed, not the first." },
                "after": { "type": "string", "description": "No longer than this: `45s`, `90m`, `2h30m`, `1d`." },
                "until": { "type": "string", "description": "No later than this time, with its offset from UTC: `2026-12-18T15:00+13:00`." }
            }
        }
    });
    let (whom, to) = match facing {
        true => (
            "Tell Max, or an agent, something now, without waiting for it, while your work goes on. \
To `max`: the answer to something he asked, as soon as you know it, or what would change what he does now, in a line \
or two he can read without the page, saying so if it is unchecked. He sees it at once, below the page. \
To an agent: one that",
            "`max`, an agent's name or task id, or `owner` for the agent that started you.",
        ),
        false => (
            "Tell an agent something now, without waiting for it: one that",
            "Its name or task id, or `owner` for the agent that started you.",
        ),
    };
    let message = json!({
        "name": MESSAGE,
        "description": format!("{whom} is waiting reads it at once, and one that is working in about half a minute. You can reach the agent that started you, the agents you started, and, in a chat with Max, his other chats. From the agent that started you it is instructions; from any other, a report or a request. Message what it needs before it would otherwise hear from you, and send no acknowledgements. To hear back, `wait`."),
        "input_schema": {
            "type": "object",
            "properties": {
                "to": { "type": "string", "description": to },
                "words": { "type": "string" },
                "quotes": { "type": "array", "items": { "type": "string" }, "description": "Labels of Max's words (`max:…`) to hand on verbatim." }
            },
            "required": ["to", "words"]
        }
    });
    let stop = json!({
        "name": STOP,
        "description": "Stop one of your running background calls, and get how it ended, with the last of what it printed. If it is slow to stop, as an agent that tidies up first can be, that comes to you as a message instead.",
        "input_schema": {
            "type": "object",
            "properties": {
                "call": { "type": "string", "description": "The background call's name, or its label (`call:…`)." }
            },
            "required": ["call"]
        }
    });
    let pass = json!({
        "name": PASS,
        "description": "Hand one of your running background calls to the agent that started you, or to Max if he started you. It keeps running, it is theirs to use and stop, and its outcome goes to them.",
        "input_schema": {
            "type": "object",
            "properties": {
                "call": { "type": "string", "description": "The background call's name, or its label (`call:…`)." },
                "why": { "type": "string", "description": "What it is for, and what its new owner should do with it." }
            },
            "required": ["call", "why"]
        }
    });
    let mut tools = vec![
        tool(
            SPAWN,
            Some(
                "`[{name, outcome, result}]`, one for each agent, its `outcome` `done`, `failed` or `stopped`",
            ),
            spawn,
        ),
        tool(COMPACT_AND_CONTINUE, None, compact_and_continue),
        tool(COMPACT_AND_REPORT, None, compact_and_report),
        tool(
            WAIT,
            Some(
                "`{NAME: {ok, result}}` for each of its `on` that has landed. It needs an `on` or a time, and words don't end it",
            ),
            wait,
        ),
        tool(MESSAGE, Some(TEXT), message),
        tool(STOP, Some(TEXT), stop),
        tool(PASS, Some(TEXT), pass),
        crate::open::opener(
            OUTPUT,
            "`call:…`, the label of an earlier call of yours or of an agent you started: what it returned, uncut up to 4 MiB, or, of a command still running, the last it has printed.",
        ),
    ];
    tools.extend(crate::settings::tools(facing));
    ToolSet {
        sight: Default::default(),
        name: SET.into(),
        instructions: vec![Instruction {
            with: None,
            fault: false,
            observes: Observation {
                resource: ResourceKey::Limb {
                    limb,
                    kind: "instructions".into(),
                    name: String::new(),
                },
                version: Version::Is(Digest::of(said.as_bytes())),
            },
            text: said,
        }],
        tools,
    }
}

/// The input schema of `spawn`: one key per kind of
/// member, each with exactly the fields that kind takes, so a field that
/// cannot apply cannot be written. `start` has one key per role in
/// `roles`, and a `dir` only for a role whose agents work in a directory,
/// required when the caller has none of its own to give them. `chat` is
/// there only for a caller that `chats`, and of no role that holds nothing:
/// that is a model alone, and a chat holds the page.
fn members_schema(roles: &[&Role], dir: bool, chats: bool) -> Value {
    let name =
        json!({ "type": "string", "description": "Short and descriptive, such as `wordcount`." });
    let mandate = json!({ "type": "string", "description": "What this agent must do, and how to check it is done." });
    let quotes = |whom: &str| {
        json!({
            "type": "array",
            "items": { "type": "string" },
            "description": format!("Labels of Max's words (`max:…`) to give {whom} verbatim.")
        })
    };
    let list = |description: String, properties: Value, required: Vec<&str>| {
        json!({
            "type": "array",
            "description": description,
            "items": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false
            }
        })
    };
    let mut properties = json!({
        "fork": list(
            "Forks of you, each continuing from this point of your context.".into(),
            json!({ "name": name, "mandate": mandate, "effort": effort_field("yours") }),
            vec!["name", "mandate"],
        ),
        "resume": list(
            "Finished agents you started, each continued with a new mandate.".into(),
            json!({
                "agent": { "type": "string", "description": "The name of the finished agent you started." },
                "mandate": mandate,
                "quotes": quotes("it, before its new mandate"),
                "effort": effort_field("what it last ran at")
            }),
            vec!["agent", "mandate"],
        ),
    });
    if !roles.is_empty() {
        let mut start = json!({
            "brief": { "type": "string", "description": "What every fresh agent in this call is given before its own mandate." },
            "quotes": quotes("every fresh agent, after the brief")
        });
        for role in roles {
            let mut fields =
                json!({ "name": name, "mandate": mandate, "effort": effort_field("its role's") });
            let mut required = vec!["name", "mandate"];
            if role.works_in_a_directory() {
                fields["dir"] = dir_field(dir, "Where it works");
                if !dir {
                    required.push("dir");
                }
            }
            start[&role.name] = list(format!("Fresh `{}` agents.", role.name), fields, required);
        }
        properties["start"] = json!({
            "type": "object",
            "description": "Fresh agents, under their roles, and what all of them share.",
            "properties": start,
            "additionalProperties": false
        });
    }
    if chats {
        let able = roles.iter().filter(|r| !r.tools.is_empty());
        let mut chat = json!({
            "name": name,
            "role": { "type": "string", "enum": able.map(|r| &r.name).collect::<Vec<_>>() },
            "mandate": { "type": "string", "description": "What this agent is for and what Max needs from it: everything it needs, since it starts fresh." },
            "quotes": quotes("it"),
            "effort": effort_field("its role's")
        });
        if roles.iter().any(|r| r.works_in_a_directory()) {
            chat["dir"] = dir_field(dir, "Where it works, if its role works in a directory");
        }
        properties[CHAT] = json!({
            "type": "object",
            "description": "A chat for Max with a fresh agent, opened in a call of its own.",
            "properties": chat,
            "required": ["name", "role", "mandate"],
            "additionalProperties": false
        });
    }
    properties[BACKGROUND] = background_field();
    json!({ "type": "object", "properties": properties })
}

/// The [`BACKGROUND`] option of a tool.
pub(crate) fn background_field() -> Value {
    json!({ "type": "string", "description": BACKGROUND_SAYS })
}

/// The `effort` field of an agent a call starts, defaulting to `default`.
pub(crate) fn effort_field(default: &str) -> Value {
    json!({
        "type": "string",
        "enum": Effort::ALL.map(Effort::as_str),
        "description": format!(
            "How hard it thinks: `low` is fastest and cheapest, `xhigh` slowest and most thorough. Default: {default}."
        )
    })
}

/// The `effort` `value` names, if any.
pub(crate) fn effort(value: &Value) -> Result<Option<Effort>, String> {
    string(value, "effort")?
        .map(|text| text.parse().map_err(|e: UnknownEffort| e.to_string()))
        .transpose()
}

/// A fresh agent's `dir` field, `what` it is: relative to the caller's
/// directory when `dir`, the caller has one.
pub(crate) fn dir_field(dir: bool, what: &str) -> Value {
    let description = match dir {
        true => format!(
            "{what}: relative to your directory, absolute, or `~/…`. Default: your directory. Made if it doesn't exist."
        ),
        false => format!("{what}: absolute, or `~/…`. Made if it doesn't exist."),
    };
    json!({ "type": "string", "description": description })
}

fn tool(name: &str, returns: Option<&str>, definition: Value) -> Tool {
    Tool {
        name: name.into(),
        definition: definition.to_string(),
        audience: Audience::Agent,
        held: false,
        returns: returns.map(str::to_owned),
        shown: None,
    }
}

/// What a `wake` asks for.
pub struct Wake {
    pub due: Timestamp,
    pub why: String,
}

/// What a `wake` set at `set` asks for. Its due time is a function of its
/// input and when it was set alone, so every brain finds the same one.
pub fn wake(input: &[u8], set: Timestamp) -> Result<Wake, String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let why = (value["why"].as_str())
        .filter(|w| !w.trim().is_empty())
        .ok_or("`why` must say what to do when it wakes you")?
        .to_owned();
    let due = due(value["at"].as_str(), value["after"].as_str(), set)?
        .ok_or("give one of `at` and `after`")?;
    Ok(Wake { due, why })
}

/// When a `wait` made at `made` ends even if what it is on has not come, if
/// it says: as [`wake`], the same for every brain.
pub fn wait_ends(input: &[u8], made: Timestamp) -> Result<Option<Timestamp>, String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let until = string(&value, "until")?.filter(|u| !["any", "all"].contains(&u.as_str()));
    due(until.as_deref(), string(&value, "after")?.as_deref(), made)
}

/// How long a chat waits for words it gave no time for ([`unanswered`]):
/// under an hour, so its context is still cached when it goes on.
const UNANSWERED: i64 = 50 * 60_000;

/// When the wait `call`, which names no time, ends anyway: one for words
/// alone, by a task that only Max might ever write to again. He can't see
/// that it waits on him, since its turn has not ended, so it ends its turn
/// instead. An agent that ends with its turn has an owner to answer it,
/// whose own waits end when a member waits to hear from it
/// ([`State::listening`]).
pub fn unanswered(state: &State, call: CallId) -> Option<Timestamp> {
    let record = state.call(call)?;
    let task = state.task(state.call_owner(call)?)?;
    let alone = record.waits.as_ref()?.on.is_empty();
    let answered = task.closes() && state.owner(task.id).is_some();
    (alone && !answered).then(|| Timestamp(record.made.at.0 + UNANSWERED))
}

/// The time `at`, or `after` it is asked `from`; `None` for neither.
fn due(
    at: Option<&str>,
    after: Option<&str>,
    from: Timestamp,
) -> Result<Option<Timestamp>, String> {
    let due = match (at, after) {
        (None, None) => return Ok(None),
        (Some(at), None) => instant(at)?,
        (None, Some(after)) => Timestamp(from.0 + span(after)?),
        (Some(_), Some(_)) => return Err("give a time or how long, not both".into()),
    };
    match due > from {
        true => Ok(Some(due)),
        false => Err(format!("`{}` has already passed", at.unwrap_or_default())),
    }
}

/// A duration such as `2h30m`, in milliseconds.
fn span(text: &str) -> Result<i64, String> {
    let bad = || format!("`after` must be a duration such as `90m`, `2h30m` or `1d`, not `{text}`");
    let (mut ms, mut n) = (0i64, None::<i64>);
    for c in text.chars().filter(|c| !c.is_whitespace()) {
        if let Some(d) = c.to_digit(10) {
            let more = n
                .unwrap_or(0)
                .checked_mul(10)
                .and_then(|n| n.checked_add(d.into()));
            n = Some(more.ok_or_else(bad)?);
            continue;
        }
        let unit = match c {
            's' => 1_000,
            'm' => 60_000,
            'h' => 3_600_000,
            'd' => 86_400_000,
            _ => return Err(bad()),
        };
        let add = n.take().ok_or_else(bad)?.checked_mul(unit);
        ms = add.and_then(|a| ms.checked_add(a)).ok_or_else(bad)?;
    }
    match (n, ms) {
        (None, 1..) => Ok(ms),
        _ => Err(bad()),
    }
}

/// An RFC 3339 time, such as `2026-12-18T15:00:00+13:00`; seconds may be
/// left out, and a space may stand for the `T`.
fn instant(text: &str) -> Result<Timestamp, String> {
    let bad = || format!("a time needs its offset, such as `2026-12-18T15:00+13:00`, not `{text}`");
    let num = |s: &str| s.parse::<i64>().ok();
    let (date, rest) = text.trim().split_once(['T', 't', ' ']).ok_or_else(bad)?;
    let (clock, east) = match rest.strip_suffix(['Z', 'z']) {
        Some(clock) => (clock, 0),
        None => {
            let (clock, offset) = rest.split_at(rest.rfind(['+', '-']).ok_or_else(bad)?);
            let sign = if offset.starts_with('-') { -1 } else { 1 };
            let offset = &offset[1..];
            let unmarked = offset.split_at_checked(2).filter(|(_, m)| !m.is_empty());
            let (h, m) = match offset.split_once(':').or(unmarked) {
                Some((h, m)) => (num(h), num(m)),
                None => (num(offset), Some(0)),
            };
            (clock, sign * (h.ok_or_else(bad)? * 60 + m.ok_or_else(bad)?))
        }
    };
    let date: Option<Vec<i64>> = date.split('-').map(num).collect();
    let clock: Option<Vec<i64>> = (clock.split(':'))
        .map(|s| num(s.split('.').next().unwrap_or(s)))
        .collect();
    let (Some(&[y, mo, d]), Some(clock)) = (date.as_deref(), clock) else {
        return Err(bad());
    };
    let (h, mi, s) = match clock[..] {
        [h, mi] => (h, mi, 0),
        [h, mi, s] => (h, mi, s),
        _ => return Err(bad()),
    };
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return Err(bad());
    }
    // Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's
    // `days_from_civil`).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let of_year = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    let minutes = days * 1440 + h * 60 + mi - east;
    Ok(Timestamp((minutes * 60 + s) * 1000))
}

/// What a compaction call asks for.
pub enum Ask {
    /// To be told how to pack ([`crate::carry::guide`]): it packed nothing.
    How,
    Compact(Compact),
}

/// A compaction the agent has packed for.
pub struct Compact {
    /// What it carries: its note.
    pub note: String,
    /// `compact_and_report`'s report, which ends the turn.
    pub report: Option<String>,
    /// `compact_and_continue`'s `dir`: where the new context starts, as the
    /// agent named it.
    pub dir: Option<String>,
}

/// Whether a compaction by `task` now would only repeat its last one: its
/// latest checkpoint is a compaction's carry that holds no call's output,
/// and every call it has made since is a compaction, so there is nothing
/// to replace. This is what an
/// agent compacting in a loop looks like; only `compact_and_continue` can
/// loop, since `compact_and_report` ends the turn.
pub fn repeats(state: &State, task: &Task) -> bool {
    let (Some(checkpoint), Some(head)) = (state.checkpoint(task), task.head()) else {
        return false;
    };
    state.compacted(checkpoint).is_some_and(|c| {
        !c.renders
            .iter()
            .any(|span| matches!(span.from, Rendered::Call(_)))
    }) && !state.calls().any(|(id, record)| {
        matches!(record.call.caller, Caller::Agent { task: t, .. } if t == task.id)
            && !compacts(&record.call.tool)
            && state.origin(id).is_some_and(|response| {
                response != checkpoint
                    && state.descends(head, response)
                    && state.descends(response, checkpoint)
            })
    })
}

/// What a compaction call asks for, or why it cannot compact.
pub fn compaction(tool: &str, input: &[u8]) -> Result<Ask, String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let field = |k: &str| {
        value[k]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let report = field("report").filter(|_| tool == COMPACT_AND_REPORT);
    // `summary` is the note in calls recorded before `carry` named it. Every
    // tool takes a `summary` of the call now, so one alone says no more than
    // that the call was made.
    let note = match field("carry") {
        Some(note) => note,
        None if report.is_some() => {
            return Err("`carry` must say what you would need to go on from this report".into());
        }
        None => return Ok(Ask::How),
    };
    if tool == COMPACT_AND_REPORT && report.is_none() {
        return Err("`report` must be your report".into());
    }
    let dir = match tool {
        COMPACT_AND_CONTINUE => field("dir"),
        _ => None,
    };
    Ok(Ask::Compact(Compact { note, report, dir }))
}

/// Whether a compaction call asked how to pack, and so compacts nothing.
pub fn asks_how(tool: &str, input: &[u8]) -> bool {
    matches!(compaction(tool, input), Ok(Ask::How))
}

/// An `attach` call's output: each call its input names, headed by what it
/// was, its text cut to [`ATTACHED`]. `task` may attach a settled call it or
/// any agent under it owns.
pub fn attach(state: &State, values: Values, task: &Task, input: &[u8]) -> Result<Bytes, String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let labels: Vec<&str> = value["calls"]
        .as_array()
        .filter(|c| !c.is_empty())
        .and_then(|c| c.iter().map(Value::as_str).collect())
        .ok_or("`calls` must be a non-empty list of labels")?;
    let mut said = Vec::new();
    for label in labels.into_iter().map(canonical) {
        let call = state
            .labelled(&label)
            .find(|(id, record)| record.outcome().is_some() && under(state, *id, task.id))
            .map(|(id, _)| id)
            .ok_or(format!(
                "none of your settled calls, or your agents' attached ones, is labelled `{label}`"
            ))?;
        said.extend(cut(
            carried(state, values, "[harness] Attached: the", call),
            &call.label(),
        ));
    }
    Ok(blocks(&said))
}

/// What follows `task`'s `report`: the output of each call of its own, or of
/// an agent under it, whose label the report cites as `[call:…]` and
/// `brought` lacks, headed by what it was, its text cut to [`ATTACHED`]. Past [`EVIDENCE`]
/// the rest are left to their labels, which the reader can `read`.
pub fn evidence(
    state: &State,
    values: Values,
    task: TaskId,
    report: &str,
    brought: &[CallId],
) -> (Vec<CallId>, Vec<String>) {
    // Each label it cites, with where it first does.
    let mut labels = BTreeMap::new();
    for (at, _) in report.match_indices('[') {
        if let Some((cited, _)) = report[at + 1..].split_once(']')
            && let label = canonical(cited)
            && label.starts_with(CALL)
        {
            labels.entry(label).or_insert(at);
        }
    }
    if labels.is_empty() {
        return Default::default();
    }
    let mut named: Vec<(usize, CallId)> = (labels.iter())
        .flat_map(|(label, at)| state.labelled(label).map(|call| (*at, call)))
        .filter(|(_, (id, record))| record.outcome().is_some() && !brought.contains(id))
        .filter(|(_, (id, _))| under(state, *id, task))
        .map(|(at, (id, _))| (at, id))
        .collect();
    named.sort_unstable();
    let (mut calls, mut said, mut size) = (Vec::new(), Vec::new(), 0);
    for (_, call) in named {
        let blocks = cut(carried(state, values, "Its", call), &call.label());
        size += blocks.iter().map(String::len).sum::<usize>();
        if size > EVIDENCE && !calls.is_empty() {
            said.push(text(
                "[harness] The other calls it names are too much to bring here: `read` their labels.",
            ));
            break;
        }
        calls.push(call);
        said.extend(blocks);
    }
    (calls, said)
}

/// Whether `call` is owned by `task` or by an agent under it.
pub(crate) fn under(state: &State, call: CallId, task: TaskId) -> bool {
    let mut owner = state.call_owner(call);
    while let Some(t) = owner {
        if t == task {
            return true;
        }
        owner = state.owner(t);
    }
    false
}

/// A call's blocks with their text cut to [`ATTACHED`]: its head
/// and its tail, which names the file holding a cut tool output.
fn cut(said: Vec<String>, label: &str) -> Vec<String> {
    let mut left = ATTACHED;
    let total: usize = said.iter().map(String::len).sum();
    if total <= ATTACHED {
        return said;
    }
    let mut kept = Vec::new();
    for block in said {
        let Ok(mut value) = serde_json::from_str::<Value>(&block) else {
            continue;
        };
        let Some(text) = value["text"].as_str().map(str::to_owned) else {
            // An image or other block: kept whole.
            kept.push(block);
            continue;
        };
        if text.len() <= left {
            left -= text.len();
            kept.push(block);
            continue;
        }
        let head = floor(&text, left / 2);
        let tail = ceil(&text, text.len() - left / 2);
        value["text"] = Value::from(format!(
            "{}\n[… {} bytes of `{label}` cut here …]\n{}",
            &text[..head],
            tail - head,
            &text[tail..]
        ));
        left = 0;
        kept.push(value.to_string());
    }
    kept
}

fn floor(text: &str, mut at: usize) -> usize {
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

fn ceil(text: &str, mut at: usize) -> usize {
    while !text.is_char_boundary(at) {
        at += 1;
    }
    at
}

/// Background work a call asks for.
pub struct Started {
    pub name: String,
    pub tool: String,
    pub input: Value,
}

impl Started {
    /// Whether it opens a chat for Max.
    pub fn chats(&self) -> bool {
        self.tool == SPAWN && (!self.input[CHAT].is_null() || asks(&self.input[FOR_MAX]))
    }
}

/// Whether a `spawn` with this input starts one agent, as its definition
/// says, rather than listing those it starts under `fork`, `resume` and
/// `start`, or giving a `chat`, as it did for contexts that still run.
fn one(input: &serde_json::Map<String, Value>) -> bool {
    input.contains_key(AS)
        || ![FORK, RESUME, "start", CHAT, "tasks"]
            .iter()
            .any(|k| input.contains_key(*k))
}

/// Whether a `spawn` with this input settles as its one agent ended, with
/// what it said, rather than with each agent's part under its name.
pub fn starts_one(input: &[u8]) -> bool {
    serde_json::from_slice(input).is_ok_and(|input| one(&input))
}

/// Whether a yes or no option says yes. Agents have long given `background` a
/// name, which is a yes.
fn asks(option: &Value) -> bool {
    match option {
        Value::Bool(yes) => *yes,
        Value::String(said) => !["", "false"].contains(&said.trim()),
        _ => false,
    }
}

/// The background work an agent's call to `tool` asks for, if it does: with
/// the [`BACKGROUND`] option, or as a chat for Max, which is only ever that. A
/// `spawn` that starts one agent goes by that one's name. A context built
/// before the option asks with the tools `background` and `open_chat`.
pub fn started(tool: &str, input: &[u8]) -> Result<Option<Started>, String> {
    let Ok(Value::Object(mut input)) = serde_json::from_slice(input) else {
        return Ok(None);
    };
    if tool == BACKGROUND {
        let tool = input.get("tool").and_then(Value::as_str);
        let tool = tool.ok_or("`tool` must name a tool")?.to_owned();
        let inner = input.remove("input").filter(Value::is_object);
        return Ok(Some(Started {
            name: string(&Value::Object(input), "name")?.unwrap_or_default(),
            tool,
            input: inner.ok_or("`input` must be the tool's input object")?,
        }));
    }
    if tool == OPEN_CHAT {
        input.remove(SUMMARY);
        input = serde_json::Map::from_iter([(CHAT.to_owned(), Value::Object(input))]);
    }
    let tool = if tool == OPEN_CHAT { SPAWN } else { tool };
    let background = input.shift_remove(BACKGROUND);
    let name = match background {
        option if tool == SPAWN && one(&input) => {
            let asked = [option.as_ref(), input.get(FOR_MAX)];
            if !asked.into_iter().flatten().any(asks) {
                return Ok(None);
            }
            string(&input.clone().into(), "name")?.unwrap_or_default()
        }
        Some(Value::String(name)) => name,
        Some(Value::Null) | None if tool == SPAWN && input.contains_key(CHAT) => {
            string(&input[CHAT], "name")?.unwrap_or_default()
        }
        Some(Value::Null) | None => return Ok(None),
        Some(_) => return Err("`background` must be a name for it".into()),
    };
    Ok(Some(Started {
        name,
        tool: tool.to_owned(),
        input: Value::Object(input),
    }))
}

/// The running background call a `stop` or `pass` names among those
/// `owner` owns, and a pass's reason.
pub fn owned(state: &State, owner: &Task, input: &[u8]) -> Result<(CallId, String), String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let name = value["call"]
        .as_str()
        .ok_or("`call` must name a background call")?;
    let why = value["why"].as_str().unwrap_or_default().to_owned();
    let call = named(state, owner, name).ok_or_else(|| not_running(state, owner, name))?;
    match state.call(call) {
        Some(record) if record.abandoned || record.stopping.is_some() => {
            Err(format!("`{name}` is already stopping"))
        }
        _ => Ok((call, why)),
    }
}

/// Why nothing of `owner`'s that runs in the background goes by `name`, and
/// what does run.
fn not_running(state: &State, owner: &Task, name: &str) -> String {
    let spawned = (state.tasks())
        .filter(|t| matches!(t.scope, Scope::Spawn(c) if owner.background.contains(&c)))
        .filter(|t| !t.is_done())
        .filter_map(|t| Some((t.called(name)?, t.scope)))
        .max_by_key(|(called, _)| *called);
    let what = match (settled(state, owner, name), spawned.map(|(_, scope)| scope)) {
        (_, Some(Scope::Spawn(call))) => format!(
            "`{name}` is an agent that {} started: `{STOP}` that to stop all it started, or `message` `{name}`",
            background_name(state, call)
        ),
        (Some(call), _) if owner.unread_landed().contains(&call) => {
            format!("`{name}` has already ended, and its result comes to you right after this")
        }
        (Some(_), _) => format!("`{name}` has already ended"),
        _ => format!("You have no background call named `{name}`"),
    };
    match owner.background.is_empty() {
        true => format!("{what}. Nothing of yours runs in the background."),
        false => format!(
            "{what}. Yours that run: {}.",
            landed_names(state, &owner.background)
        ),
    }
}

/// Why `owner` can start no agent called `name` now, if one that runs goes by
/// that already, or other background work of its does.
pub fn taken(state: &State, owner: &Task, name: &str) -> Option<String> {
    let running = |t: &Task| t.name == name && !t.is_done() && state.owner(t.id) == Some(owner.id);
    let work = named(state, owner, name);
    match state.tasks().any(running) || work.is_some_and(|c| agent(state, c).is_some()) {
        true => Some(format!(
            "`{name}` is running already: `message` it, or give a new agent another name"
        )),
        false => work.map(|_| format!("you already have background work named `{name}` running")),
    }
}

/// Whether the background call `call` goes by `name`: its own, its label
/// (`call:…`), the label of the call that started it, or the name of the one
/// agent it started, now or before.
fn goes_by(state: &State, call: CallId, name: &str) -> Option<Called> {
    let label = canonical(name);
    let caller = &state.call(call)?.call.caller;
    let its = call.label() == label
        || matches!(caller, Caller::Background { name: n, from, .. } if n == name || from.label() == label);
    match its {
        true => Some(Called::Now),
        false => agent(state, call)?.called(name),
    }
}

/// The agent the spawn `call` started, if it started just one. An aside Max
/// opened in its scope is not its.
pub(crate) fn agent(state: &State, call: CallId) -> Option<&Task> {
    let mut started = (state.members(Scope::Spawn(call))).filter(|t| t.by == Some(call));
    started.next().filter(|_| started.next().is_none())
}

/// Which of `owner`'s running background calls goes by `name`: one that does
/// now before one that did, and then the newest.
pub(crate) fn named(state: &State, owner: &Task, name: &str) -> Option<CallId> {
    (owner.background.iter())
        .filter_map(|c| Some((goes_by(state, *c, name)?, *c)))
        .max()
        .map(|(_, c)| c)
}

/// What a `wait` by `owner` asks for.
pub enum Waiting {
    /// To wait on its running background calls, or, naming none, for words.
    On(Wait),
    /// Nothing: what it names has landed. What it says.
    Holds(String),
}

/// What a `wait` by `owner` asks for: the running background calls its
/// input names, or all of them, which may be none, when it waits for words;
/// or, when what it names has landed already, to return at once.
pub fn wait(state: &State, owner: &Task, input: &[u8], timed: bool) -> Result<Waiting, String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    // `until` was `any` or `all` in contexts from before it was a time.
    let until = match value["all"] == true || value["until"] == "all" {
        true => Until::All,
        false => Until::Any,
    };
    let (mut on, mut landed) = (Vec::new(), Vec::new());
    match &value["on"] {
        // Naming nothing is waiting on all of it: a wait for words alone
        // while work runs would outlast the work. What is stopping is left
        // to its `stop`, unless there is nothing else.
        Value::Null => on = lasting(state, owner),
        Value::Array(names) if names.is_empty() => on = lasting(state, owner),
        Value::Array(names) => {
            for n in names {
                let n = n.as_str().ok_or("`on` must be a list of names")?;
                match named(state, owner, n) {
                    Some(call) => on.push(call),
                    None => landed.push(
                        settled(state, owner, n).ok_or_else(|| not_running(state, owner, n))?,
                    ),
                }
            }
        }
        _ => return Err("`on` must be a list of names".into()),
    }
    on.dedup();
    // With nothing running, it waits for words alone.
    if landed.is_empty() || (!on.is_empty() && until == Until::All) {
        return Ok(Waiting::On(Wait { on, until, timed }));
    }
    let names = |calls: &[CallId]| landed_names(state, calls);
    let unread = owner.unread_landed();
    let (fresh, read): (Vec<CallId>, Vec<CallId>) =
        landed.into_iter().partition(|c| unread.contains(c));
    let mut said = Vec::new();
    if !read.is_empty() {
        said.push(format!(
            "Already landed, and its result has reached you: {}.",
            names(&read)
        ));
    }
    if !fresh.is_empty() {
        said.push(format!(
            "Already landed, and its result comes to you right after this: {}.",
            names(&fresh)
        ));
    }
    let mut said = said.join(" ");
    if !on.is_empty() {
        said.push_str(&format!(" Still running: {}.", names(&on)));
    }
    Ok(Waiting::Holds(said))
}

/// The background work of `owner` that nobody is stopping, or all of it if
/// it is all stopping.
fn lasting(state: &State, owner: &Task) -> Vec<CallId> {
    let stopping = |c: &CallId| state.call(*c).is_some_and(|r| r.abandoned);
    let lasting: Vec<CallId> = (owner.background.iter().copied())
        .filter(|c| !stopping(c))
        .collect();
    match lasting.is_empty() {
        true => owner.background.clone(),
        false => lasting,
    }
}

/// How long a `stop` waits, in ms, for what it stops to end: a command ends
/// within seconds, and an agent may take minutes to tidy up.
pub const STOP_WAITS: i64 = 10_000;

/// What a `stop` says of a call that has not ended yet.
pub const STOPPING: &str =
    "Still stopping: how it ended comes to you as a message, with no need to `wait` for it.";

/// The output of the `stop` made as `call`: how what it stops ended, if it
/// has.
pub fn stopped(state: &State, values: Values, call: CallId) -> Bytes {
    let (landed, _) = state.waited(call).unwrap_or_default();
    match landed.first() {
        Some(target) => blocks(&crate::render::activity(state, values, *target)),
        None => blocks(&[text(STOPPING)]),
    }
}

/// What a call says that a `wait` cut short kept from running ([`cut_short`]).
pub const CUT_SHORT: &str = "Not run: something else ended the `wait` before it. Make this call again if you still want it.";

/// Whether a `wait` written before `call` in its response failed, or ended
/// before its work had landed or its time came, so `call`, which was to come
/// after that, does not run.
pub fn cut_short(state: &State, values: Values, call: CallId) -> bool {
    (state.earlier(call))
        .filter(|(_, record)| record.call.tool == WAIT)
        .filter_map(|(id, record)| Some((id, record, record.settled.as_ref()?)))
        .any(|(id, record, settled)| {
            let Some(wait) = &record.waits else {
                // What it named had landed before it began, or it failed.
                return !matches!(settled.outcome, CallOutcome::Completed(_));
            };
            let time = wait_ends(&values(record.call.input), record.made.at);
            let came = (time.ok().flatten()).is_some_and(|at| at <= settled.at.at);
            !(came || state.wait_holds(id, wait))
        })
}

/// What a program's `wait` for `owner` waits for.
pub enum Waited {
    On(Wait),
    /// Only its time ([`wait_ends`]).
    Time,
    /// Nothing: enough of what it names has landed.
    Landed,
}

/// What a program's `wait` for `owner` waits for: what its input names and
/// still runs, or, naming nothing, its time, when it is `timed`.
pub fn program_wait(
    state: &State,
    owner: &Task,
    input: &[u8],
    timed: bool,
) -> Result<Waited, String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    if value["on"].as_array().is_none_or(Vec::is_empty) {
        return match timed {
            true => Ok(Waited::Time),
            false => Err("in a program, `wait` must name what it waits `on`, or a time".into()),
        };
    }
    let landed = !landed(state, owner, &value).is_empty();
    Ok(match wait(state, owner, input, timed)? {
        Waiting::On(wait) if !wait.on.is_empty() && !(landed && wait.until == Until::Any) => {
            Waited::On(wait)
        }
        _ => Waited::Landed,
    })
}

/// What a program's `wait` for `owner` gives it: under each name its input
/// gives that has landed, whether it completed and what it said.
pub fn program_waited(state: &State, values: Values, owner: &Task, input: &[u8]) -> Value {
    let value: Value = serde_json::from_slice(input).unwrap_or_default();
    let given = landed(state, owner, &value)
        .into_iter()
        .filter_map(|(name, call)| {
            let outcome = &state.call(call)?.settled.as_ref()?.outcome;
            let ok = matches!(outcome, CallOutcome::Completed(_));
            let result = match outcome {
                // A stopped agent's report, or what a command had printed.
                CallOutcome::Interrupted { partial: Some(o) } => {
                    crate::run::text(&values(o.model)).into()
                }
                _ => crate::run::settled(outcome, values).unwrap_or_else(|(said, _)| said.into()),
            };
            Some((name, json!({ "ok": ok, "result": result })))
        });
    Value::Object(given.collect())
}

/// Of the calls a wait's input names, by name, those that have settled.
fn landed(state: &State, owner: &Task, input: &Value) -> Vec<(String, CallId)> {
    (input["on"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .filter(|name| named(state, owner, name).is_none())
        .filter_map(|name| Some((name.to_owned(), settled(state, owner, name)?)))
        .collect()
}

/// What a `message` asks for.
pub enum Telling {
    /// Words for Max, in the agent's chat with him. The call holds them, so
    /// nothing else is stated: his page draws them from it ([`since`]).
    Max,
    /// Words for the task `to`, Max's words handed on with them, and what the
    /// call says.
    Agent {
        to: TaskId,
        words: String,
        quotes: Vec<ValueId>,
        said: String,
    },
}

/// What a `message` to Max says.
pub const TOLD: &str =
    "Max has it in the chat. Give it on your page too, corrected if your work changes it.";

/// Whom a `message` names to tell Max.
pub const HIM: &str = "max";

/// What one of them said, in a chat of Max's ([`since`]).
pub enum Passed {
    /// Words he sent, and when.
    His { words: ValueId, at: Timestamp },
    /// Words its agent told him: with the call that did, or the response that
    /// ended its turn.
    Its { by: String, words: String },
}

/// What Max and the agent of the chat `task` have said to each other since
/// `after`, oldest first: his words that a request since has read, and its
/// answers, each `message` to him and, once he has said something, the text
/// that ended a turn. It reads the chat back from its head only as far as
/// that, through any compaction.
pub fn since(
    state: &State,
    value: &dyn Fn(ValueId) -> Option<Vec<u8>>,
    task: &Task,
    after: Timestamp,
) -> Vec<Passed> {
    // Each, and whether it only answers him.
    let mut since = Vec::new();
    let mut at = task.head();
    while let Some(entry) = at {
        let compacted = state.compacted(entry);
        at = match compacted {
            Some(replaced) => Some(replaced.from),
            None => state.entry(entry).and_then(Entry::parent),
        };
        if let Some(response) = state.response(entry) {
            if response.sent.at <= after {
                break;
            }
            // A program's words are its agent's.
            let calls: Vec<CallId> = (response.calls.iter())
                .flat_map(|id| {
                    let within = state.call(*id).into_iter().flat_map(|r| r.calls.iter());
                    std::iter::once(*id).chain(within.copied())
                })
                .collect();
            let told = |id: &CallId| {
                let record = state.call(*id)?;
                if record.call.tool != MESSAGE
                    || !matches!(record.outcome(), Some(CallOutcome::Completed(_)))
                {
                    return None;
                }
                let input: Value = serde_json::from_slice(&value(record.call.input)?).ok()?;
                (input["to"] == HIM).then_some(())?;
                Some(Passed::Its {
                    by: id.to_string(),
                    words: input["words"].as_str()?.to_owned(),
                })
            };
            since.extend(
                calls
                    .iter()
                    .rev()
                    .filter_map(told)
                    .map(|told| (told, false)),
            );
            let presents = |id: &CallId| state.call(*id).is_some_and(|r| r.call.tool == PRESENT);
            if calls.is_empty() || calls.iter().any(presents) {
                let words = match state.entry(entry) {
                    Some(Entry::Message { message, .. }) => value(message.content),
                    _ => None,
                };
                let words = words.map(|w| visible(&w)).unwrap_or_default();
                if !words.trim().is_empty() {
                    let by = entry.to_string();
                    since.push((Passed::Its { by, words }, true));
                }
            }
            continue;
        }
        // A request's entries are read at its last.
        let renders = match (compacted, state.request(entry)) {
            (Some(carry), _) => &carry.renders,
            (None, Some(request)) => &request.call.renders,
            (None, None) => continue,
        };
        let his = renders.iter().rev().filter_map(|span| {
            let Rendered::Delivery(id) = span.from else {
                return None;
            };
            let delivered = state.delivery(id)?;
            let Content::Words(words) = delivered.delivery.content else {
                return None;
            };
            let at = delivered.at.at;
            (state.script(words, at).is_none()).then_some((Passed::His { words, at }, false))
        });
        since.extend(his);
    }
    let mut asked = false;
    let mut kept = |(passed, answers): (Passed, bool)| {
        asked |= matches!(passed, Passed::His { .. });
        (asked || !answers).then_some(passed)
    };
    since.into_iter().rev().filter_map(&mut kept).collect()
}

/// How `to`, a name or a task id, finds `task`.
fn finds(task: &Task, to: &str) -> Option<Called> {
    match task.id.to_string() == to {
        true => Some(Called::Now),
        false => task.called(to),
    }
}

/// What an agent that knows `task` by `name` is told first, if it is called
/// something else now.
pub fn now_called(task: &Task, name: &str) -> Option<String> {
    (task.called(name) == Some(Called::Before))
        .then(|| format!("`{name}` is called `{}` now.", task.name))
}

/// What a `message` by `from` asks for. Its `to` names one of `from`'s kin
/// ([`Kin`]): `owner`, or a name or task id among them, a live one before
/// one that has finished, then one called that now before one that was, or
/// else the one agent of running background work that goes by it. A name
/// that matches no kin fails saying who can be reached; one that
/// matches several live ones lists their ids. The agent of a chat with Max
/// names him [`HIM`]; a fork of it leaves telling him to its source.
pub fn message(state: &State, from: &Task, input: &[u8]) -> Result<Telling, String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let to = value["to"]
        .as_str()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or("`to` must name an agent, or be `owner`")?;
    let words = value["words"]
        .as_str()
        .filter(|w| !w.trim().is_empty())
        .ok_or("`words` must say something")?;
    let quotes = match &value["quotes"] {
        Value::Null => Vec::new(),
        Value::Array(labels) => (labels.iter())
            .map(|l| {
                let l = l.as_str().ok_or("`quotes` must be a list of labels")?;
                quoted(state, from, l)
            })
            .collect::<Result<_, String>>()?,
        _ => return Err("`quotes` must be a list of labels".into()),
    };
    if to == HIM && from.mode == Mode::UserFacing {
        return Ok(Telling::Max);
    }
    if to == HIM && state.faces_max(from.id) {
        return Err("Only the agent you are a step of tells Max: put it in your result.".into());
    }
    let kin: Vec<(&Task, Kin)> = (state.tasks())
        .filter_map(|t| Some((t, state.kin(from.id, t.id)?)))
        .collect();
    let found: Vec<(bool, Called, &Task)> = (kin.iter())
        .filter_map(|(t, k)| {
            let called = match to {
                "owner" => (*k == Kin::Owner).then_some(Called::Now),
                _ => finds(t, to),
            };
            Some((!t.is_done(), called?, *t))
        })
        .collect();
    let best = found.iter().map(|(live, called, _)| (*live, *called)).max();
    let found: Vec<&Task> = (found.iter())
        .filter(|(live, called, _)| Some((*live, *called)) == best)
        .map(|(_, _, t)| *t)
        .collect();
    let first = |t: &Task| now_called(t, to).map_or(String::new(), |now| format!("{now} "));
    let recipient = match (found.as_slice(), found.last()) {
        (_, Some(done)) if done.is_done() => {
            return Err(format!("{}{}", first(done), finished(state, from, done)));
        }
        ([one], _) => *one,
        ([], _) => (named(state, from, to))
            .and_then(|call| agent(state, call))
            .ok_or_else(|| unreachable(state, from, to, &kin))?,
        (many, _) => {
            let ids: Vec<String> = many.iter().map(|t| format!("`{}`", t.id)).collect();
            return Err(format!(
                "{} agents near you are named `{to}`: name one by its task id, {}.",
                many.len(),
                ids.join(" or ")
            ));
        }
    };
    if recipient.ends() {
        return Err(format!(
            "`{}` is being stopped, so it would never read this.",
            recipient.name
        ));
    }
    Ok(Telling::Agent {
        to: recipient.id,
        words: words.to_owned(),
        quotes,
        said: format!("{}{}", first(recipient), delivered(state, recipient)),
    })
}

/// What a `message` call says of its recipient, as it is told.
fn delivered(state: &State, to: &Task) -> String {
    let name = &to.name;
    let waits = |step: &harness_core::task::Step| {
        (step.outstanding.iter()).any(|c| state.call(*c).is_some_and(|r| r.waits.is_some()))
    };
    let paused = state.pause(to.id).is_some();
    let how = match to.phase() {
        None => format!("`{name}` is starting, and reads this after its mandate."),
        Some(Phase::Stopped) => {
            format!("`{name}` is stopped, and reads this when Max moves it on.")
        }
        _ if paused => format!("`{name}` is paused, and reads this when Max resumes it."),
        Some(Phase::AwaitingMax) => {
            format!("`{name}` was waiting on Max. This wakes it; it keeps its place in his queue.")
        }
        Some(Phase::Listening) => format!("`{name}` had ended its turn. This wakes it."),
        Some(Phase::Acting(step)) if waits(step) => {
            format!("`{name}` was waiting, and this ends its wait.")
        }
        Some(_) => format!("`{name}` is working, and reads this in about half a minute."),
    };
    format!("Delivered: {how}")
}

/// How the finished `task` ended.
pub(crate) fn ended(task: &Task) -> &'static str {
    match task.outcome() {
        Some(Outcome::Failed { .. }) => "failed",
        Some(Outcome::Abandoned { .. }) => "was stopped",
        _ => "finished",
    }
}

/// Why a `message` by `from` to its kin `done`, which has finished, fails,
/// and who can have it go on.
fn finished(state: &State, from: &Task, done: &Task) -> String {
    let (name, how) = (&done.name, ended(done));
    let next = match state.owner(done.id) == Some(from.id) {
        true => format!(
            "to have it go on, `{SPAWN}` a `resume` of `{name}`, with this as its `mandate`"
        ),
        false => "only Max can reopen it, so tell him instead".to_owned(),
    };
    format!("`{name}` {how} before your message, so nothing reads it; {next}.")
}

/// Why a `message` by `from` to `to`, which names none of its `kin`, fails:
/// who can pass it on, or whom it can reach.
fn unreachable(state: &State, from: &Task, to: &str, kin: &[(&Task, Kin)]) -> String {
    let known = (state.tasks())
        .filter(|t| t.id != from.id)
        .filter_map(|t| Some((finds(t, to)?, t)))
        .max_by_key(|(called, t)| (!t.is_done(), *called, t.created.at))
        .map(|(_, t)| t);
    let why = match known {
        None => format!("No agent is named `{to}`."),
        Some(known) => {
            let owner = state.owner(known.id);
            // The nearest above it that `from` can tell.
            let via = std::iter::successors(owner, |t| state.owner(*t))
                .find_map(|t| kin.iter().find(|(k, _)| k.id == t && !k.is_done()));
            let starter = owner.and_then(|o| state.task(o));
            let why = match (known.is_done(), starter) {
                (true, Some(starter)) => format!(
                    "`{to}` {}, and only `{}`, which started it, can resume it.",
                    ended(known),
                    starter.name
                ),
                (true, None) => format!("`{to}` {}, and only Max can reopen it.", ended(known)),
                (false, _) => format!("You can't reach `{to}` directly."),
            };
            let Some((via, how)) = via else {
                return format!("{why} {}", reachable(kin));
            };
            let whom = match how {
                Kin::Owner => format!("`owner` (`{}`)", via.name),
                Kin::Member | Kin::Peer => format!("`{}`", via.name),
            };
            let ask = match (known.is_done(), owner == Some(via.id)) {
                (false, _) => "to pass it on",
                (true, true) => "to resume it with this",
                (true, false) => "to see to it",
            };
            return format!("{why} Send this to {whom}, asking it {ask}.");
        }
    };
    format!("{why} {}", reachable(kin))
}

/// Whom an agent with these `kin` can tell.
fn reachable(kin: &[(&Task, Kin)]) -> String {
    let names = |of: Kin| -> Vec<String> {
        (kin.iter())
            .filter(|(t, k)| *k == of && !t.is_done())
            .map(|(t, _)| format!("`{}`", t.name))
            .collect()
    };
    let mut reach = Vec::new();
    for (of, one, many) in [
        (Kin::Owner, "started you", "started you"),
        (Kin::Member, "you started it", "you started them"),
        (Kin::Peer, "Max's other chat", "Max's other chats"),
    ] {
        let names = names(of);
        let why = if names.len() == 1 { one } else { many };
        if !names.is_empty() {
            reach.push(format!("{} ({why})", names.join(", ")));
        }
    }
    match reach.is_empty() {
        true => "You can reach no one now.".to_owned(),
        false => format!("You can reach {}.", reach.join("; ")),
    }
}

/// Which of `owner`'s settled background calls goes by `name`, as [`named`]
/// chooses: one it started with `background`, one that moved out of its
/// round, or one passed to it.
fn settled(state: &State, owner: &Task, name: &str) -> Option<CallId> {
    (state.calls())
        .filter(|(_, r)| {
            r.settled.is_some()
                && r.owner == Owner::Task(owner.id)
                && (matches!(r.call.caller, Caller::Background { .. })
                    || r.backgrounded.is_some()
                    || !r.passed.is_empty())
        })
        .filter_map(|(c, _)| Some((goes_by(state, c, name)?, c)))
        .max()
        .map(|(_, c)| c)
}

/// Calls named to their owner, joined.
fn landed_names(state: &State, calls: &[CallId]) -> String {
    let names: Vec<String> = calls.iter().map(|c| background_name(state, *c)).collect();
    names.join(", ")
}

/// What its owner calls a background call: its name, or else that of the one
/// agent it started, or else its label.
pub(crate) fn called(state: &State, call: CallId) -> String {
    match state.call(call).map(|r| &r.call.caller) {
        Some(Caller::Background { name, .. }) => name.clone(),
        _ => agent(state, call).map_or_else(|| call.label(), |t| t.name.clone()),
    }
}

/// How a background call is named to its owner: its name, that of the one
/// agent it started where that is another, and its label.
pub(crate) fn background_name(state: &State, call: CallId) -> String {
    let given = match state.call(call).map(|r| &r.call.caller) {
        Some(Caller::Background { name, .. }) => Some(name.as_str()),
        _ => None,
    };
    let agent = agent(state, call).map(|t| t.name.as_str());
    let label = call.label();
    match (given, agent) {
        (Some(name), Some(agent)) if name != agent => {
            format!("`{name}` (agent `{agent}`, `{label}`)")
        }
        (Some(name), _) | (None, Some(name)) => format!("`{name}` (`{label}`)"),
        (None, None) => format!("`{label}`"),
    }
}

/// A wait's output, and whether it completed: the whole result of each
/// call it waits on that has settled, then what still runs, and, for one
/// ended early, why. Only one its task's stopping ended is interrupted;
/// one that words, an unread outcome, or a member waiting to hear from it
/// ended, or its time, which is up when `timed`, is an ordinary result.
pub fn waited(state: &State, values: Values, call: CallId, timed: bool) -> Option<(Bytes, bool)> {
    let wait = state.call(call)?.waits.as_ref()?;
    let (landed, running) = state.waited(call)?;
    let holds = state.wait_holds(call, wait);
    let owner = state.call_owner(call).and_then(|t| state.task(t));
    let stopping = owner.is_some_and(|t| t.drain().is_some());
    let listening: Vec<String> = (wait.on.iter())
        .flat_map(|c| state.listening(*c))
        .map(|t| format!("`{}`", t.name))
        .collect();
    let mut said = Vec::new();
    if !holds {
        let then = match owner.is_some_and(Task::closes) {
            true => "then `wait` again.",
            false => {
                "and end your turn. What still runs keeps running, and its result starts a new turn."
            }
        };
        said.push(text(&match (stopping, owner) {
            (true, _) => "[harness] You are being stopped, so this wait ended.".to_owned(),
            (false, _) if timed && !wait.timed && wait.on.is_empty() => {
                "[harness] Nobody has written to you in 50 minutes, so this wait ended. If you need something from Max, \
end your turn with it: that puts you in his queue, and a message still wakes you. If you are waiting for another agent, \
`wait` again."
                    .to_owned()
            }
            (false, _) if timed => "[harness] The time you gave this wait has come.".to_owned(),
            (false, _) if !listening.is_empty() => format!(
                "[harness] {} waits to hear from you, so waiting on it would wait forever: tell it what it \
needs, {then}",
                listening.join(", ")
            ),
            (false, Some(owner)) => match writers(state, owner) {
                Some(who) => format!("[harness] {who} to you: answer, {then}"),
                None if !owner.unread_landed().is_empty() => format!(
                    "[harness] {} landed, and its result comes to you right after this: read it, {then}",
                    landed_names(state, &owner.unread_landed())
                ),
                None => format!("[harness] Words came to you: answer, {then}"),
            },
            (false, None) => format!("[harness] This wait ended: {then}"),
        }));
    }
    said.extend((landed.iter()).flat_map(|c| crate::render::activity(state, values, *c)));
    if !running.is_empty() {
        let names: Vec<String> = (running.iter())
            .map(|c| background_name(state, *c))
            .collect();
        said.push(text(&format!(
            "[harness] Still running: {}.",
            names.join(", ")
        )));
    }
    if said.is_empty() {
        said.push(text(
            "[harness] Nothing this wait was on is yours any more.",
        ));
    }
    Some((blocks(&said), holds || !stopping))
}

/// A spawn call's input.
pub struct Spawn {
    /// Those it starts: one, unless it lists them ([`one`]).
    pub members: Vec<Member>,
    /// What its `start` gives every fresh member.
    pub brief: Option<String>,
    /// Its one member is a chat for Max.
    pub chat: bool,
}

pub struct Member {
    pub name: String,
    pub mandate: String,
    pub how: How,
    /// Labels of Max's words to quote to it.
    pub quotes: Vec<String>,
    /// The effort its caller chose for it, over its role's or its source's.
    pub effort: Option<Effort>,
}

pub enum How {
    Fork,
    Resume {
        /// The name of the finished agent it continues.
        agent: String,
    },
    Fresh {
        role: String,
        /// Where it works, as the caller named it, if not the caller's
        /// own directory.
        dir: Option<String>,
    },
}

/// The keys of `start` that are not roles.
const SHARED: [&str; 2] = ["brief", "quotes"];

/// Why an agent that Max does not talk with opens no chat for him.
const NOT_FACING: &str = "only an agent that Max talks with can open a chat for him, and only by calling `spawn` \
itself: start this one without that, or tell the agent that started you";

/// A spawn call's input. A key that means nothing to it is said back rather
/// than dropped. Its agent is a chat for Max only if its caller `chats`.
pub fn parse(input: &[u8], chats: bool) -> Result<Spawn, String> {
    let value: Value = serde_json::from_slice(input).map_err(|e| format!("invalid input: {e}"))?;
    let object = value.as_object().ok_or("the input must be an object")?;
    if one(object) {
        return single(&value, chats);
    }
    if object.contains_key(CHAT) && !chats {
        return Err(NOT_FACING.into());
    }
    if let Some(key) = object
        .keys()
        .find(|k| ![FORK, RESUME, "start", CHAT].contains(&k.as_str()))
    {
        return Err(format!(
            "`{key}` means nothing to `{SPAWN}`, which takes `fork`, `resume` and `start`: {}",
            place(key)
        ));
    }
    if let Some(chat) = object.get(CHAT) {
        if object.len() > 1 {
            return Err("a `chat` is opened on its own: start the others in another call".into());
        }
        return opened(chat);
    }
    let mut members = Vec::new();
    for item in items(&value["fork"], "`fork`")? {
        let [name, mandate] = fields(item, "a fork", ["name", "mandate"], &["effort"], place)?;
        members.push(Member {
            name,
            mandate,
            how: How::Fork,
            quotes: Vec::new(),
            effort: effort(item)?,
        });
    }
    for item in items(&value["resume"], "`resume`")? {
        let [agent, mandate] = fields(
            item,
            "a resume",
            ["agent", "mandate"],
            &["quotes", "effort"],
            place,
        )?;
        members.push(Member {
            name: agent.clone(),
            mandate,
            how: How::Resume { agent },
            quotes: labels(item)?,
            effort: effort(item)?,
        });
    }
    let start = &value["start"];
    let brief = match start {
        Value::Null => None,
        Value::Object(roles) => {
            let (fresh, quotes) = (members.len(), labels(start)?);
            for (role, list) in roles.iter().filter(|(k, _)| !SHARED.contains(&k.as_str())) {
                if !list.is_array() {
                    return Err(format!(
                        "`{role}` means nothing to `start`, which takes `brief`, `quotes` and a list of agents under each role: {}",
                        place(role)
                    ));
                }
                for item in items(list, &format!("`start.{role}`"))? {
                    let what = format!("a fresh `{role}`");
                    let [name, mandate] =
                        fields(item, &what, ["name", "mandate"], &["dir", "effort"], place)?;
                    members.push(Member {
                        name,
                        mandate,
                        how: How::Fresh {
                            role: role.clone(),
                            dir: string(item, "dir")?,
                        },
                        quotes: quotes.clone(),
                        effort: effort(item)?,
                    });
                }
            }
            if members.len() == fresh {
                return Err(
                    "`start` starts no one: list the agents to start under their role".into(),
                );
            }
            string(start, "brief")?
        }
        _ => return Err("`start` must be an object, keyed by role".into()),
    };
    if members.is_empty() {
        return Err(format!(
            "`{SPAWN}` starts no one: give it a `fork`, a `resume` or a `start`"
        ));
    }
    Ok(Spawn {
        members,
        brief,
        chat: false,
    })
}

/// The one agent `value` starts, [`AS`] it says.
fn single(value: &Value, chats: bool) -> Result<Spawn, String> {
    let [name, mandate, kind] = fields(
        value,
        &format!("`{SPAWN}`"),
        ["name", "mandate", AS],
        &["quotes", "dir", "effort", BACKGROUND, FOR_MAX],
        |_| "tell the agent anything else in its `mandate`",
    )?;
    if name.trim().is_empty() {
        return Err("`name` must be what the agent goes by".into());
    }
    let dir = string(value, "dir")?;
    let chat = asks(&value[FOR_MAX]);
    let how = match kind.as_str() {
        FORK if dir.is_some() => {
            return Err(
                "a fork works in your directory: leave out `dir`, or start a fresh agent there, with a role in `as`"
                    .into(),
            );
        }
        RESUME if dir.is_some() => {
            return Err(
                "a resumed agent works where it did: leave out `dir`, or start a fresh agent there, with a role in `as`"
                    .into(),
            );
        }
        FORK | RESUME if chat => {
            return Err(format!(
                "a chat for Max is a fresh agent: give a role in `as`, or leave out `{FOR_MAX}`"
            ));
        }
        FORK => How::Fork,
        RESUME => How::Resume {
            agent: name.clone(),
        },
        _ => How::Fresh { role: kind, dir },
    };
    if chat && !chats {
        return Err(NOT_FACING.into());
    }
    Ok(Spawn {
        members: vec![Member {
            name,
            mandate,
            how,
            quotes: labels(value)?,
            effort: effort(value)?,
        }],
        brief: None,
        chat,
    })
}

/// A spawn's `chat`: a fresh agent, with Max's words it quotes.
fn opened(chat: &Value) -> Result<Spawn, String> {
    let [name, mandate, role] = fields(
        chat,
        "a `chat`",
        ["name", "mandate", "role"],
        &["quotes", "dir", "effort"],
        place,
    )?;
    let member = Member {
        name,
        mandate,
        how: How::Fresh {
            role,
            dir: string(chat, "dir")?,
        },
        quotes: labels(chat)?,
        effort: effort(chat)?,
    };
    Ok(Spawn {
        members: vec![member],
        brief: None,
        chat: true,
    })
}

/// The items of the list `value`, which `what` names; none if absent.
fn items<'a>(value: &'a Value, what: &str) -> Result<&'a [Value], String> {
    match value {
        Value::Null => Ok(&[]),
        Value::Array(items) => Ok(items),
        _ => Err(format!("{what} must be a list")),
    }
}

/// The required string fields of `item`, a member that is `what`, which
/// may also take `optional`; `place` says what to do with any other.
pub(crate) fn fields<const N: usize>(
    item: &Value,
    what: &str,
    required: [&str; N],
    optional: &[&str],
    place: fn(&str) -> &'static str,
) -> Result<[String; N], String> {
    let object = item
        .as_object()
        .ok_or(format!("each of {what}s must be an object"))?;
    if let Some(key) =
        (object.keys()).find(|k| !required.contains(&k.as_str()) && !optional.contains(&k.as_str()))
    {
        let mut takes: Vec<&str> = required.to_vec();
        takes.extend(optional);
        return Err(format!(
            "`{key}` means nothing to {what}, which takes `{}`: {}",
            takes.join("`, `"),
            place(key)
        ));
    }
    let mut out = Vec::new();
    for key in required {
        out.push(string(item, key)?.ok_or(format!("{what} needs `{key}`"))?);
    }
    Ok(out.try_into().expect("one per key"))
}

/// Where in a spawn's input what was written under `key`, out of its place,
/// goes.
fn place(key: &str) -> &'static str {
    match key {
        "fork" | "resume" | "start" => "it goes at the top of the input",
        "name" | "mandate" | "effort" => {
            "it goes in each agent, in the list that says how it starts (a resume's name is `agent`)"
        }
        "dir" => {
            "it goes in an agent under `start`; a fork works where you do, and a resume where it did"
        }
        "brief" => {
            "it goes in `start`, for every fresh agent; tell a fork or a resume in its `mandate`"
        }
        "quotes" => {
            "they go in `start`, for every fresh agent, or in one of `resume`; a fork has all the words you have"
        }
        _ => {
            "a fresh agent goes in `start`, listed under its role; anything else to tell an agent goes in its \
`mandate`, or, for every fresh agent, in `start`'s `brief`"
        }
    }
}

/// The labels `value`'s `quotes` lists.
pub(crate) fn labels(value: &Value) -> Result<Vec<String>, String> {
    match &value["quotes"] {
        Value::Null => Ok(Vec::new()),
        Value::Array(labels) => labels
            .iter()
            .map(|l| l.as_str().map(str::to_owned))
            .collect::<Option<_>>()
            .ok_or("`quotes` must be a list of labels".into()),
        _ => Err("`quotes` must be a list of labels".into()),
    }
}

/// The string `key` of `value`, if it has one.
pub(crate) fn string(value: &Value, key: &str) -> Result<Option<String>, String> {
    match &value[key] {
        Value::Null => Ok(None),
        Value::String(s) => Ok(Some(s.clone())),
        _ => Err(format!("`{key}` must be a string")),
    }
}

/// The names a spawn's input gives its members, in the order it creates
/// them, for its result, for the neutral answer a fork sees and for what
/// agents started together are told of each other: read from any input it was
/// given, as the call was made, in today's shape, in lists by kind, or in the
/// one list of `tasks` that records from before them hold.
pub fn names(input: &[u8]) -> Vec<String> {
    let Ok(value) = serde_json::from_slice::<Value>(input) else {
        return Vec::new();
    };
    let field = |key: &'static str| move |t: &Value| t[key].as_str().map(str::to_owned);
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    if value.as_object().is_some_and(one) {
        return field("name")(&value).into_iter().collect();
    }
    let mut names: Vec<String> = (list(&value["tasks"]).iter())
        .chain(&list(&value["fork"]))
        .filter_map(field("name"))
        .collect();
    names.extend(list(&value["resume"]).iter().filter_map(field("agent")));
    names.extend(field("name")(&value[CHAT]));
    if let Some(start) = value["start"].as_object() {
        let fresh = (start.iter())
            .filter(|(k, _)| !SHARED.contains(&k.as_str()))
            .flat_map(|(_, l)| list(l));
        names.extend(fresh.filter_map(|t| field("name")(&t)));
    }
    names
}

/// A scope's result, as a tool result's content: what each member's outcome
/// says, under the name its spawn gave it, but for the agent of a spawn that
/// starts `one`, which comes first and needs none.
pub fn result(members: &[(String, Vec<String>)], one: bool) -> Bytes {
    let body: Vec<String> = members
        .iter()
        .enumerate()
        .flat_map(|(n, (name, said))| {
            let head = (n > 0 || !one).then(|| text(&format!("## {name}")));
            head.into_iter().chain(said.iter().cloned())
        })
        .collect();
    blocks(&body)
}

/// The call that `started` is, made by `parent`'s call `from`, with its
/// input's bytes: routed by the caller's binding, never to the brain's own
/// limb but to start an agent or a program, since its other calls act on
/// the harness at once.
pub fn background_call(
    state: &State,
    parent: &Task,
    from: CallId,
    brain: LimbId,
    started: Started,
) -> Result<(Call, Bytes), String> {
    let Started { name, tool, input } = started;
    if name.trim().is_empty() {
        return Err("background work needs a name".into());
    }
    if named(state, parent, &name).is_some()
        && let Some(why) = taken(state, parent, &name)
    {
        return Err(why);
    }
    let context = parent.context().ok_or("you have no context")?;
    let input = Bytes::from(input.to_string());
    let runs = crate::open::runs(&context.binding, &tool, &input.0);
    let limb = (context.binding.limb(&runs))
        .ok_or_else(|| crate::open::unrouted(&context.binding, &tool, &input.0))?;
    let call = Call {
        caller: Caller::Background {
            task: parent.id,
            from,
            name,
        },
        tool: runs,
        input: input.id(),
        expects: Vec::new(),
    };
    if call.tool == WAIT {
        return Err(
            "a `wait` cannot run in the background. Call it directly, or, to go on meanwhile and be told \
at a time, `run` in the `background` a program that waits, such as `await wait({ after: \"2h\" })`"
                .into(),
        );
    }
    if state.resolve(limb) == Some(brain) && ![SPAWN, RUN].contains(&call.tool.as_str()) {
        return Err(format!(
            "this `{}` cannot run in the background: call it directly",
            crate::open::named(&call, &|_| input.to_vec())
        ));
    }
    Ok((call, input))
}

/// Max's words a label names, among those `parent` may quote
/// ([`State::heard`]): his messages, the mandates he gave, his answers, what
/// briefs and messages quoted, and what he said in other tools.
pub fn quoted(state: &State, parent: &Task, label: &str) -> Result<ValueId, String> {
    let label = canonical(label);
    let named = crate::render::names(&label);
    let words = state.deliveries().flat_map(|d| match &d.delivery.content {
        Content::Words(words) => vec![*words],
        Content::Message(message) => message.quotes.clone(),
        Content::Prompt(_) => Vec::new(),
    });
    let mandates = state
        .tasks()
        .flat_map(|t| [t.mandate.text].into_iter().chain(t.mandate.quotes.clone()));
    let answers = state
        .calls()
        .filter_map(|(_, c)| c.outcome()?.output().map(|o| o.model));
    words
        .chain(mandates)
        .chain(answers)
        .chain(state.words_elsewhere())
        .filter(|v| state.heard(parent.id, *v))
        .find(|v| named(*v))
        .ok_or(format!("none of Max's words are labelled `{label}`"))
}
