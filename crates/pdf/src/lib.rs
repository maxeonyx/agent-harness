//! Pages of a PDF. A model is given each page twice, as the provider gives
//! it a PDF: its words, which are exact and hold a table's figures, and a
//! picture of it, which holds the layout, the drawings and what was
//! scanned. A program is given the words.
//!
//! A PDF is a stranger's: call [`read`] only in a confined process.

mod words;

use std::io::Cursor;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hayro::hayro_interpret::{InterpreterCache, InterpreterSettings};
use hayro::hayro_syntax::page::Page;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The largest PDF read. One byte more is enough to be refused.
pub const BYTES: usize = 50 << 20;
/// The most pages one read shows a model: about as many tokens as the most
/// text one gives.
const PAGES: usize = 10;
/// The most of their words, in bytes.
const WORDS: usize = 64 << 10;
/// A picture's longest edge, in pixels: 120 to the inch on A4.
const EDGE: f32 = 1400.0;
const QUALITY: u8 = 80;

/// The pages asked for: `offset` and `limit` as `read` takes them.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub struct Part {
    pub offset: Option<usize>,
    pub limit: Option<usize>,
    /// Whether a program asks, which is given words alone, of any number of
    /// pages.
    #[serde(default)]
    pub program: bool,
}

/// What was read.
#[derive(Serialize, Deserialize)]
pub struct Pages {
    /// The model's content, as JSON blocks.
    pub model: Vec<Value>,
    /// The words, each page's under a `[page N]` line.
    pub words: String,
}

pub fn is(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-")
}

pub fn read(bytes: Vec<u8>, part: Part) -> Result<Pages, String> {
    if bytes.len() > BYTES {
        return Err(format!(
            "it is a PDF of over {} MiB, the most `read` opens: save the pages you need as a smaller one",
            BYTES >> 20
        ));
    }
    let pdf = Pdf::new(bytes).map_err(|e| match e {
        LoadPdfError::Decryption(e) => {
            format!(
                "it is an encrypted PDF, which `read` opens only when no password is needed: {e}"
            )
        }
        LoadPdfError::Invalid => "it is a PDF that is damaged or cut short".to_owned(),
    })?;
    let pages = pdf.pages();
    let count = pages.len();
    if count == 0 {
        return Err("it is a PDF with no page that can be read: damaged or cut short".into());
    }
    let first = part.offset.unwrap_or(1).max(1);
    if first > count {
        return Err(format!(
            "it is a PDF of {count} pages, so it has no page {first}"
        ));
    }
    let limit = part.limit.unwrap_or(usize::MAX).max(1);
    let asked = pages.iter().enumerate().skip(first - 1).take(limit);
    match part.program {
        true => given(asked, count),
        false => shown(asked.take(PAGES), first, count),
    }
}

/// `pages` for a program.
fn given<'a>(
    pages: impl Iterator<Item = (usize, &'a Page<'a>)>,
    count: usize,
) -> Result<Pages, String> {
    let (cache, settings) = (InterpreterCache::new(), InterpreterSettings::default());
    let mut words = String::new();
    let (mut read, mut empty) = (0, true);
    for (n, page) in pages {
        let said = words::words(page, &cache, &settings);
        empty &= said.is_empty();
        read += 1;
        words.push_str(&format!("[page {}]\n{said}\n\n", n + 1));
    }
    if empty {
        return Err(format!(
            "no page asked for ({read} of its {count}) has any text, as when a PDF is scanned: \
call `read` outside a program to see them"
        ));
    }
    let said = format!("(the text of {read} of a PDF's {count} pages, given to its program)");
    Ok(Pages {
        model: vec![json!({ "type": "text", "text": said })],
        words,
    })
}

/// `pages`, from the `first`, for a model.
fn shown<'a>(
    pages: impl Iterator<Item = (usize, &'a Page<'a>)>,
    first: usize,
    count: usize,
) -> Result<Pages, String> {
    let (cache, settings) = (InterpreterCache::new(), InterpreterSettings::default());
    let pictures = RenderCache::new();
    let (mut model, mut words) = (Vec::new(), String::new());
    let mut last = first;
    for (n, page) in pages {
        let said = words::words(page, &cache, &settings);
        let said = match said.is_empty() {
            true => "(no text)",
            false => &said,
        };
        let mut said = format!("[page {}]\n{said}\n\n", n + 1);
        if words.len() + said.len() > WORDS {
            if !model.is_empty() {
                break;
            }
            said.truncate(said.floor_char_boundary(WORDS));
            said.push_str("\n[the rest of this page's text is left out]\n");
        }
        last = n + 1;
        words.push_str(&said);
        model.push(json!({ "type": "text", "text": said.trim_end() }));
        model.push(json!({ "type": "image", "source": {
            "type": "base64",
            "media_type": "image/jpeg",
            "data": STANDARD.encode(picture(page, &pictures, &settings)?),
        } }));
    }
    let on = match last < count {
        true => format!("; read on with offset {}", last + 1),
        false => String::new(),
    };
    let here = match first == last {
        true => format!("page {first}"),
        false => format!("pages {first} to {last}"),
    };
    let head = format!("[{here} of a PDF's {count}, each as its text and then a picture{on}]");
    model.insert(0, json!({ "type": "text", "text": head }));
    Ok(Pages { model, words })
}

/// `page` as a JPEG.
fn picture<'a>(
    page: &'a Page<'a>,
    cache: &RenderCache<'a>,
    settings: &InterpreterSettings,
) -> Result<Vec<u8>, String> {
    let (width, height) = page.render_dimensions();
    let scale = EDGE / width.max(height);
    // A pixel at least, however thin the page.
    let at_least = |edge: f32| scale.max(1.01 / edge);
    let pixels = PixmapSettings {
        x_scale: at_least(width),
        y_scale: at_least(height),
        bg_color: WHITE,
    };
    let drawn = render(page, cache, settings, &RenderSettings::default(), &pixels);
    let rgb: Vec<u8> = (drawn.data().iter())
        .flat_map(|p| [p.r, p.g, p.b])
        .collect();
    let mut out = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut out, QUALITY)
        .write_image(
            &rgb,
            drawn.width().into(),
            drawn.height().into(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|e| format!("a page's picture can't be written: {e}"))?;
    Ok(out.into_inner())
}
