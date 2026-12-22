//! A response's bytes as text a model reads.

use std::collections::HashSet;
use std::io;

use htmd::element_handler::Handlers;
use htmd::options::{BrStyle, BulletListMarker, NestingDepthLimit, Options};
use htmd::{Element, HtmlToMarkdown};

use crate::address::Address;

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

/// Set a link's text and its address apart until the page is whole
/// ([`links`]): characters Unicode keeps for a program's own use.
const LINK: char = '\u{FDD0}';
const TO: char = '\u{FDD1}';
const END: char = '\u{FDD2}';

/// `bytes` from `address`, of the content type `declared`, as text, with
/// what its reader should know of how it was made; or why it is not text.
pub fn text(
    address: &Address,
    declared: &str,
    bytes: &[u8],
) -> Result<(String, Vec<String>), String> {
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
    let read = markdown(address, &text).map_err(|e| format!("its HTML can't be read: {e}"))?;
    let (read, repeated) = links(&read);
    if repeated {
        notes.push("Where it links to one address again, only the first is shown.".to_owned());
    }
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
/// `<main>`. Each link in it is marked for [`links`], with the whole of its
/// address; one that leads nowhere else, or to no page, is only its text.
fn markdown(address: &Address, html: &str) -> io::Result<String> {
    let parser = HtmlToMarkdown::builder().scripting_enabled(false).build();
    let page = parser.html_to_tree(html)?;
    let base = page.root().find(|n| n.tag_name() == Some("base"));
    let base = base.and_then(|b| address.join(&b.attr("href")?).ok());
    let base = base.unwrap_or_else(|| address.clone());
    let here = address.to_string();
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
        .skip_tags(UNREAD.to_vec())
        .add_handler(vec!["a"], move |handlers: &dyn Handlers, a: &Element| {
            let to = a.node.attr("href").and_then(|to| base.follow(&to));
            let to = to.map(|to| match to.split('#').next() == Some(&here) {
                true => Err(()),
                false => Ok(to),
            });
            let inner = handlers.walk_children(a.node, a.context);
            let said = inner.content.split_whitespace();
            let said = said.collect::<Vec<_>>().join(" ");
            match to {
                // A heading's link to itself is only a mark.
                Some(Err(())) if !said.contains(char::is_alphanumeric) => None,
                Some(Ok(to)) if !said.is_empty() => {
                    let after = match inner.content.ends_with(char::is_whitespace) {
                        true => " ",
                        false => "",
                    };
                    Some(format!("{LINK}{said}{TO}{to}{END}{after}").into())
                }
                _ => match mail(a) {
                    Some(mail) if !said.contains(&mail) => Some(format!("{said} ({mail})").into()),
                    _ => Some(inner),
                },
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

/// The address a `mailto:` link writes to, which its text may not say.
fn mail(a: &Element) -> Option<String> {
    let href = a.node.attr("href")?;
    let mail = href.trim().strip_prefix("mailto:")?;
    let mail = mail.split('?').next()?;
    (!mail.is_empty()).then(|| mail.to_owned())
}

/// `page` with its marked links in markdown, each address once, which on
/// some pages is a third of their length, and whether any came again. Links
/// that only a browser's layout kept apart have a space between them.
fn links(page: &str) -> (String, bool) {
    let mut shown = HashSet::new();
    let mut repeated = false;
    let mut parts = page.split(LINK).peekable();
    let mut whole = parts.next().unwrap_or_default().to_owned();
    while let Some(part) = parts.next() {
        let link = part.split_once(TO);
        let link = link.and_then(|(said, rest)| Some((said, rest.split_once(END)?)));
        let Some((said, (to, after))) = link else {
            // The page's own character, not a mark.
            whole.push_str(part);
            continue;
        };
        match shown.insert(to) {
            true => whole.push_str(&format!("[{said}]({to})")),
            false => {
                repeated = true;
                whole.push_str(said);
            }
        }
        whole.push_str(after);
        if after.is_empty() && parts.peek().is_some() {
            whole.push(' ');
        }
    }
    (whole, repeated)
}
