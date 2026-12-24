//! Max's words as an agent is given them, with what filled his window as he
//! said each part.
//!
//! A part of his words may say so under one key, `on` ([`On`]): a picture of
//! the chat's page, or a page an agent built, which he opened over the chat to
//! talk about (`closeup.js`). The record keeps the part as he sent it. The
//! model's API takes no such key, so what the agent gets is a line of the
//! harness's before each part that began on something else than the part
//! before, and the part without it. Words with nothing open anywhere are given
//! as they always were, to the byte.

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::render::text;

/// What filled his window as he said a part.
#[derive(Deserialize)]
#[serde(untagged)]
enum On {
    /// A picture of the chat's page: what its agent wrote it shows, and which
    /// of the page's pictures it is.
    Picture { alt: String, nth: usize, of: usize },
    /// A built page: its address, what the link to it said, and what the
    /// page said it was showing.
    Page {
        page: String,
        title: String,
        showing: Option<String>,
    },
}

/// One block of what the agent is given.
pub struct Part {
    pub block: String,
    pub by: By,
}

pub enum By {
    /// The harness: what filled his window from here on.
    Line,
    /// Max, and what was open, as the page that sent it wrote it.
    Max { on: Option<Value> },
}

/// His words' value as the blocks the agent is given: his messages and
/// answers are blocks already; a mandate he gave may be plain text.
pub fn parts(words: &[u8]) -> Vec<Part> {
    let Some(blocks) = blocks(words) else {
        let block = text(&String::from_utf8_lossy(words));
        return vec![Part {
            block,
            by: By::Max { on: None },
        }];
    };
    let mut out = Vec::new();
    let mut last = None;
    let mut looked = false;
    for mut block in blocks {
        let on = block.remove("on");
        // What he attached needs no line: it is what it shows.
        if block["type"] == "text" && on != last {
            let said = line(on.as_ref(), looked);
            out.push(Part {
                block: text(&said),
                by: By::Line,
            });
            looked = true;
            last.clone_from(&on);
        }
        out.push(Part {
            block: Value::Object(block).to_string(),
            by: By::Max { on },
        });
    }
    out
}

/// His words' value as text: what a task's mandate says where it is told.
pub fn plain(words: &[u8]) -> String {
    match blocks(words) {
        Some(blocks) => (blocks.iter())
            .filter_map(|b| b.get("text")?.as_str())
            .collect::<Vec<_>>()
            .join("\n\n"),
        None => String::from_utf8_lossy(words).into_owned(),
    }
}

/// The content blocks `words` are, or none if they are plain text, which
/// may itself be JSON he pasted.
fn blocks(words: &[u8]) -> Option<Vec<Map<String, Value>>> {
    let blocks: Vec<Map<String, Value>> = serde_json::from_slice(words).ok()?;
    let his = |b: &Map<String, Value>| match b.get("type").and_then(Value::as_str) {
        Some("text") => b.get("text").is_some_and(Value::is_string),
        Some("image" | "document") => b.contains_key("source"),
        _ => false,
    };
    blocks.iter().all(his).then_some(blocks)
}

/// The line that says what was open from here on, after one that said so
/// already (`again`) or not.
fn line(on: Option<&Value>, again: bool) -> String {
    let start = match again {
        true => "And this",
        false => "Max said this",
    };
    let Some(on) = on else {
        return format!("[harness] {start} back in the chat, with nothing open over it:");
    };
    let what = match On::deserialize(on) {
        Ok(On::Picture { alt, nth, of }) => {
            let name = match one_line(&alt) {
                alt if alt.is_empty() => "a picture".to_owned(),
                alt => format!("“{alt}”"),
            };
            let place = match of {
                1 => "the picture".to_owned(),
                _ => format!("picture {nth} of {of}"),
            };
            format!("{name} filling his window, {place} on the page he was reading")
        }
        Ok(On::Page {
            page,
            title,
            showing,
        }) => {
            let showing = match one_line(&showing.unwrap_or_default()) {
                showing if showing.is_empty() => showing,
                showing => format!(", which said it was showing “{showing}”"),
            };
            let (title, page) = (one_line(&title), one_line(&page));
            format!("“{title}” ({page}) filling his window{showing}")
        }
        Err(_) => "something open over the chat that this build can't name".to_owned(),
    };
    format!("[harness] {start} with {what}:")
}

/// An agent's or a page's words, in a line of the harness's.
fn one_line(words: &str) -> String {
    let words: Vec<&str> = words.split_whitespace().collect();
    crate::history::cut(&words.join(" "), 300)
}
