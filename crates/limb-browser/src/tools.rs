//! What the browser limb offers: its tools, and the instructions for them.

use harness_core::call::BACKGROUND_SAYS;
use harness_core::limb::{Audience, TEXT, Tool};
use serde_json::{Value as Json, json};

use crate::step::SENT;

pub const TAB: &str = "tab";
pub const TABS: &str = "tabs";
pub const LOOK: &str = "look";
pub const GOTO: &str = "goto";
pub const CLICK: &str = "click";
pub const FILL: &str = "fill";
pub const TYPE: &str = "type";
pub const PRESS: &str = "press";
pub const WAIT_FOR: &str = "wait_for";
pub const EVALUATE: &str = "evaluate";
pub const SCREENSHOT: &str = "screenshot";
pub const FRONT: &str = "front";
/// What only contexts from before the rest hold ([`crate::script`]).
pub const BROWSER: &str = "browser";
pub const PAGE: &str = "page";

/// Whether a call cut off part way may simply run again: only what never
/// acts in a page. A script may.
pub fn rerun(tool: &str) -> bool {
    matches!(tool, TABS | LOOK | WAIT_FOR | SCREENSHOT | FRONT)
}

pub fn tools() -> Vec<Tool> {
    let element = json!({ "type": "string", "description": "A ref (`@12`) or a CSS selector." });
    let script = json!({ "type": "string", "description": "An expression, or statements that `return`. May `await`." });
    let accept = json!({ "type": ["boolean", "string"], "description": "Accept what the page then asks (`confirm`), or answer it with this text (`prompt`). `false` expects to dismiss it. Without this it is dismissed, and the call fails saying what was asked." });
    let as_click = json!({ "type": ["boolean", "string"], "description": "As `click`'s." });
    let tab = |properties: Json| {
        let mut all = json!({ "tab": { "type": "string" } });
        for (name, property) in properties.as_object().into_iter().flatten() {
            all[name] = property.clone();
        }
        all
    };
    vec![
        Tool {
            held: true,
            returns: None,
            ..tool(
                TAB,
                TEXT,
                "Open a tab of your own: it runs in the background, and the tab stays open for as long as it runs. \
Its background name is the tab's name: its label (`call:…`), or the `background` name you give it. A `look` or `run` \
written after it in the same response finds it open. `stop` closes the tab; `pass` hands it on, still open.",
                json!({ "url": { "type": "string", "description": "Where it opens; about:blank if absent." }, "background": { "type": "string", "description": BACKGROUND_SAYS } }),
                &[],
            )
        },
        tool(
            TABS,
            "`[{tab, url, title, whose}]`",
            "The tabs you can use, yours and Max's.",
            json!({}),
            &[],
        ),
        tool(
            LOOK,
            TEXT,
            "A tab's page as text, with a ref on each control where it stands (`[@12 button \"Delete\"]`); only the \
dialog, if one is open. A ref is that very element until the page loads again.",
            tab(
                json!({ "element": { "type": "string", "description": "Only this part of the page." } }),
            ),
            &["tab"],
        ),
        acts(
            GOTO,
            TEXT,
            "Go to a URL in a tab, and wait for the page to load.",
            tab(json!({ "url": { "type": "string" }, "accept": as_click })),
            &["tab", "url"],
        ),
        acts(
            CLICK,
            TEXT,
            "Click an element as a person's mouse does, at its centre, scrolled into view. One that is covered or \
disabled is refused with nothing clicked, and so is a selector that several visible elements match.",
            tab(json!({
                "element": element,
                "x": { "type": "number", "description": "With `y`, a point of the viewport in CSS pixels in place of `element`: for what no selector reaches, like a checkbox in another site's frame." },
                "y": { "type": "number" },
                "accept": accept,
            })),
            &["tab"],
        ),
        acts(
            FILL,
            TEXT,
            "Replace what a field holds, as if typed. A `<select>` takes an option's label or value, a date `2026-10-02`.",
            tab(json!({ "element": element, "text": { "type": "string" } })),
            &["tab", "element", "text"],
        ),
        acts(
            TYPE,
            TEXT,
            "Type into whatever has focus, in any frame.",
            tab(json!({ "text": { "type": "string" } })),
            &["tab", "text"],
        ),
        acts(
            PRESS,
            TEXT,
            "Press a key in whatever has focus: `Enter`, `Tab`, `Escape`, `ArrowDown`, `Backspace`, or one character.",
            tab(json!({ "key": { "type": "string" }, "accept": as_click })),
            &["tab", "key"],
        ),
        acts(
            WAIT_FOR,
            TEXT,
            "Wait until an element is there to see, or a script run in the page gives something truthy.",
            tab(json!({
                "element": element,
                "script": script,
                "accept": as_click,
                "timeout_ms": { "type": "integer", "description": "Fail after this long. Default 10000." },
            })),
            &["tab"],
        ),
        acts(
            EVALUATE,
            "what the script gave, as data",
            "Run JavaScript in a tab's page and get what it gives, as JSON: for what `look` doesn't show as you need it, \
such as a table as rows. Act with `click`, `fill` and `type`: a site can tell a script's click from a person's, and many ignore it.",
            tab(json!({ "script": script, "accept": as_click })),
            &["tab", "script"],
        ),
        tool(
            SCREENSHOT,
            "nothing: your program can't see it, and the picture follows its result",
            "A picture of what a tab shows now. Costly: for when `look` can't tell you what is happening.",
            tab(json!({})),
            &["tab"],
        ),
        tool(
            FRONT,
            TEXT,
            "Show a tab in its window and bring the window forward, for Max to look at it.",
            tab(json!({})),
            &["tab"],
        ),
        before(
            BROWSER,
            json!({ "script": { "type": "string" } }),
            &["script"],
        ),
        before(PAGE, tab(json!({ "script": script })), &["tab", "script"]),
    ]
}

