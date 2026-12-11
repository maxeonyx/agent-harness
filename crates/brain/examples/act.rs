//! What Max does at a tab, for a script: a new tab replica on the face at
//! `PORT`, one act, and how the brain took it.
//!
//! ```text
//! act PORT done CHAT      Done on the chat CHAT
//! act PORT abandon CHAT MS
//!                         Abandon it, with MS milliseconds to finish
//! act PORT stop CALL      Stop a call, such as one passed to Max
//! act PORT chat ROLE DIR TEXT
//!                         Start a chat in ROLE, working in DIR on the
//!                         brain's machine (`-` for a role with none), with
//!                         TEXT as its mandate
//! act PORT standing ROLE TEXT
//!                         Start a standing task in ROLE, in no directory,
//!                         with TEXT as its mandate
//! act PORT say CHAT TEXT  Send TEXT to the chat CHAT, as its next words;
//!                         prints `delivered <id>`
//! act PORT continue TASK TEXT
//!                         Continue the finished task TASK with TEXT, as
//!                         the page continues a finished chat
//! act PORT interrupt CHAT TURN
//!                         Interrupt the chat CHAT in the turn of request
//!                         TURN (a task's `turn` in the brain's `/view`)
//! act PORT back CHAT ENTRY
//!                         Move the chat CHAT back to ENTRY, where it has been
//! act PORT pause TASK     Pause TASK: nothing in it or under it sends a
//!                         request until it is resumed
//! act PORT resume TASK    Resume the paused TASK
//! act PORT took OWED      Take up OWED, a thing (`github.com/pr:o/r#1`) or
//!                         a chat's reply (`reply:TASK`)
//! act PORT finished OWED  Say the thing OWED is done
//! act PORT retracted OWED Take back his word that ended OWED: put it back
//! act PORT goal NAME      State a goal of his; prints `goal <id>`
//! act PORT order GOAL...  Order his goals, most important first
//! act PORT serves OWED GOAL
//!                         Say OWED serves GOAL
//! act PORT needs OWED ON  Say OWED cannot be done before ON
//! act PORT fact JSON [TEXT]...
//!                         State the fact JSON as his page states one: a
//!                         proposal's `plan` to accept it, or
//!                         `{"Declined": plan}` to decline it; each TEXT
//!                         is a value it names, carried with it, and `$1`
//!                         in JSON is the first TEXT's id
//! act PORT stretch SPLITTER TEXT
//!                         Say TEXT into his box: plain words, a draft
//!                         beside the splitter, sent at once
//! ```
//!
//! It prints `included` (or what it made: `chat <id>`), or `refused: <why>` and
//! exits 1.

mod device;

use std::env;
use std::process::exit;
use std::time::Duration;

