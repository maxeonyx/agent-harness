//! Max's box as a tab draws it ([`harness_core::cut`]): the splitter his
//! box writes to, his open chats a piece can go to, each recent thing he
//! said into it, in pieces, with what is still uncut, and what went nowhere
//! in the last day.

use harness_core::cut::{Piece, SPLITTER, To, text, uncut};
use harness_core::id::{TaskId, Timestamp};
use harness_core::state::State;
use harness_core::task::Task;
use serde_json::{Value, json};

use crate::view::Text;

/// How long a stretch whose pieces all went somewhere stays in the rows:
/// longer than any tab shows a row that has gone.
const RECENT: i64 = 10 * 60 * 1000;

/// How long a piece put on nothing stays in the list of what went nowhere.
const DAY: i64 = 24 * 60 * 60 * 1000;

pub fn row(state: &State, value: Text, now: Timestamp) -> Value {
    let splitters: Vec<&Task> = (state.tasks()).filter(|t| splits(state, t)).collect();
    let open = |task| state.open_chat(task);
    let (mut stretches, mut nowhere) = (Vec::new(), Vec::new());
    for t in &splitters {
        for saying in state.said_to(t.id) {
            let Some(words) = value(saying.words).map(|b| String::from_utf8_lossy(&b).into_owned())
            else {
                continue;
            };
            let pieces: Vec<&Piece> = state.pieces(&saying).collect();
            for p in &pieces {
                if p.cut.to == To::Nothing && now.0.saturating_sub(p.changed.0) < DAY {
                    nowhere.push(piece(state, &words, p, &open));
                }
            }
            let uncut = uncut(&words, pieces.iter().map(|p| p.cut.span.range.clone()));
            let waiting = !uncut.is_empty()
                || pieces.iter().any(|p| {
                    !p.placed(open) || (matches!(p.cut.to, To::Chat(_)) && p.sent.is_none())
                });
            let newest = (pieces.iter())
                .map(|p| p.sent.map_or(p.changed, |(_, at)| at.max(p.changed)))
                .max()
                .unwrap_or(saying.at);
            if !waiting && now.0.saturating_sub(newest.0) > RECENT {
                continue;
            }
            let uncut: Vec<Value> = (uncut.iter())
                .map(|r| json!({ "start": r.start, "end": r.end, "text": text(&words, r) }))
                .collect();
            stretches.push(json!({
                "at": saying.at.0,
                "words": saying.words.to_string(),
                "text": words,
                "pieces": (pieces.iter()).map(|p| piece(state, &words, p, &open)).collect::<Vec<_>>(),
                "uncut": uncut,
            }));
        }
    }
    stretches.sort_by_key(|s| s["at"].as_i64());
    nowhere.sort_by_key(|p| std::cmp::Reverse(p["changed"].as_i64()));
    // The box writes to the newest splitter still running.
    let splitter = (splitters.iter().rev())
        .find(|t| !t.is_done())
        .map(|t| t.id.to_string());
    // Where a piece can go: his open chats, as the fold has them.
    let chats: Vec<Value> = (state.tasks())
        .filter(|t| open(t.id))
        .map(|t| json!({ "id": t.id.to_string(), "name": t.name }))
        .collect();
    let all: Vec<String> = splitters.iter().map(|t| t.id.to_string()).collect();
    json!({
        "splitter": splitter,
        "splitters": all,
        "chats": chats,
        "stretches": stretches,
        "nowhere": nowhere,
    })
}

fn splits(state: &State, t: &Task) -> bool {
    state.role(t.role).is_some_and(|r| r.name == SPLITTER)
}

fn piece(state: &State, words: &str, p: &Piece, open: &dyn Fn(TaskId) -> bool) -> Value {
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
        "text": text(words, range),
        "about": p.cut.about,
        "to": to,
        "placed": p.placed(open),
        "at": p.at.0,
        "changed": p.changed.0,
        "sent": p.sent.map(|(_, at)| at.0),
    })
}
