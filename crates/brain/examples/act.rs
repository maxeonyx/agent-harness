//! What Max does at a tab, for a script: a new tab replica on the face at
//! `PORT`, one act, and how the brain took it.
//!
//! ```text
//! act PORT done CHAT      Say the work in the chat CHAT is done, and have
//!                         its agent mark it so (a scripted model's script)
//! act PORT abandon CHAT MS
//!                         Abandon it, with MS milliseconds to finish
//! act PORT stop CALL      Stop a call, such as one passed to Max
//! act PORT chat ROLE DIR TEXT
//!                         Start a chat in ROLE, working in DIR on the
//!                         brain's machine (`-` for a role with none), with
//!                         TEXT as its mandate
//! act PORT standing ROLE DIR TEXT
//!                         Start a standing task in ROLE, working in DIR as
//!                         `chat` does, with TEXT as its mandate: it is
//!                         never in his queue, and each word sent to it
//!                         after its turn ended starts it afresh
//! act PORT say CHAT TEXT  Send TEXT to the chat CHAT, as its next words
//! act PORT notice CHAT FROM TEXT
//!                         Send TEXT to the chat CHAT as from the program
//!                         FROM, such as `dev/follow`, not as Max's words
//! act PORT continue TASK TEXT
//!                         Continue the finished task TASK with TEXT, as
//!                         the page continues a finished chat
//! act PORT fork CHAT TEXT Fork the chat CHAT for TEXT, as the page's Fork
//!                         does
//! act PORT halt CHAT      Stop the chat CHAT: what it is doing is cut off,
//!                         and it waits for his next act on it
//! act PORT interrupt CHAT Have the chat CHAT hear his unread words now: its
//!                         request is cut, its round moves to the background
//! act PORT unsend CHAT DELIVERY
//!                         Take back his words DELIVERY (a pending item's `id`
//!                         in the brain's `/view`) before the chat reads them
//! act PORT back CHAT ENTRY
//!                         Move the chat CHAT back to ENTRY, where it has been
//! act PORT pause TASK     Pause TASK: nothing in it or under it sends a
//!                         request until it is resumed
//! act PORT resume TASK    Resume the paused TASK
//! act PORT rename TASK NAME
//!                         Name TASK, as he does by a double-click on its name
//! act PORT effort TASK LEVEL
//!                         Set TASK's effort, as he does from its menu, on its
//!                         role's model
//! act PORT shown TASK     Say the finished task TASK was on Max's screen,
//!                         as the page does
//! act PORT attribute SESSION [ENTRY] WHO [--because WHY]
//!                         Say whose the sends in SESSION (an outside
//!                         thing: `opencode.box/session:ses_1`) are, or
//!                         its send ENTRY's (`/words` gives both): `max`,
//!                         `agent`, `unknown` or `program:NAME`; by his
//!                         own word, unless WHY is the evidence
//! ```
//!
//! It prints `included` (for a chat, `chat <id>`), or `refused: <why>` and
//! exits 1.

mod device;

use std::env;
use std::process::exit;
use std::time::Duration;

