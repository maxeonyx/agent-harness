//! `harness-limb`: the limb, one process per brain, machine and user, with
//! every tool set this build has; and relaunching its brain ([`relaunch`]):
//!
//!   harness-limb attach [--existing] LIMB   reach the limb, starting it (harness_limb)
//!   harness-limb serve LIMB                 the limb itself, as attach starts it
//!   harness-limb stop LIMB                  end it, and its calls
//!   harness-limb relaunch UNIT TARGET [--one-way] [-- HARNESS-BRAIN-ARG...]
//!   harness-limb start UNIT HARNESS-BRAIN ARG...   durably, see relaunch::start
//!   harness-limb secret-name                `secret-name`, as agents run it (harness_limb_workspace::path)
//!
//! `relaunch` says each step on stderr, how it ended last, and exits 0 once the new build has opened and outlived its window, 1
//! otherwise. After `--`, the new build's command line, as
//! `relaunch::Asked::args` takes it; without, the running brain's.
//!
//! # A deploy
//!
//! What `harness-limb relaunch` does, for `dev/follow` on each push and for `dev/serve`. The build that runs is the judge throughout, and what each stage checks is in the docs of `relaunch.rs`.
//!
//! ```mermaid
//! ---
//! title: "A deploy: what can go wrong, and where it leaves Max's agents"
//! ---
//! flowchart TB
//!   R["Rehearsal, while the running build works on:<br/>the new one reads the live records,<br/>draws his chats, and runs a command<br/>in two scratch brains"]
//!   R -->|"Anything fails, or the<br/>running build couldn't<br/>read what it wrote"| Refused["Refused: no agent was stopped"]
//!   R -->|"All of it passes"| D["The running build starts nothing new,<br/>and replies under way finish, for up to 5 min"]
//!   D --> O["The new build opens the records<br/>The page stays up"]
//!   O -->|"It ends, or takes<br/>over 15 min in all"| Failed["The old build starts again,<br/>on the records as it left them"]
//!   O -->|"It opens"| W["Every agent carries on, on the new build,<br/>which is watched for 3 min"]
//!   W -->|"It ends"| Back["The old build starts again,<br/>skipping any record it can't read"]
//!   W -->|"It lives"| Done["Deployed"]
//! ```
#[macro_use]
extern crate harness_runtime;

use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

use harness_limb::{Kind, carries_nothing, scope};
use harness_limb_workspace::path::SECRET_NAME;

mod relaunch;
use relaunch::{Asked, Ended};

/// Every kind of tool set a limb of this build can offer.
const SETS: &[Kind] = &[
    Kind {
        name: harness_limb_workspace::WORKSPACE,
        open: harness_limb_workspace::open,
        check: harness_limb_workspace::check,
    },
    Kind {
        name: harness_limb_workspace::config::SET,
        open: harness_limb_workspace::config::open,
        check: carries_nothing,
    },
    Kind {
        name: harness_limb_browser::SET,
        open: harness_limb_browser::open,
        check: harness_limb_browser::check,
    },
    Kind {
        name: harness_limb_github::SET,
        open: harness_limb_github::open,
        check: carries_nothing,
    },
    Kind {
        name: harness_limb_transcripts::SET,
        open: harness_limb_transcripts::open,
        check: carries_nothing,
    },
];

const USAGE: &str =
    "usage: harness-limb relaunch UNIT TARGET [--one-way] [-- ARG...] | start UNIT ARGV...";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let say = |line: &str| errln!("{line}");
    let done = match args.as_slice() {
        ["relaunch", unit, target, rest @ ..] => {
            let Some((one_way, brain_args)) = relaunch_options(rest) else {
                errln!("{USAGE}");
                return ExitCode::FAILURE;
            };
            let asked = Asked {
                target: target.to_string(),
                one_way,
                args: brain_args.map(|a| a.iter().map(|s| s.to_string()).collect()),
            };
            leave_the_agents(&args);
            let ended = relaunch::relaunch(unit, &asked, &say);
            say(&format!("{}: {}", ended.stage(), ended.words()));
            Ok(match ended {
                Ended::Opened(_) => ExitCode::SUCCESS,
                Ended::Refused(_) | Ended::Failed(_) | Ended::WentBack(_) => ExitCode::FAILURE,
            })
        }
        ["start", unit, argv @ ..] if !argv.is_empty() => {
            let argv: Vec<String> = argv.iter().map(|a| a.to_string()).collect();
            relaunch::start(unit, &argv, &argv).map(|()| ExitCode::SUCCESS)
        }
        [harness_limb_workspace::PDF, part] => {
            println!("{}", harness_limb_workspace::read_pdf(part));
            return ExitCode::SUCCESS;
        }
        [SECRET_NAME, rest @ ..] => return harness_limb_workspace::path::secret_name(rest),
        ["relaunch" | "start", ..] => Err(USAGE.into()),
        _ => return harness_limb::main(&args, SETS),
    };
    done.unwrap_or_else(|why| {
        errln!("harness-limb: {why}");
        ExitCode::FAILURE
    })
}

/// Run this command line again in a scope of its own beside the brains, if
/// it runs in the agents' slice, as the follower's or an agent's: there it
/// took turns with every build for the CPU, the disk and what memory they
/// are given, and a rehearsal's fold that takes a minute took 25. It keeps
/// half a brain's share of the CPU, and the disk's lowest priority short of
/// idle; what it compiles goes back to the agents' slice (`dev/build`).
/// Returns only if it is not in that slice, or can't leave it.
fn leave_the_agents(args: &[&str]) {
    let agents = |slice: String| slice == "harness.slice" || slice.starts_with("harness-");
    if !scope::own_slice().is_some_and(agents) {
        return;
    }
    let why = std::env::current_exe().map(|exe| {
        Command::new("systemd-run")
            .args(["--user", "--scope", "--quiet", "--collect"])
            .args(["--slice=app.slice", "--property=CPUWeight=50"])
            .args(["--expand-environment=no", "--"])
            .args(["ionice", "-c", "2", "-n", "7"])
            .arg(exe)
            .args(args)
            .exec()
    });
    let why = why.unwrap_or_else(|e| e);
    errln!("harness-limb: it relaunches in the agents' slice, more slowly: {why}");
}

/// `[--one-way] [-- ARG...]`: whether it is one-way, and the new build's
/// command line if one follows `--`.
fn relaunch_options<'a>(rest: &'a [&'a str]) -> Option<(bool, Option<&'a [&'a str]>)> {
    let (one_way, rest) = match rest.split_first() {
        Some((&"--one-way", rest)) => (true, rest),
        _ => (false, rest),
    };
    match rest.split_first() {
        None => Some((one_way, None)),
        Some((&"--", args)) => Some((one_way, Some(args))),
        Some(_) => None,
    }
}
