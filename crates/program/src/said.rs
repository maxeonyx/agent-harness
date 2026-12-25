//! What of a value was said: the text that is searched ([`crate::history`]).

use harness_core::id::Digest;
use harness_core::message::MESSAGE;
use serde::Deserialize;
use serde_json::Value;
use serde_json::value::RawValue;

use crate::meta::HIM;

/// Which rules [`said`] reads by. They are this file, so a text kept from
/// when it was another is not taken for what this one would read.
pub fn rules() -> i32 {
    let [a, b, c, d, ..] = Digest::of(include_bytes!("said.rs")).0;
    // Never 0, a new database's `user_version`.
    i32::from_le_bytes([a, b, c, d]) | 1
}

/// A value's text: a message's text blocks and what it tells Max with
/// `message`, joined, or, for words that are not blocks (a mandate Max gave,
/// words said in another tool), the words themselves.
pub(crate) fn said(bytes: &[u8]) -> String {
    /// What of a block is read: a call's input and result can be large.
    #[derive(Deserialize)]
    struct Block<'a> {
        #[serde(rename = "type")]
        kind: String,
        text: Option<String>,
        name: Option<String>,
        #[serde(borrow)]
        input: Option<&'a RawValue>,
    }
    match serde_json::from_slice::<Vec<Block>>(bytes) {
        Ok(blocks) => (blocks.into_iter())
            .filter_map(|b| match b.kind.as_str() {
                "text" => b.text,
                "tool_use" if b.name.as_deref() == Some(MESSAGE) => {
                    to_him(&serde_json::from_str(b.input?.get()).ok()?)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// What a `message` with this input tells Max: words of its agent's, like
/// any it writes him.
pub fn to_him(input: &Value) -> Option<String> {
    (input["to"] == HIM).then(|| input["words"].as_str().map(str::to_owned))?
}
