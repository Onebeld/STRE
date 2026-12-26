//! UTF-8 character boundary navigation, word range detection, and selection [`TextRun`] splitting.
//!
//! # Example
//!
//! ```rust
//! use pleasant_gpui::utils::text::{next_char_boundary, prev_char_boundary, word_range_at};
//!
//! let text = "hello world";
//! assert_eq!(word_range_at(text, 2), 0..5);
//! assert_eq!(prev_char_boundary(text, 5), 4);
//! assert_eq!(next_char_boundary(text, 5), 6);
//! ```

use std::ops::Range;
use gpui::*;

#[inline]
fn floor_char_boundary(text: &str, offset: usize) -> usize {
    let mut i = offset.min(text.len());
    while i > 0 && !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Steps backward by one UTF-8 scalar from byte `offset`.
#[inline]
pub fn prev_char_boundary(text: &str, offset: usize) -> usize {
    let clamped = floor_char_boundary(text, offset);
    text[..clamped]
        .char_indices()
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

/// Steps forward by one UTF-8 scalar from byte `offset`.
#[inline]
pub fn next_char_boundary(text: &str, offset: usize) -> usize {
    let clamped = floor_char_boundary(text, offset);
    text[clamped..]
        .chars()
        .next()
        .map(|c| clamped + c.len_utf8())
        .unwrap_or(text.len())
}

/// Finds the byte range of the alphanumeric/underscore word surrounding byte `offset`.
pub fn word_range_at(text: &str, offset: usize) -> Range<usize> {
    if text.is_empty() {
        return 0..0;
    }
    let clamped = floor_char_boundary(text, offset);
    let is_word = |c: char| c.is_alphanumeric() || c == '_';

    let start = text[..clamped]
        .char_indices()
        .rev()
        .take_while(|&(_, c)| is_word(c))
        .last()
        .map(|(i, _)| i)
        .unwrap_or(clamped);

    let end = text[clamped..]
        .char_indices()
        .take_while(|&(_, c)| is_word(c))
        .last()
        .map(|(i, c)| clamped + i + c.len_utf8())
        .unwrap_or(clamped);

    if start == end && clamped < text.len() {
        clamped..next_char_boundary(text, clamped)
    } else {
        start..end
    }
}

/// Splits a slice's `TextRun` sequence into normal and selected foreground spans.
pub fn build_selection_runs(
    len: usize,
    raw_range: &Range<usize>,
    selected: &Range<usize>,
    font: Font,
    normal_color: Hsla,
    selected_color: Hsla,
) -> Vec<TextRun> {
    if len == 0 {
        return Vec::new();
    }

    let make = |run_len: usize, color: Hsla| TextRun {
        len: run_len,
        font: font.clone(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };

    if selected.is_empty() || selected.end <= raw_range.start || selected.start >= raw_range.end {
        return vec![make(len, normal_color)];
    }

    let sel_start = selected.start.saturating_sub(raw_range.start).min(len);
    let sel_end = selected
        .end
        .min(raw_range.end)
        .saturating_sub(raw_range.start)
        .clamp(sel_start, len);

    let mut runs = Vec::with_capacity(3);
    if sel_start > 0 {
        runs.push(make(sel_start, normal_color));
    }
    if sel_end > sel_start {
        runs.push(make(sel_end - sel_start, selected_color));
    }
    if sel_end < len {
        runs.push(make(len - sel_end, normal_color));
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::{build_selection_runs, next_char_boundary, prev_char_boundary, word_range_at};
    use gpui::{Font, Hsla};

    #[test]
    fn char_boundary_and_word_range_handle_mid_utf8_offsets() {
        let s = "a🦀b";
        // '🦀' spans bytes 1..5
        assert_eq!(prev_char_boundary(s, 3), 0);
        assert_eq!(next_char_boundary(s, 3), 5);
        assert_eq!(word_range_at(s, 3), 1..5);
    }

    #[test]
    fn build_selection_runs_clamps_to_len() {
        let runs = build_selection_runs(
            3,
            &(0..10),
            &(5..9),
            Font::default(),
            Hsla::black(),
            Hsla::white(),
        );
        let total: usize = runs.iter().map(|r| r.len).sum();
        assert_eq!(total, 3);
    }
}