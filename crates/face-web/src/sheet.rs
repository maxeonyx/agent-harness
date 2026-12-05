//! A task's page as a tab draws it: the newest version Max was shown, its
//! body parsed by the one parser the brain checked it with
//! ([`harness_body`]).

use harness_core::state::State;
use harness_core::task::Task;
use harness_program::page::KINDS;
use serde_json::{Value, json};

use crate::view::Text;

/// `t`'s page, or `None` when it has never presented one.
pub fn row(state: &State, value: Text, t: &Task) -> Option<Value> {
    let page = state.page(t.id)?;
    let newest = page.versions.last()?;
    let body = (newest.sheet.body)
        .and_then(value)
        .map(|text| harness_body::body(&String::from_utf8_lossy(&text), KINDS).0);
    Some(json!({
        "version": newest.n,
        "at": newest.at.0,
        "held": newest.held.0,
        // The response that presented it, so the chat draws the page there.
        "entry": (page.presented).and_then(|call| state.origin(call)).map(|e| e.to_string()),
        "body": body,
    }))
}
