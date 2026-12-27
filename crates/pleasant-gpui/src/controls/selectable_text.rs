//! Read-only selectable text control supporting word/line drag selection and native copy menu.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::selectable_text::PleasantSelectableText;
//!
//! let text = PleasantSelectableText::new("license-id", "MIT OR Apache-2.0")
//!     .copy_label("Copy text");
//! # let _ = text;
//! ```

use std::ops::Range;

use crate::native::menu::{NativeMenuItem, show_native_menu_async};
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::typography::{TextRole, TypographyExt};
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::KeystrokeExt;

use crate::utils::text::{build_selection_runs, next_char_boundary, prev_char_boundary, word_range_at};
use crate::{impl_disableable, impl_styled};
use gpui::prelude::FluentBuilder;
use gpui::*;

const CMD_COPY: usize = 1;

/// Selectable read-only text block with clipboard copy shortcut (`Ctrl/Cmd+C`) and context menu.
#[derive(IntoElement)]
pub struct PleasantSelectableText {
    id: ElementId,
    text: SharedString,
    disabled: bool,
    copy_label: SharedString,
    selection_bg: Option<Hsla>,
    selection_fg: Option<Hsla>,
    style: StyleRefinement,
}

impl PleasantSelectableText {
    /// Creates a [`PleasantSelectableText`] element displaying `text`.
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            disabled: false,
            copy_label: "Copy".into(),
            selection_bg: None,
            selection_fg: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn copy_label(mut self, label: impl Into<SharedString>) -> Self {
        self.copy_label = label.into();
        self
    }

    pub fn selection_bg(mut self, color: impl Into<Hsla>) -> Self {
        self.selection_bg = Some(color.into());
        self
    }

    pub fn selection_fg(mut self, color: impl Into<Hsla>) -> Self {
        self.selection_fg = Some(color.into());
        self
    }
}

impl_disableable!(PleasantSelectableText);
impl_styled!(PleasantSelectableText);

impl RenderOnce for PleasantSelectableText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (text_color, is_dark, selection_bg, selection_fg) = {
            let theme = cx.global::<AppTheme>();
            let accent = cx.global::<SystemAccent>();
            (
                theme.colors.text_color_1(),
                theme.is_dark,
                self.selection_bg.unwrap_or_else(|| accent.light_3.into()),
                self.selection_fg
                    .unwrap_or_else(|| accent.light_3_foreground.into()),
            )
        };

        let state = window.use_keyed_state(self.id.with_suffix("state"), cx, |_, cx| {
            SelectableTextState::new(self.text.clone(), cx)
        });

        let focus_handle = state.update(cx, |s, _| {
            if s.text != self.text {
                s.text = self.text.clone();
                s.clear_selection();
                s.is_selecting = false;
            }
            if self.disabled {
                s.clear_selection();
                s.is_selecting = false;
            }
            s.focus_handle.clone()
        });

        if (self.disabled || !focus_handle.is_focused(window))
            && !state.read(cx).selected_range.is_empty()
            && !state.read(cx).is_selecting
        {
            state.update(cx, |s, _| s.clear_selection());
        }

        let copy_label = self.copy_label;

        let mut root = div()
            .id(self.id)
            .text_role(TextRole::Body)
            .text_color(text_color)
            .when(!self.disabled, |this| {
                let down_s = state.clone();
                let up_s = state.clone();
                let up_out_s = state.clone();
                let rclick_s = state.clone();
                let key_s = state.clone();

                this.track_focus(&focus_handle)
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
                        down_s.update(cx, |s, cx| s.on_mouse_down(ev, window, cx));
                    })
                    .on_mouse_up(MouseButton::Left, move |_, _window, cx| {
                        up_s.update(cx, |s, _| s.is_selecting = false);
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_, _window, cx| {
                        up_out_s.update(cx, |s, _| s.is_selecting = false);
                    })
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .on_mouse_up(MouseButton::Right, move |ev, window, cx| {
                        cx.stop_propagation();
                        let selected = rclick_s.update(cx, |s, cx| {
                            s.focus_handle.focus(window, cx);
                            s.selected_text()
                        });

                        let items = vec![NativeMenuItem::new(CMD_COPY, copy_label.clone())
                            .shortcut("Ctrl+C")
                            .enabled(selected.is_some())];

                        show_native_menu_async(
                            window,
                            ev.position,
                            is_dark,
                            items,
                            move |cmd, cx| {
                                if cmd == CMD_COPY
                                    && let Some(text) = selected
                                {
                                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                                }
                            },
                            cx,
                        );
                    })
                    .on_key_down(move |ev, window, cx| {
                        key_s.update(cx, |s, cx| s.on_key_down(ev, window, cx));
                    })
            })
            .child(SelectableTextElement {
                state,
                selection_bg,
                selection_fg,
            });

        root.style().refine(&self.style);
        root
    }
}

