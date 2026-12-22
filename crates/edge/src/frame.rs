//! One frame from the browser, read so that whatever it holds, whoever
//! waits for it hears: a frame dropped unread would look like a browser
//! that never answered.

use serde::Deserialize;
use serde_json::{Value as Json, json};

/// What says whom a frame is for. It reads where the whole frame can't,
/// since it skips the rest without looking into it.
#[derive(Deserialize)]
struct Head {
    id: Option<u64>,
    #[serde(rename = "sessionId")]
    session: Option<String>,
    method: Option<String>,
}

/// The message in `text`. An answer that can't be read becomes an error
/// answer saying why, and an event that can't is logged and is `None`.
/// Fails on what is no message at all, after which nothing says whose
/// answer was lost, so the connection has to end.
pub fn read(text: &str) -> Result<Option<Json>, String> {
    let why = match harness_json::read(text) {
        Ok(message) => return Ok(Some(message)),
        Err(e) => e,
    };
    let head: Head =
        serde_json::from_str(text).map_err(|e| format!("it sent what is not a message: {e}"))?;
    let Some(id) = head.id else {
        let method = head.method.unwrap_or_default();
        eprintln!("the browser's event {method} can't be read: {why}");
        return Ok(None);
    };
    let mut answer = json!({ "id": id, "error": {
        "code": -32000,
        "message": format!("the browser answered, but its answer can't be read: {why}"),
    } });
    if let Some(session) = head.session {
        answer["sessionId"] = json!(session);
    }
    Ok(Some(answer))
}
