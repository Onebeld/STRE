use std::ops::Range;
use gpui::*;

#[inline]
pub fn prev_char_boundary(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())]
        .char_indices()
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

#[inline]
pub fn next_char_boundary(text: &str, offset: usize) -> usize {
    let clamped = offset.min(text.len());
    text[clamped..]
        .chars()
        .next()
        .map(|c| clamped + c.len_utf8())
        .unwrap_or(text.len())
}

pub fn word_range_at(text: &str, offset: usize) -> Range<usize> {
    if text.is_empty() {
        return 0..0;
    }
    let clamped = offset.min(text.len());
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

    let sel_start = selected.start.saturating_sub(raw_range.start);
    let sel_end = (selected.end.min(raw_range.end) - raw_range.start).min(len);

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