struct ParagraphLayout {
    raw_range: Range<usize>,
    wrapped: WrappedLine,
    y: Pixels,
    height: Pixels,
}

struct SelectableTextState {
    focus_handle: FocusHandle,
    text: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    is_selecting: bool,
    last_bounds: Option<Bounds<Pixels>>,
    last_line_height: Pixels,
    last_paragraphs: Vec<ParagraphLayout>,
}

impl SelectableTextState {
    fn new(text: SharedString, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            text,
            selected_range: 0..0,
            selection_reversed: false,
            is_selecting: false,
            last_bounds: None,
            last_line_height: px(20.0),
            last_paragraphs: Vec::new(),
        }
    }

    fn clear_selection(&mut self) {
        self.selected_range = 0..0;
        self.selection_reversed = false;
    }

    fn selected_text(&self) -> Option<String> {
        if self.selected_range.is_empty() {
            None
        } else {
            self.text.get(self.selected_range.clone()).map(str::to_string)
        }
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let clamped = offset.min(self.text.len());
        self.selected_range = clamped..clamped;
        self.selection_reversed = false;
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let clamped = offset.min(self.text.len());
        if self.selection_reversed {
            self.selected_range.start = clamped;
        } else {
            self.selected_range.end = clamped;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        cx.notify();
    }

    fn navigate_to(&mut self, offset: usize, extend: bool, cx: &mut Context<Self>) {
        if extend {
            self.select_to(offset, cx);
        } else {
            self.move_to(offset, cx);
        }
    }

    fn paragraph_range_at(&self, offset: usize) -> Range<usize> {
        self.last_paragraphs
            .iter()
            .find(|p| offset >= p.raw_range.start && offset <= p.raw_range.end)
            .map(|p| p.raw_range.clone())
            .unwrap_or(0..self.text.len())
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), Some(last_para)) = (self.last_bounds, self.last_paragraphs.last())
        else {
            return 0;
        };

        let rel_y = position.y - bounds.top();
        if rel_y < px(0.0) {
            return 0;
        }
        if rel_y >= last_para.y + last_para.height {
            return self.text.len();
        }

        let rel_x = (position.x - bounds.left()).max(px(0.0));
        let para = self
            .last_paragraphs
            .iter()
            .find(|p| rel_y >= p.y && rel_y < p.y + p.height)
            .unwrap_or(last_para);

        let local_pos = point(rel_x, (rel_y - para.y).max(px(0.0)));
        let local_idx = match para
            .wrapped
            .closest_index_for_position(local_pos, self.last_line_height)
        {
            Ok(i) | Err(i) => i,
        };
        (para.raw_range.start + local_idx).min(para.raw_range.end)
    }

    fn position_for_offset(&self, offset: usize) -> Option<Point<Pixels>> {
        let para = self
            .last_paragraphs
            .iter()
            .find(|p| offset >= p.raw_range.start && offset <= p.raw_range.end)?;
        let pt = para
            .wrapped
            .position_for_index(offset - para.raw_range.start, self.last_line_height)?;
        Some(point(pt.x, para.y + pt.y))
    }

    fn move_vertical(&mut self, delta: isize, extend: bool, cx: &mut Context<Self>) {
        let (Some(bounds), Some(cur_pt)) =
            (self.last_bounds, self.position_for_offset(self.cursor_offset()))
        else {
            return;
        };
        let target_y = bounds.top() + cur_pt.y + self.last_line_height * (delta as f32 + 0.5);
        let next_idx = self.index_for_mouse_position(point(bounds.left() + cur_pt.x, target_y));
        self.navigate_to(next_idx, extend, cx);
    }

    fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_handle.focus(window, cx);
        let idx = self.index_for_mouse_position(ev.position);

        match ev.click_count {
            2 => {
                self.selected_range = word_range_at(&self.text, idx);
                self.selection_reversed = false;
                self.is_selecting = false;
                cx.notify();
            }
            3 => {
                self.selected_range = self.paragraph_range_at(idx);
                self.selection_reversed = false;
                self.is_selecting = false;
                cx.notify();
            }
            c if c >= 4 => {
                self.selected_range = 0..self.text.len();
                self.selection_reversed = false;
                self.is_selecting = false;
                cx.notify();
            }
            _ => {
                self.is_selecting = true;
                self.navigate_to(idx, ev.modifiers.shift, cx);
            }
        }
    }

    fn on_mouse_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.is_selecting {
            if ev.pressed_button == Some(MouseButton::Left) {
                let idx = self.index_for_mouse_position(ev.position);
                self.select_to(idx, cx);
            } else {
                self.is_selecting = false;
            }
        }
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let shift = ev.keystroke.modifiers.shift;
        let primary = ev.keystroke.is_primary();

        match (primary, key) {
            (true, "c") => {
                if let Some(text) = self.selected_text() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    cx.stop_propagation();
                }
            }
            (true, "a") => {
                self.selected_range = 0..self.text.len();
                self.selection_reversed = false;
                cx.stop_propagation();
                cx.notify();
            }
            (false, "escape") if !self.selected_range.is_empty() => {
                self.clear_selection();
                cx.stop_propagation();
                cx.notify();
            }
            (false, "left") => {
                let target = if shift || self.selected_range.is_empty() {
                    prev_char_boundary(&self.text, self.cursor_offset())
                } else {
                    self.selected_range.start
                };
                self.navigate_to(target, shift, cx);
                cx.stop_propagation();
            }
            (false, "right") => {
                let target = if shift || self.selected_range.is_empty() {
                    next_char_boundary(&self.text, self.cursor_offset())
                } else {
                    self.selected_range.end
                };
                self.navigate_to(target, shift, cx);
                cx.stop_propagation();
            }
            (false, "up") => {
                self.move_vertical(-1, shift, cx);
                cx.stop_propagation();
            }
            (false, "down") => {
                self.move_vertical(1, shift, cx);
                cx.stop_propagation();
            }
            (_, "home") => {
                let target = if primary {
                    0
                } else {
                    self.paragraph_range_at(self.cursor_offset()).start
                };
                self.navigate_to(target, shift, cx);
                cx.stop_propagation();
            }
            (_, "end") => {
                let target = if primary {
                    self.text.len()
                } else {
                    self.paragraph_range_at(self.cursor_offset()).end
                };
                self.navigate_to(target, shift, cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }
}

