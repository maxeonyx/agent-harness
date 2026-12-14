//! Max's box as a tab draws it ([`harness_core::cut`]): his open chats a
//! piece can go to, and each recent thing he said into it, in pieces, with
//! what is still uncut. A thing with a piece that is lost, or with words
//! uncut, stays until he deals with it.

use harness_core::cut::{Piece, To, text, uncut};
use harness_core::id::{TaskId, Timestamp};
use harness_core::state::State;
use serde_json::{Value, json};

use crate::view::Text;

/// How long a stretch whose pieces all went somewhere stays in the rows:
/// longer than any tab shows a row that has gone.
const RECENT: i64 = 10 * 60 * 1000;

pub fn row(state: &State, value: Text, now: Timestamp) -> Value {
    let open = |task| state.open_chat(task);
    let mut stretches = Vec::new();
    for task in (state.tasks()).filter(|t| state.splits(t)) {
        let saying = State::stretch(task);
        let pieces: Vec<&Piece> = state.pieces(&saying).collect();
        let cutting = !task.is_done();
        let settled = state.whole(&saying)
            && !pieces
                .iter()
                .any(|p| p.lost(open) || (matches!(p.cut.to, To::Chat(_)) && p.sent.is_none()));
        let newest = (pieces.iter())
            .map(|p| p.sent.map_or(p.changed, |(_, at)| at.max(p.changed)))
            .max()
            .unwrap_or(saying.at);
        // An old stretch all of whose words went where he can see is not
        // drawn, and its words are not read.
        if settled && !cutting && now.0.saturating_sub(newest.0) > RECENT {
            continue;
        }
        let stretch = |words: Option<&str>| {
            json!({
                "at": saying.at.0,
                "task": task.id.to_string(),
                "words": saying.words.to_string(),
                "text": words,
                "cutting": cutting,
                "pieces": (pieces.iter()).map(|p| piece(state, words, p, &open)).collect::<Vec<_>>(),
                "uncut": words.map_or(Vec::new(), |words| {
                    (uncut(words, pieces.iter().map(|p| p.cut.span.range.clone())).iter())
                        .map(|r| json!({ "start": r.start, "end": r.end, "text": text(words, r) }))
                        .collect()
                }),
            })
        };
        // Words the record does not hold show as missing, never as nothing.
        let words = value(saying.words).map(|b| String::from_utf8_lossy(&b).into_owned());
        stretches.push(stretch(words.as_deref()));
    }
    stretches.sort_by_key(|s| s["at"].as_i64());
    // Where a piece can go: his open chats, as the fold has them.
    let chats: Vec<Value> = (state.tasks())
        .filter(|t| open(t.id))
        .map(|t| json!({ "id": t.id.to_string(), "name": t.name }))
        .collect();
    json!({ "chats": chats, "stretches": stretches })
}

fn piece(state: &State, words: Option<&str>, p: &Piece, open: &dyn Fn(TaskId) -> bool) -> Value {
    let range = &p.cut.span.range;
    let to = match p.cut.to {
        To::Chat(task) => json!({
            "chat": task.to_string(),
            "name": state.task(task).map(|t| t.name.as_str()),
        }),
        To::Nothing => json!("nothing"),
    };
    json!({
        "id": p.id.to_string(),
        "start": range.start,
        "end": range.end,
        "text": words.and_then(|words| text(words, range)),
        "to": to,
        "his": p.his,
        "lost": p.lost(open),
        "at": p.at.0,
        "changed": p.changed.0,
        "sent": p.sent.map(|(_, at)| at.0),
    })
}
