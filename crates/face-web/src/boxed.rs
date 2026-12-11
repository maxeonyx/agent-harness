//! Max's box as a tab draws it ([`harness_core::cut`]): the splitter his
//! box writes to, and each recent thing he said into it, in pieces, with
//! what is still uncut.

use harness_core::cut::{Piece, To};
use harness_core::id::{TaskId, Timestamp};
use harness_core::state::State;
use harness_core::task::{Origin, Task};
use harness_core::words::SayingId;
use serde_json::{Value, json};

use crate::view::Text;

/// The role whose chat his box writes to.
const SPLITTER: &str = "splitter";

/// How long a stretch whose pieces all went somewhere stays in the row:
/// longer than any tab shows a row that has gone.
const RECENT: i64 = 10 * 60 * 1000;

pub fn row(state: &State, value: Text, now: Timestamp) -> Value {
    let splitters: Vec<&Task> = (state.tasks()).filter(|t| splits(state, t)).collect();
    let live = |task: TaskId| state.task(task).is_some_and(|t| !t.is_done());
    let mut stretches = Vec::new();
    for t in &splitters {
        for saying in state.said_to(t.id) {
            let Some(text) = value(saying.words).map(|b| String::from_utf8_lossy(&b).into_owned())
            else {
                continue;
            };
            let pieces: Vec<&Piece> = state.pieces(&saying).collect();
            let uncut = uncut(&text, &pieces);
            let open = !uncut.is_empty()
                || pieces.iter().any(|p| {
                    !p.placed(live) || (matches!(p.cut.to, To::Chat(_)) && p.sent.is_none())
                });
            let newest = (pieces.iter())
                .map(|p| p.sent.map_or(p.changed, |(_, at)| at.max(p.changed)))
                .max()
                .unwrap_or(saying.at);
            if !open && now.0.saturating_sub(newest.0) > RECENT {
                continue;
            }
            stretches.push(stretch(state, &text, saying, &pieces, uncut, &live));
        }
    }
    stretches.sort_by_key(|s| s["at"].as_i64());
    // The box writes to the newest splitter still running.
    let splitter = (splitters.iter().rev())
        .find(|t| !t.is_done())
        .map(|t| t.id.to_string());
    json!({ "splitter": splitter, "stretches": stretches })
}

fn splits(state: &State, t: &Task) -> bool {
    let Origin::Fresh { role, .. } = &t.origin else {
        return false;
    };
    state.role(*role).is_some_and(|r| r.name == SPLITTER)
}

fn stretch(
    state: &State,
    text: &str,
    saying: SayingId,
    pieces: &[&Piece],
    uncut: Vec<(usize, usize)>,
    live: &dyn Fn(TaskId) -> bool,
) -> Value {
    let pieces: Vec<Value> = (pieces.iter())
        .map(|p| {
            let range = &p.cut.span.range;
            let to = match p.cut.to {
                To::Chat(task) => json!({
                    "chat": task.to_string(),
                    "name": state.task(task).map(|t| t.name.as_str()),
                }),
                To::Kept => json!("list"),
                To::Nothing => json!("nothing"),
            };
            json!({
                "id": p.id.to_string(),
                "start": range.start,
                "end": range.end,
                "text": text.get(range.start as usize..range.end as usize).map(str::trim),
                "about": p.cut.about,
                "to": to,
                "placed": p.placed(live),
                "at": p.at.0,
                "changed": p.changed.0,
                "sent": p.sent.map(|(_, at)| at.0),
            })
        })
        .collect();
    let uncut: Vec<Value> = (uncut.into_iter())
        .map(|(start, end)| json!({ "start": start, "end": end, "text": text[start..end].trim() }))
        .collect();
    json!({
        "at": saying.at.0,
        "words": saying.words.to_string(),
        "text": text,
        "pieces": pieces,
        "uncut": uncut,
    })
}

/// The runs of `text` no piece covers that hold more than whitespace.
fn uncut(text: &str, pieces: &[&Piece]) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut at = 0;
    let ends = (pieces.iter())
        .map(|p| {
            (
                p.cut.span.range.start as usize,
                p.cut.span.range.end as usize,
            )
        })
        .chain([(text.len(), text.len())]);
    for (start, end) in ends {
        if start > at && text.get(at..start).is_some_and(|t| !t.trim().is_empty()) {
            runs.push((at, start));
        }
        at = at.max(end);
    }
    runs
}