use device::Device;
use harness_core::task::Mode;
use harness_substrate::Status;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let usage = || -> ! {
        eprintln!(
            "usage: act PORT done CHAT | act PORT abandon CHAT MS | act PORT stop CALL | act PORT chat ROLE DIR TEXT | act PORT standing ROLE DIR TEXT | act PORT say CHAT TEXT | act PORT notice CHAT FROM TEXT | act PORT continue TASK TEXT | act PORT fork CHAT TEXT | act PORT halt CHAT | act PORT interrupt CHAT | act PORT unsend CHAT DELIVERY | act PORT back CHAT ENTRY | act PORT pause TASK | act PORT resume TASK | act PORT rename TASK NAME | act PORT effort TASK LEVEL | act PORT shown TASK | act PORT attribute SESSION [ENTRY] WHO [--because WHY]"
        );
        exit(2)
    };
    let Some(port) = args.first().and_then(|p| p.parse().ok()) else {
        usage()
    };
    let mut tab = Device::connect("act", port);
    let mut started = None;
    let n = if let [_, start, role, dir, text] = &args[..]
        && let Some(mode) = match start.as_str() {
            "chat" => Some(Mode::UserFacing),
            "standing" => Some(Mode::Standing),
            _ => None,
        } {
        tab.pump_until(Device::has_roles);
        let Some(role) = tab.role(role) else {
            println!("refused: no role {role}");
            exit(1)
        };
        let (n, task) = tab.start(role, (dir != "-").then_some(dir.as_str()), text, mode);
        started = Some(task);
        n
    } else if let [_, say, chat, text] = &args[..]
        && say == "say"
    {
        let Ok(chat) = chat.parse() else { usage() };
        tab.pump_until(|d| d.tab.view().is_some());
        tab.message(chat, text)
    } else if let [_, notice, chat, from, text] = &args[..]
        && notice == "notice"
    {
        let Ok(chat) = chat.parse() else { usage() };
        tab.pump_until(|d| d.tab.view().is_some());
        tab.notice(chat, from, text)
    } else if let [_, word, from, text] = &args[..]
        && (word == "continue" || word == "fork")
    {
        let Ok(from) = from.parse() else { usage() };
        tab.pump_until(|d| d.tab.view().is_some());
        let (n, task) = match word.as_str() {
            "fork" => tab.fork(from, text),
            _ => tab.resume(from, text),
        };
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
            [word, chat] if word == "halt" || word == "interrupt" => {
                let Ok(chat) = chat.parse() else { usage() };
                let drain = if word == "halt" {
                    harness_core::task::Drain::Stop
                } else {
                    harness_core::task::Drain::Interrupt
                };
                tab.say(harness_core::fact::Batch {
                    values: Vec::new(),
                    facts: vec![harness_core::fact::Fact::Task(
                        chat,
                        harness_core::task::TaskEvent::Drain(drain),
                    )],
                })
            }
            [unsend, chat, delivery] if unsend == "unsend" => {
                let (Ok(chat), Ok(delivery)) = (chat.parse(), delivery.parse()) else {
                    usage()
                };
                tab.say(harness_core::fact::Batch {
                    values: Vec::new(),
                    facts: vec![harness_core::fact::Fact::Task(
                        chat,
                        harness_core::task::TaskEvent::Unsent(delivery),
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
            [rename, task, name] if rename == "rename" => {
                let Ok(task) = task.parse() else { usage() };
                tab.say(harness_core::fact::Batch {
                    values: Vec::new(),
                    facts: vec![harness_core::fact::Fact::Task(
                        task,
                        harness_core::task::TaskEvent::Renamed(name.clone()),
                    )],
                })
            }
            [effort, task, level] if effort == "effort" => {
                let (Ok(task), Ok(level)) = (task.parse(), level.parse()) else {
                    usage()
                };
                let tuning = harness_core::role::Tuning {
                    model: None,
                    effort: Some(level),
                };
                tab.say(harness_core::fact::Batch {
                    values: Vec::new(),
                    facts: vec![harness_core::fact::Fact::Task(
                        task,
                        harness_core::task::TaskEvent::Tuned(tuning),
                    )],
                })
            }
            [word, task] if word == "shown" => {
                let Ok(task) = task.parse() else { usage() };
                tab.say(harness_core::fact::Batch {
                    values: Vec::new(),
                    facts: vec![harness_core::fact::Fact::Shown(task)],
                })
            }
            [attribute, session, rest @ ..] if attribute == "attribute" => {
                use harness_core::words::{Attributed, Who, Whose};
                let Ok(session) = session.parse() else {
                    usage()
                };
                let (rest, evidence) = match rest {
                    [rest @ .., because, why] if because == "--because" => (rest, why.as_str()),
                    _ => (rest, "Max said so at a tab"),
                };
                let (entry, who) = match rest {
                    [entry, who] => (Some(entry.clone()), who),
                    [who] => (None, who),
                    _ => usage(),
                };
                let who = match who.split_once(':') {
                    Some(("program", name)) => Who::Program(name.into()),
                    _ => match who.as_str() {
                        "max" => Who::Max,
                        "agent" => Who::Agent,
                        "unknown" => Who::Unknown,
                        _ => usage(),
                    },
                };
                tab.say(harness_core::fact::Batch {
                    values: Vec::new(),
                    facts: vec![harness_core::fact::Fact::Attributed(Attributed {
                        session,
                        entry,
                        whose: Whose {
                            who,
                            evidence: evidence.into(),
                        },
                        by: harness_core::outside::Performer::Max,
                    })],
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
        _ => match started {
            Some(task) => println!("chat {task}"),
            None => println!("included"),
        },
    }
}