struct SelectableTextElement {
    state: Entity<SelectableTextState>,
    selection_bg: Hsla,
    selection_fg: Hsla,
}

struct SelectablePrepaintState {
    paragraphs: Vec<ParagraphLayout>,
    line_height: Pixels,
    selection_rects: Vec<Bounds<Pixels>>,
}

impl Element for SelectableTextElement {
    type RequestLayoutState = ();
    type PrepaintState = SelectablePrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, ()) {
        let state = self.state.clone();
        let layout_id = window.request_measured_layout(
            Style::default(),
            move |known_dimensions, available_space, window, cx| {
                let wrap_width = known_dimensions.width.or(match available_space.width {
                    AvailableSpace::Definite(w) => Some(w),
                    _ => None,
                });

                let text_style = window.text_style();
                let font_size = text_style.font_size.to_pixels(window.rem_size());
                let line_height = window.line_height();
                let font = text_style.font();
                let text = state.read(cx).text.clone();

                let mut total_height = px(0.0);
                let mut max_width = px(0.0);

                for segment in text.split('\n') {
                    if segment.is_empty() {
                        total_height += line_height;
                        continue;
                    }
                    let run = TextRun {
                        len: segment.len(),
                        font: font.clone(),
                        color: text_style.color,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    if let Ok(lines) = window.text_system().shape_text(
                        segment.to_string().into(),
                        font_size,
                        &[run],
                        wrap_width,
                        None,
                    ) {
                        for line in lines {
                            let sz = line.size(line_height);
                            max_width = max_width.max(sz.width);
                            total_height += sz.height;
                        }
                    } else {
                        total_height += line_height;
                    }
                }

                Size {
                    width: known_dimensions.width.unwrap_or(max_width),
                    height: known_dimensions
                        .height
                        .unwrap_or_else(|| total_height.max(line_height)),
                }
            },
        );

        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> SelectablePrepaintState {
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let line_height = window.line_height();
        let font = text_style.font();
        let normal_color = text_style.color;

        let (text, selected) = {
            let s = self.state.read(cx);
            (s.text.clone(), s.selected_range.clone())
        };

        let wrap_width = Some(bounds.size.width.max(px(1.0)));
        let mut paragraphs = Vec::new();
        let mut selection_rects = Vec::new();
        let mut byte_pos = 0usize;
        let mut y_cursor = px(0.0);

        for segment in text.split('\n') {
            let raw_range = byte_pos..(byte_pos + segment.len());
            let runs = build_selection_runs(
                segment.len(),
                &raw_range,
                &selected,
                font.clone(),
                normal_color,
                self.selection_fg,
            );

            let wrapped = window
                .text_system()
                .shape_text(
                    segment.to_string().into(),
                    font_size,
                    &runs,
                    wrap_width,
                    None,
                )
                .ok()
                .and_then(|mut v| v.pop())
                .unwrap_or_default();

            let para_h = wrapped.size(line_height).height.max(line_height);

            if !selected.is_empty()
                && selected.end > raw_range.start
                && selected.start < raw_range.end
            {
                let local_start = selected.start.saturating_sub(raw_range.start);
                let local_end = selected.end.min(raw_range.end) - raw_range.start;
                collect_selection_rects(
                    &wrapped,
                    SelectionSpanGeom {
                        local_start,
                        local_end,
                        origin: point(bounds.left(), bounds.top() + y_cursor),
                        max_width: bounds.size.width,
                        line_height,
                    },
                    &mut selection_rects,
                );
            }

            paragraphs.push(ParagraphLayout {
                raw_range,
                wrapped,
                y: y_cursor,
                height: para_h,
            });

            y_cursor += para_h;
            byte_pos += segment.len() + 1;
        }

        self.state.update(cx, |s, _| {
            s.last_bounds = Some(bounds);
            s.last_line_height = line_height;
        });

        SelectablePrepaintState {
            paragraphs,
            line_height,
            selection_rects,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut SelectablePrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        for rect in &prepaint.selection_rects {
            window.paint_quad(fill(*rect, self.selection_bg));
        }

        for para in &prepaint.paragraphs {
            let origin = point(bounds.left(), bounds.top() + para.y);
            let _ = para.wrapped.paint(
                origin,
                prepaint.line_height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }

        if self.state.read(cx).is_selecting {
            let move_state = self.state.clone();
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && move_state.read(cx).is_selecting {
                    move_state.update(cx, |s, cx| s.on_mouse_move(ev, cx));
                }
            });

            let up_state = self.state.clone();
            window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble
                    && ev.button == MouseButton::Left
                    && up_state.read(cx).is_selecting
                {
                    up_state.update(cx, |s, _| s.is_selecting = false);
                }
            });
        }

        let paragraphs = std::mem::take(&mut prepaint.paragraphs);
        self.state.update(cx, |s, _| s.last_paragraphs = paragraphs);
    }
}

