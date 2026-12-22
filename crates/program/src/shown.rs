//! What a program can't keep from its agent: the words of each call that
//! acts where the program can't undo it ([`harness_core::limb::Tool::shown`]),
//! and any picture a call showed. They follow the program's result whether
//! or not it returned them, so one that clicked the wrong row can't just say
//! it is done.

use harness_core::id::CallId;
use serde_json::Value;

use crate::render::text;

/// How much of what its calls did is shown, in bytes.
const SHOWN: usize = 8 << 10;

/// How many of its pictures are.
const PICTURES: usize = 8;

/// One call's words.
pub struct Did {
    pub call: CallId,
    /// It did not do what it was asked, or nobody knows.
    pub failed: bool,
    /// What in its first line has it kept before those without
    /// ([`harness_core::limb::Tool::shown`]).
    pub first: String,
    pub said: String,
}

impl Did {
    fn line(&self) -> &str {
        self.said.lines().next().unwrap_or_default()
    }

    /// Lower is kept first.
    fn rank(&self) -> usize {
        match (self.failed, self.line().contains(&self.first)) {
            (true, _) => 0,
            (_, true) => 1,
            _ => 2,
        }
    }
}

/// What the calls of the program of `run` did, as its agent is shown it and
/// all of it. The first line of every call comes before the rest of any.
pub fn did(run: CallId, calls: &[Did]) -> (String, String) {
    let told = |d: &Did, said: &str| format!("\n`{}` {said}", d.call.label());
    let all: String = calls.iter().map(|d| told(d, &d.said)).collect();
    if calls.is_empty() || all.len() <= SHOWN {
        return (all.clone(), all);
    }
    let mut order: Vec<usize> = (0..calls.len()).collect();
    order.sort_by_key(|i| calls[*i].rank());
    let mut room = SHOWN;
    let mut kept: Vec<Option<String>> = calls.iter().map(|_| None).collect();
    for i in &order {
        let line = told(&calls[*i], calls[*i].line());
        let Some(left) = room.checked_sub(line.len()) else {
            break;
        };
        room = left;
        kept[*i] = Some(line);
    }
    for i in &order {
        let (Some(line), whole) = (&kept[*i], told(&calls[*i], &calls[*i].said)) else {
            break;
        };
        let Some(left) = (room + line.len()).checked_sub(whole.len()) else {
            break;
        };
        room = left;
        kept[*i] = Some(whole);
    }
    let gone = calls.iter().zip(&kept).filter(|(_, k)| k.is_none());
    let mut left = [0; 3];
    gone.for_each(|(d, _)| left[d.rank()] += 1);
    let first = &calls[0].first;
    let words = [
        "that failed".to_owned(),
        format!("with `{}`", first.trim()),
        "others".to_owned(),
    ];
    let left: Vec<String> = (left.iter().zip(words))
        .filter(|(n, _)| **n > 0)
        .map(|(n, words)| format!("{n} {words}"))
        .collect();
    let what = match left.is_empty() {
        true => "what some of these changed".to_owned(),
        false => format!("{} of its calls", left.join(", ")),
    };
    let view: String = kept.into_iter().flatten().collect();
    let gap = format!(
        "\n[cut to fit: left out here, {what}. It is all in `{}`.]",
        run.label()
    );
    (view + &gap, all)
}

/// The content that shows these calls' pictures.
pub fn pictures(shown: &[(CallId, Value)]) -> Vec<String> {
    let mut blocks = Vec::new();
    for (call, picture) in shown.iter().take(PICTURES) {
        blocks.push(text(&format!("What `{}` shows:", call.label())));
        blocks.push(picture.to_string());
    }
    if let more @ 1.. = shown.len().saturating_sub(PICTURES) {
        let labels: Vec<String> = (shown.iter().skip(PICTURES))
            .map(|(call, _)| format!("`{}`", call.label()))
            .collect();
        blocks.push(text(&format!(
            "{more} more pictures, for `read`: {}",
            labels.join(", ")
        )));
    }
    blocks
}
