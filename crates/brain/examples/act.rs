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
//!                         with TEXT as its mandate: the attention scheduler
//!                         is `act PORT standing scheduler "Rank my queue."`
//! act PORT say CHAT TEXT  Send TEXT to the chat CHAT, as its next words
//! act PORT continue TASK TEXT
//!                         Continue the finished task TASK with TEXT, as
//!                         the page continues a finished chat
//! act PORT interrupt CHAT TURN
//!                         Interrupt the chat CHAT in the turn of request
//!                         TURN (a task's `turn` in the brain's `/view`), as
//!                         the face's Stop does: the move is his, and
//!                         anything pending sends at once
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
//! act PORT attribute SESSION [ENTRY] WHO
//!                         Say whose the sends in SESSION (an outside
//!                         thing: `opencode.box/session:ses_1`) are, or
//!                         its send ENTRY's (`/words` gives both): `max`,
//!                         `agent`, `unknown` or `program:NAME`
//! ```
//!
//! It prints `included` (for a chat, `chat <id>`), or `refused: <why>` and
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
            "usage: act PORT done CHAT | act PORT abandon CHAT MS | act PORT stop CALL | act PORT chat ROLE DIR TEXT | act PORT standing ROLE TEXT | act PORT say CHAT TEXT | act PORT continue TASK TEXT | act PORT interrupt CHAT TURN | act PORT halt CHAT | act PORT interrupt CHAT | act PORT unsend CHAT DELIVERY | act PORT back CHAT ENTRY | act PORT pause TASK | act PORT resume TASK | act PORT attribute SESSION [ENTRY] WHO"
        );
        exit(2)
    };
    let Some(port) = args.first().and_then(|p| p.parse().ok()) else {
        usage()
    };
    let mut tab = Device::connect("act", port);
    let mut started = None;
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
        tab.message(chat, text)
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
            [attribute, session, rest @ ..]
                if attribute == "attribute" && (1..=2).contains(&rest.len()) =>
            {
                use harness_core::words::{Attributed, Who, Whose};
                let Ok(session) = session.parse() else {
                    usage()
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
                            evidence: "Max said so at a tab".into(),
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