/// A tool an agent holds, and what it `returns` to a program.
fn tool(name: &str, returns: &str, description: &str, properties: Json, required: &[&str]) -> Tool {
    let definition = json!({
        "name": name,
        "description": description,
        "input_schema": { "type": "object", "properties": properties, "required": required },
    });
    Tool {
        name: name.into(),
        definition: definition.to_string(),
        audience: Audience::Both,
        held: false,
        returns: Some(returns.into()),
        shown: None,
    }
}

/// One that acts in a page.
fn acts(name: &str, returns: &str, description: &str, properties: Json, required: &[&str]) -> Tool {
    Tool {
        shown: Some(SENT.into()),
        ..tool(name, returns, description, properties, required)
    }
}

/// One no new context holds, that runs for those that do.
fn before(name: &str, properties: Json, required: &[&str]) -> Tool {
    Tool {
        audience: Audience::Max,
        returns: None,
        ..tool(name, "", "", properties, required)
    }
}

/// How to use the browser, rendered into each root that holds it.
pub fn instructions(where_: &str) -> String {
    format!(
        "## The browser\n\n\
Your tabs are in {where_}. It is shared, and you see only your own tabs and Max's. A tab he opened himself is his, named \
by its id in `tabs`: work in it only when your task says to.\n\n\
Each call that acts waits for the page to settle and then says what it did: what the click, key or field was and what that \
is in, what the page sent its own site, what it asked, and what went from the page and came, each new control with its \
ref. So the next step can use those, with no `look` between.\n"
    )
}

/// What `page.js` gives the limb to ask of a page.
pub const PAGE_JS: &str = include_str!("page.js");

/// A key's DevTools description: its `key`, `code`, key code, and the text
/// it types.
pub fn key(name: &str) -> Option<(String, String, u32, Option<String>)> {
    let named = |key: &str, code: u32, text: Option<&str>| {
        Some((key.into(), key.into(), code, text.map(str::to_string)))
    };
    match name {
        "Enter" => named("Enter", 13, Some("\r")),
        "Tab" => named("Tab", 9, None),
        "Escape" => named("Escape", 27, None),
        "Backspace" => named("Backspace", 8, None),
        "Delete" => named("Delete", 46, None),
        "ArrowUp" => named("ArrowUp", 38, None),
        "ArrowDown" => named("ArrowDown", 40, None),
        "ArrowLeft" => named("ArrowLeft", 37, None),
        "ArrowRight" => named("ArrowRight", 39, None),
        "Home" => named("Home", 36, None),
        "End" => named("End", 35, None),
        "PageUp" => named("PageUp", 33, None),
        "PageDown" => named("PageDown", 34, None),
        " " | "Space" => Some((" ".into(), "Space".into(), 32, Some(" ".into()))),
        one if one.chars().count() == 1 => {
            let c = one.chars().next()?;
            // Only a letter's or a digit's key is numbered as its character:
            // `.` is numbered as Delete, and types as its text with none.
            let code = match c.is_ascii_alphanumeric() {
                true => c.to_ascii_uppercase() as u32,
                false => 0,
            };
            Some((one.into(), String::new(), code, Some(one.into())))
        }
        _ => None,
    }
}