use device::Device;
use harness_substrate::Status;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let usage = || -> ! {
        eprintln!(
            "usage: act PORT done CHAT | act PORT abandon CHAT MS | act PORT stop CALL | act PORT chat ROLE DIR TEXT | act PORT standing ROLE TEXT | act PORT say CHAT TEXT | act PORT continue TASK TEXT | act PORT interrupt CHAT TURN | act PORT back CHAT ENTRY | act PORT pause TASK | act PORT resume TASK | act PORT took OWED | act PORT finished OWED | act PORT retracted OWED | act PORT goal NAME | act PORT order GOAL... | act PORT serves OWED GOAL | act PORT needs OWED ON | act PORT fact JSON [TEXT]... | act PORT stretch SPLITTER TEXT"
        );
        exit(2)
    };
    let Some(port) = args.first().and_then(|p| p.parse().ok()) else {
        usage()
    };
    let mut tab = Device::connect("act", port);
    let mut started = None;
    let mut minted = None;
    let mut delivered = None;
    let n = if let [_, chat, role, dir, text] = &args[..]
        && chat == "chat"
    {
        tab.pump_until(|d| d.tab.view().is_some());
        let Some(role) = tab.role(role) else {
            println!("refused: no role {role}");
            exit(1)
        };
        let (n, task) = tab.chat(role, (dir != "-").then_some(dir.as_str()), text);
        started = Some(task);
        n
    } else if let [_, standing, role, text] = &args[..]
        && standing == "standing"
    {
        tab.pump_until(|d| d.tab.view().is_some());
        let Some(role) = tab.role(role) else {
            println!("refused: no role {role}");
            exit(1)
        };
        let (n, task) = tab.start(role, None, text, harness_core::task::Mode::Standing);
        started = Some(task);
        n
    } else if let [_, say, chat, text] = &args[..]
        && say == "say"
    {
        let Ok(chat) = chat.parse() else { usage() };
        tab.pump_until(|d| d.tab.view().is_some());
        delivered = Some(harness_core::id::DeliveryId(tab.tab.next().event(0)));
        tab.message(chat, text)
    } else if let [_, stretch, splitter, text] = &args[..]
        && stretch == "stretch"
    {
        let Ok(splitter) = splitter.parse() else {
            usage()
        };
        tab.pump_until(|d| d.tab.view().is_some());
        let draft = harness_core::id::DeliveryId(tab.tab.next().event(0));
        let words = harness_core::value::Bytes::from(text.as_str());
        delivered = Some(draft);
        tab.say(harness_core::fact::Batch {
            facts: vec![
                harness_core::fact::Fact::Draft(
                    draft,
                    harness_core::draft::DraftEvent::Opened {
                        session: splitter,
                        at: None,
                    },
                ),
                harness_core::fact::Fact::Draft(
                    draft,
                    harness_core::draft::DraftEvent::Send {
                        text: words.id(),
                        presses: Vec::new(),
                    },
                ),
            ],
            values: vec![words],
        })
    } else if let [_, resume, from, text] = &args[..]
        && resume == "continue"
    {
        let Ok(from) = from.parse() else { usage() };
        tab.pump_until(|d| d.tab.view().is_some());
        let (n, task) = tab.resume(from, text);
        started = Some(task);
        n
    } else if let [_, back, chat, entry] = &args[..]
        && back == "back"
    {
        let (Ok(chat), Ok(entry)) = (chat.parse(), entry.parse()) else {
            usage()
        };
        tab.pump_until(|d| d.tab.view().is_some());
        tab.back(chat, entry)
    } else {
        tab.pump_until(|d| d.tab.view().is_some());
        match &args[1..] {
            [done, chat] if done == "done" => tab.done(chat.parse().unwrap_or_else(|_| usage())),
            [abandon, chat, ms] if abandon == "abandon" => tab.abandon(
                chat.parse().unwrap_or_else(|_| usage()),
                Duration::from_millis(ms.parse().unwrap_or_else(|_| usage())),
            ),
            [stop, call] if stop == "stop" => tab.stop(call.parse().unwrap_or_else(|_| usage())),
            [interrupt, chat, turn] if interrupt == "interrupt" => {
                let (Ok(chat), Ok(turn)) = (chat.parse(), turn.parse()) else {
                    usage()
                };
                tab.say(harness_core::fact::Batch {
                    values: Vec::new(),
                    facts: vec![harness_core::fact::Fact::Task(
                        chat,
                        harness_core::task::TaskEvent::Drain(harness_core::task::Drain::ToMax {
                            turn,
                        }),
                    )],
                })
            }
            [word, task] if word == "pause" || word == "resume" => {
                let Ok(task) = task.parse() else { usage() };
                let pause = if word == "pause" {
                    harness_core::task::Pause::Now
                } else {
                    harness_core::task::Pause::Off
                };
                tab.say(harness_core::fact::Batch {
                    values: Vec::new(),
                    facts: vec![harness_core::fact::Fact::Task(
                        task,
                        harness_core::task::TaskEvent::Pause(pause),
                    )],
                })
            }
            [word, rest @ ..] if attention(word).is_some() => {
                let id = harness_core::attention::GoalId(tab.tab.next().event(0));
                // In a fact, `$1` is the id of the first text after it, and so on.
                let mut rest = rest.to_vec();
                if word == "fact" && !rest.is_empty() {
                    for (i, text) in rest.clone().iter().enumerate().skip(1).rev() {
                        let id = harness_core::id::ValueId::of(text.as_bytes());
                        rest[0] = rest[0].replace(&format!("${i}"), &id.to_string());
                    }
                }
                let rest = &rest[..];
                let Some(fact) = attention(word).and_then(|f| f(rest, id)) else {
                    usage()
                };
                if word == "goal" {
                    minted = Some(id);
                }
                // A fact's own words, the texts after it, go with it.
                let values = match word.as_str() {
                    "fact" => (rest.iter().skip(1))
                        .map(|t| harness_core::value::Bytes::from(t.as_str()))
                        .collect(),
                    _ => Vec::new(),
                };
                tab.say(harness_core::fact::Batch {
                    values,
                    facts: vec![fact],
                })
            }
            _ => usage(),
        }
    };
    tab.pump_until(|d| d.tab.status(n) != Status::Pending);
    match tab.tab.status(n) {
        Status::Refused(why) => {
            println!("refused: {why}");
            exit(1)
        }
        _ => match (started, minted, delivered) {
            (Some(task), _, _) => println!("chat {task}"),
            (_, Some(goal), _) => println!("goal {goal}"),
            (_, _, Some(words)) => println!("delivered {words}"),
            _ => println!("included"),
        },
    }
}

/// Max's fact of his attention named by `word`, from its arguments and the
/// id a new goal would take.
#[allow(clippy::type_complexity)]
fn attention(
    word: &str,
) -> Option<fn(&[String], harness_core::attention::GoalId) -> Option<harness_core::fact::Fact>> {
    use harness_core::attention::{Aim, Finished, Goal, GoalOrder, Needs, Serves, Took};
    use harness_core::fact::Fact;
    Some(match word {
        "fact" => |a, _| serde_json::from_str(a.first()?).ok(),
        "took" => |a, _| {
            Some(Fact::Took(Took {
                owed: a.first()?.parse().ok()?,
            }))
        },
        "finished" => |a, _| {
            Some(Fact::Finished(Finished {
                owed: a.first()?.parse().ok()?,
            }))
        },
        "retracted" => |a, _| {
            Some(Fact::Retracted(Finished {
                owed: a.first()?.parse().ok()?,
            }))
        },
        "goal" => |a, id| {
            Some(Fact::Goal(Goal {
                id,
                name: a.first()?.clone(),
                kind: Aim::Goal,
                dropped: false,
            }))
        },
        "order" => |a, _| {
            let order = a.iter().map(|g| g.parse().ok()).collect::<Option<_>>()?;
            Some(Fact::GoalOrder(GoalOrder { order }))
        },
        "serves" => |a, _| match a {
            [owed, goal] => Some(Fact::Serves(Serves {
                owed: owed.parse().ok()?,
                goal: Some(goal.parse().ok()?),
            })),
            _ => None,
        },
        "needs" => |a, _| match a {
            [owed, on] => Some(Fact::Needs(Needs {
                owed: owed.parse().ok()?,
                on: on.parse().ok()?,
                holds: true,
            })),
            _ => None,
        },
        _ => return None,
    })
}
