//! A task's page as a tab draws it: the newest version Max was shown, its
//! body parsed by the one parser the brain checked it with
//! ([`harness_body`]), and each of its pictures with its `size`, so the tab
//! leaves its room before it loads.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use harness_core::id::ValueId;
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
    let mut body = json!(body);
    sized(&mut body, value);
    Some(json!({
        "version": newest.n,
        "at": newest.at.0,
        "held": newest.held.0,
        "body": body,
    }))
}

/// Gives each picture in `block`, a parsed body or any part of one, its size.
fn sized(block: &mut Value, value: Text) {
    match block {
        Value::Object(members) => {
            for (name, of) in members {
                match of {
                    Value::Array(pictures) if name == "Images" => {
                        for picture in pictures {
                            let id = picture["value"].as_str().and_then(|v| v.parse().ok());
                            picture["size"] = json!(id.and_then(|id| size(id, value)));
                        }
                    }
                    _ => sized(of, value),
                }
            }
        }
        Value::Array(blocks) => blocks.iter_mut().for_each(|b| sized(b, value)),
        _ => {}
    }
}

/// The width and height of the picture `id` holds. A row is derived again on
/// every change, and a value never changes, so each is read once.
fn size(id: ValueId, value: Text) -> Option<(u32, u32)> {
    static READ: Mutex<BTreeMap<ValueId, Option<(u32, u32)>>> = Mutex::new(BTreeMap::new());
    let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
    *read.entry(id).or_insert_with(|| {
        let mut blocks = serde_json::from_slice(&value(id)?).ok()?;
        let mut size = None;
        harness_picture::each_image(&mut blocks, &mut |source| {
            size = size.or_else(|| harness_picture::dimensions(&harness_picture::decoded(source)?));
        });
        size
    })
}