struct SelectionSpanGeom {
    local_start: usize,
    local_end: usize,
    origin: Point<Pixels>,
    max_width: Pixels,
    line_height: Pixels,
}

fn collect_selection_rects(
    wrapped: &WrappedLine,
    span: SelectionSpanGeom,
    out: &mut Vec<Bounds<Pixels>>,
) {
    let SelectionSpanGeom {
        local_start,
        local_end,
        origin,
        max_width,
        line_height,
    } = span;
    let (origin_x, origin_y) = (origin.x, origin.y);
    let (Some(start_pt), Some(end_pt)) = (
        wrapped.position_for_index(local_start, line_height),
        wrapped.position_for_index(local_end, line_height),
    ) else {
        return;
    };

    if (start_pt.y - end_pt.y).abs() < px(0.5) {
        out.push(Bounds::from_corners(
            point(origin_x + start_pt.x, origin_y + start_pt.y),
            point(origin_x + end_pt.x, origin_y + start_pt.y + line_height),
        ));
    } else {
        out.push(Bounds::from_corners(
            point(origin_x + start_pt.x, origin_y + start_pt.y),
            point(origin_x + max_width, origin_y + start_pt.y + line_height),
        ));
        let mut row_y = start_pt.y + line_height;
        while row_y + px(0.5) < end_pt.y {
            out.push(Bounds::from_corners(
                point(origin_x, origin_y + row_y),
                point(origin_x + max_width, origin_y + row_y + line_height),
            ));
            row_y += line_height;
        }
        if end_pt.x > px(0.0) {
            out.push(Bounds::from_corners(
                point(origin_x, origin_y + end_pt.y),
                point(origin_x + end_pt.x, origin_y + end_pt.y + line_height),
            ));
        }
    }
}
