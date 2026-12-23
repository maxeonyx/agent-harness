//! Text as words are looked for in it: its bare letters, without case,
//! accents, macrons or other marks, so `kereru` is found in `Kererū` and
//! `Kererū` in `kereru`. Every search compares bare text with bare words, and
//! the page's own does the same (`bare` in its `base.js`), so the two
//! find the same matches.

use std::ops::Range;

use unicode_normalization::char::{decompose_canonical, is_combining_mark};

/// `text` without case or marks. A letter with its mark is one character or
/// two, and is the same letter here either way.
pub fn bare(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        each(c, &mut |b| out.push(b));
    }
    out
}

/// Where in `text` the bytes `at` of its [`bare`] text come from: whole
/// letters, each with its marks.
pub fn whence(text: &str, at: Range<usize>) -> Range<usize> {
    let (mut start, mut n) = (None, 0);
    for (i, c) in text.char_indices() {
        let from = n;
        each(c, &mut |b| n += b.len_utf8());
        if from >= at.end && n > from {
            return start.unwrap_or(i)..i;
        }
        if n > at.start && start.is_none() {
            start = Some(i);
        }
    }
    start.unwrap_or(text.len())..text.len()
}

/// What of `c` is left bare: nothing of a mark, and one or more of a letter.
fn each(c: char, out: &mut impl FnMut(char)) {
    if c.is_ascii() {
        return out(c.to_ascii_lowercase());
    }
    for lower in c.to_lowercase() {
        decompose_canonical(lower, |b| {
            if !is_combining_mark(b) {
                out(b);
            }
        });
    }
}
