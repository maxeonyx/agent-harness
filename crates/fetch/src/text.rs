//! A response's bytes as text a model reads.

use std::io;

use htmd::element_handler::Handlers;
use htmd::options::{BrStyle, BulletListMarker, NestingDepthLimit, Options};
use htmd::{Element, HtmlToMarkdown};

/// How deep a page's elements may nest: far past any real page's, and well
/// inside the stack.
const DEEPEST: usize = 500;
/// A page with scripts and less text than this probably writes the rest
/// with them.
const LITTLE: usize = 500;
/// What only a browser uses.
const UNREAD: [&str; 11] = [
    "head", "script", "style", "template", "svg", "canvas", "iframe", "button", "input", "select",
    "dialog",
];

/// `bytes`, of the content type `declared`, as text, with what its reader
/// should know of how it was made; or why it is not text.
pub fn text(declared: &str, bytes: &[u8]) -> Result<(String, Vec<String>), String> {
    let mut parts = declared.split(';').map(str::trim);
    let kind = parts.next().unwrap_or_default().to_ascii_lowercase();
    if bytes.starts_with(b"%PDF") || bytes.contains(&0) {
        let kind = match kind.as_str() {
            "" => "a file of no stated type",
            kind => kind,
        };
        return Err(format!("it is {kind}, not text, which `read` can't show"));
    }
    let mut notes = Vec::new();
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        // Only the character it was cut in.
        Err(e) if e.error_len().is_none() => {
            String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned()
        }
        Err(_) => {
            notes.push("It is not in UTF-8, so letters beyond ASCII may be wrong.".to_owned());
            bytes.iter().map(|b| char::from(*b)).collect()
        }
    };
    let html = match kind.as_str() {
        "text/html" | "application/xhtml+xml" => true,
        "" => text.trim_start().starts_with('<'),
        _ => false,
    };
    if !html {
        return Ok((text, notes));
    }
    let read = markdown(&text).map_err(|e| format!("its HTML can't be read: {e}"))?;
    if read.len() < LITTLE && text.contains("<script") {
        notes.push(
            "It has scripts, which `read` doesn't run, and little text without them: the rest may \
be missing."
                .to_owned(),
        );
    }
    Ok((read, notes))
}

/// A page's `<main>`, or all of it where it has none, in markdown under its
/// title: without what only a browser uses, or the site's menus inside its
/// `<main>`, and with its links as it wrote them.
fn markdown(html: &str) -> io::Result<String> {
    let reader = HtmlToMarkdown::builder()
        .options(Options {
            br_style: BrStyle::Backslash,
            bullet_list_marker: BulletListMarker::Dash,
            ul_bullet_spacing: 1,
            ol_number_spacing: 1,
            pad_table_cells: false,
            bare_pre_as_code_block: true,
            nesting_depth_limit: NestingDepthLimit::Omit(DEEPEST),
            ..Options::default()
        })
        .scripting_enabled(false)
        .skip_tags(UNREAD.to_vec())
        .add_handler(vec!["a"], |handlers: &dyn Handlers, a: &Element| {
            let to = a.node.attr("href").map(|to| to.trim().replace(' ', "%20"));
            let inner = handlers.walk_children(a.node, a.context);
            let said = inner
                .content
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            match to {
                // A heading's link to itself is only a mark.
                Some(to) if to.starts_with('#') && said.chars().count() <= 1 => None,
                Some(to) if !to.is_empty() && !to.starts_with('#') && !said.is_empty() => {
                    Some(format!("[{said}]({to})").into())
                }
                _ => Some(inner),
            }
        })
        .add_handler(vec!["nav"], |handlers: &dyn Handlers, nav: &Element| {
            let mut above = nav.node.parent();
            while let Some(node) = above {
                if node.tag_name() == Some("main") {
                    return None;
                }
                above = node.parent();
            }
            handlers.fallback(nav)
        })
        .add_handler(vec!["img"], |_: &dyn Handlers, img: &Element| {
            let alt = img.node.attr("alt")?;
            let alt = alt.trim();
            (!alt.is_empty()).then(|| format!("[image: {alt}]").into())
        })
        .build();
    let page = reader.html_to_tree(html)?;
    let main = page.root().find(|n| n.tag_name() == Some("main"));
    let mut body = match main {
        Some(main) => reader.convert(main)?,
        None => String::new(),
    };
    if body.trim().is_empty() {
        body = reader.convert(page.root())?;
    }
    let title = page.root().find(|n| n.tag_name() == Some("title"));
    let title = title.and_then(|t| Some(t.first_child()?.text()?.to_string()));
    let title = title.unwrap_or_default();
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let body = body.trim();
    Ok(
        match title.is_empty() || body.contains(&format!("# {title}\n")) {
            true => body.to_owned(),
            false => format!("# {title}\n\n{body}"),
        },
    )
}
