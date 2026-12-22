//! A page's words, from where its glyphs are drawn.

use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::hayro_syntax::object::Dict;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{Affine, BezPath, Point, Rect, Vec2};

/// Glyph units in an em.
const EM: f64 = 1000.0;

/// `page`'s words in the order it draws them, a line of it to a line. A gap
/// wider than a letter, as between a table's cells, is a tab.
pub fn words<'a>(
    page: &Page<'a>,
    cache: &InterpreterCache<'a>,
    settings: &InterpreterSettings,
) -> String {
    let (width, height) = page.render_dimensions();
    let bounds = Rect::new(0.0, 0.0, width.into(), height.into());
    let mut context = Context::new(
        Affine::IDENTITY,
        bounds,
        cache,
        page.xref(),
        settings.clone(),
    );
    let mut words = Words::default();
    interpret_page(page, &mut context, &mut words);
    let lines: Vec<&str> = words.said.lines().map(str::trim_end).collect();
    lines.join("\n").trim().to_owned()
}

#[derive(Default)]
struct Words {
    said: String,
    /// Where the last glyph began, and where it ended.
    last: Option<(Point, Point)>,
}

impl Words {
    fn glyph(&mut self, text: &str, at: Affine, advance: f64) {
        let start = at * Point::ZERO;
        let end = at * Point::new(advance, 0.0);
        let along = at * Point::new(EM, 0.0) - start;
        let em = along.hypot();
        if em.is_nan() || em <= 0.0 {
            return;
        }
        if let Some((began, ended)) = self.last {
            // Drawn again in its place: a bold made of two strokes.
            if (start - began).hypot() < em * 0.05 && self.said.ends_with(text) {
                return;
            }
            let gap: Vec2 = start - ended;
            let across = gap.cross(along) / em / em;
            let ahead = gap.dot(along) / em / em;
            let spaced = self.said.ends_with(char::is_whitespace) || text.starts_with(' ');
            // A raised or lowered letter is still in its line.
            if across.abs() > 0.6 || ahead < -0.5 {
                self.said.push('\n');
            } else if ahead > 1.0 {
                self.said.push('\t');
            } else if ahead > 0.15 && !spaced {
                self.said.push(' ');
            }
        }
        self.said.push_str(text);
        self.last = Some((start, end));
    }
}

impl<'a> Device<'a> for Words {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => char::REPLACEMENT_CHARACTER.to_string(),
            };
            let text: String = text.chars().filter(|c| !c.is_control()).collect();
            let advance = match &**glyph {
                hayro::hayro_interpret::font::Glyph::Outline(g) => g.advance_width(),
                hayro::hayro_interpret::font::Glyph::Type3(_) => None,
            };
            let advance = advance.map_or(EM / 2.0, f64::from);
            self.glyph(&text, props.transform * glyph.transform(), advance);
        }
    }
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
    fn begin_marked_content(&mut self, _: &[u8], _: Option<&Dict<'_>>) {}
}
