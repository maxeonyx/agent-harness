//! `harness-limb`: the limb, one process per brain, machine and user, with
//! every tool set this build has; and relaunching a brain by hand:
//!
//!   harness-limb attach [--existing] LIMB   reach the limb, starting it (harness_limb)
//!   harness-limb serve LIMB                 the limb itself, as attach starts it
//!   harness-limb relaunch UNIT TARGET [--one-way] [-- HARNESS-BRAIN-ARG...]
//!   harness-limb install CLONE              prints the build's directory
//!   harness-limb start UNIT HARNESS-BRAIN ARG...   durably, see relaunch::start
//!
//! `relaunch` runs as the `relaunch` tool does, saying each step on stderr,
//! and exits 0 once the new build has opened and outlived its window, 1
//! otherwise. After `--`, the new build's command line, as
//! `relaunch::Asked::args` takes it; without, the running brain's.
use std::path::Path;
use std::process::ExitCode;

use harness_limb::{Kind, carries_nothing};
use harness_limb_builds::relaunch::{self, Asked, Ended};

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
        name: harness_limb_builds::SET,
        open: harness_limb_builds::open,
        check: carries_nothing,
    },
    Kind {
        name: harness_limb_transcripts::SET,
        open: harness_limb_transcripts::open,
        check: carries_nothing,
    },
];

const USAGE: &str = "usage: harness-limb relaunch UNIT TARGET [--one-way] [-- ARG...] | install CLONE | start UNIT ARGV...";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let say = |line: &str| eprintln!("{line}");
    let done = match args.as_slice() {
        ["relaunch", unit, target, rest @ ..] => {
            let Some((one_way, brain_args)) = relaunch_options(rest) else {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            };
            let asked = Asked {
                target: target.to_string(),
                one_way,
                args: brain_args.map(|a| a.iter().map(|s| s.to_string()).collect()),
            };
            let ended = relaunch::relaunch(unit, &asked, None, &say);
            say(&format!("{}: {}", ended.stage(), ended.words()));
            Ok(match ended {
                Ended::Opened(_) => ExitCode::SUCCESS,
                Ended::Refused(_) | Ended::Failed(_) | Ended::WentBack(_) => ExitCode::FAILURE,
            })
        }
        ["install", clone] => relaunch::install(Path::new(clone), &say).map(|build| {
            println!("{}", build.display());
            ExitCode::SUCCESS
        }),
        ["start", unit, argv @ ..] if !argv.is_empty() => {
            let argv: Vec<String> = argv.iter().map(|a| a.to_string()).collect();
            relaunch::start(unit, &argv, &argv, None).map(|()| ExitCode::SUCCESS)
        }
        ["relaunch" | "install" | "start", ..] => Err(USAGE.into()),
        _ => return harness_limb::main(&args, SETS),
    };
    done.unwrap_or_else(|why| {
        eprintln!("harness-limb: {why}");
        ExitCode::FAILURE
    })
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
