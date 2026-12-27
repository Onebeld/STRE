//! Adaptive Fluent scroll bars, virtual list scroll handle, and scrollable handle abstraction.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::scroll_bar::PleasantScrollBar;
//!
//! let handle = ScrollHandle::new();
//! let scrollbar = PleasantScrollBar::vertical("v-bar", handle)
//!     .allow_auto_hide(true);
//! # let _ = scrollbar;
//! ```

use std::cell::RefCell;
use std::f32::consts::PI;
use std::rc::Rc;

use gpui_base::input::{EditorScrollbarContext, EditorScrollbarRenderer, TextareaState};
use gpui_base::{Disableable, ScrollbarAxis, ScrollbarHandle as BaseScrollbarHandle};

use gpui::*;
use gpui::prelude::FluentBuilder;
use crate::constants::{DISABLED_OPACITY, NORMAL_TRANSITION};
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::icons::PleasantIcon;
use crate::{impl_disableable, impl_styled};
use crate::state_layer::ControlState;
use crate::theme::AppTheme;
use crate::utils::bounds::bounds_approx_eq;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::register_window_drag;
use crate::utils::layout::{center, overlay_fill};
use crate::utils::rem_scale::{spx, window_rem_scale};
use crate::utils::transition::{use_bool_transition, PleasantEasing};

pub(crate) const BAR_THICKNESS: f32 = 12.0;
const LINE_BUTTON_SIZE: f32 = 14.0;
const THUMB_MAX_THICKNESS: f32 = 6.0;
const THUMB_COLLAPSED_SCALE: f32 = 0.35;
const MIN_THUMB_LENGTH: f32 = 30.0;
const DEFAULT_LINE_STEP: f32 = 120.0;
const SCROLL_EPSILON: f32 = 2.0;
const OFFSET_EPSILON: f64 = 0.01;
const BOUNDS_EPSILON: f32 = 0.5;

/// Abstraction over GPUI and virtual scroll containers driven by [`PleasantScrollBar`].
pub trait ScrollableHandle: Clone + 'static {
    fn offset_f64(&self) -> (f64, f64);
    fn set_offset_f64(&self, x: f64, y: f64);
    fn max_offset_f64(&self) -> (f64, f64);
    fn viewport_size_f64(&self) -> (f64, f64);

    fn set_offset_internal_f64(&self, x: f64, y: f64) {
        self.set_offset_f64(x, y);
    }

    fn external_revision(&self) -> u64 {
        0
    }
}

impl ScrollableHandle for ScrollHandle {
    fn offset_f64(&self) -> (f64, f64) {
        let o = ScrollHandle::offset(self);
        (f32::from(o.x) as f64, f32::from(o.y) as f64)
    }

    fn set_offset_f64(&self, x: f64, y: f64) {
        ScrollHandle::set_offset(self, point(px(x as f32), px(y as f32)));
    }

    fn max_offset_f64(&self) -> (f64, f64) {
        let m = ScrollHandle::max_offset(self);
        (f32::from(m.x) as f64, f32::from(m.y) as f64)
    }

    fn viewport_size_f64(&self) -> (f64, f64) {
        let s = ScrollHandle::bounds(self).size;
        (f32::from(s.width) as f64, f32::from(s.height) as f64)
    }
}

impl ScrollableHandle for EditorScrollbarContext {
    fn offset_f64(&self) -> (f64, f64) {
        let o = BaseScrollbarHandle::offset(self);
        (f32::from(o.x) as f64, f32::from(o.y) as f64)
    }

    fn set_offset_f64(&self, x: f64, y: f64) {
        BaseScrollbarHandle::set_offset(self, point(px(x as f32), px(y as f32)));
    }

    fn max_offset_f64(&self) -> (f64, f64) {
        let vp = BaseScrollbarHandle::viewport_bounds(self).size;
        let content = BaseScrollbarHandle::content_size(self);
        let max_x = (f32::from(content.width) - f32::from(vp.width)).max(0.0) as f64;
        let max_y_f32 = (f32::from(content.height) - f32::from(vp.height)).max(0.0) as f64;

        let max_y = if self.content_height_f64() > 1_000_000.0 {
            let padding_y = (f32::from(vp.height) - f32::from(self.scroll_viewport_size().height)).max(0.0) as f64;
            (self.content_height_f64() - (f32::from(vp.height) as f64 - padding_y)).max(0.0)
        } else {
            max_y_f32
        };

        (max_x, max_y)
    }

    fn viewport_size_f64(&self) -> (f64, f64) {
        let vp = BaseScrollbarHandle::viewport_bounds(self).size;
        (f32::from(vp.width) as f64, f32::from(vp.height) as f64)
    }
}

/// Alignment used when scrolling an item index into view via [`VirtualScrollHandle`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum VirtualScrollAlign {
    #[default]
    Start,
    Center,
    End,
    Nearest,
}

#[derive(Default)]
struct VirtualScrollInner {
    scroll_y: f64,
    max_scroll_y: f64,
    viewport_height: f64,
    viewport_width: f64,
    item_height: f64,
    external_revision: u64,
}

/// Scroll offset and item metrics handle shared between [`PleasantListBox`](crate::controls::list_box::PleasantListBox)
/// and external callers.
#[derive(Clone, Default)]
pub struct VirtualScrollHandle(Rc<RefCell<VirtualScrollInner>>);

impl VirtualScrollHandle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn scroll_y(&self) -> f64 {
        self.0.borrow().scroll_y
    }

    pub fn max_scroll_y(&self) -> f64 {
        self.0.borrow().max_scroll_y
    }

    pub fn set_scroll_y(&self, y: f64) {
        let mut inner = self.0.borrow_mut();
        let clamped = y.clamp(0.0, inner.max_scroll_y);
        if (clamped - inner.scroll_y).abs() > 1e-4 {
            inner.scroll_y = clamped;
            inner.external_revision = inner.external_revision.wrapping_add(1);
        }
    }

    pub(crate) fn set_scroll_y_internal(&self, y: f64) {
        let mut inner = self.0.borrow_mut();
        inner.scroll_y = y.clamp(0.0, inner.max_scroll_y);
    }

    pub(crate) fn external_revision(&self) -> u64 {
        self.0.borrow().external_revision
    }

    pub fn update_metrics(&self, viewport: Size<Pixels>, item_count: usize, item_height: f64) {
        let mut inner = self.0.borrow_mut();
        inner.viewport_width = f32::from(viewport.width) as f64;
        inner.viewport_height = f32::from(viewport.height) as f64;
        inner.item_height = item_height.max(1.0);

        let total_height = item_count as f64 * inner.item_height;
        inner.max_scroll_y = (total_height - inner.viewport_height).max(0.0);
        inner.scroll_y = inner.scroll_y.clamp(0.0, inner.max_scroll_y);
    }

    pub fn scroll_to_item(&self, index: usize, align: VirtualScrollAlign) {
        let mut inner = self.0.borrow_mut();
        let item_h = inner.item_height.max(1.0);
        let item_top = index as f64 * item_h;
        let item_bottom = item_top + item_h;
        let vp_h = inner.viewport_height;

        let target = match align {
            VirtualScrollAlign::Start => item_top,
            VirtualScrollAlign::Center => item_top - (vp_h - item_h) * 0.5,
            VirtualScrollAlign::End => item_bottom - vp_h,
            VirtualScrollAlign::Nearest => {
                if item_top < inner.scroll_y {
                    item_top
                } else if item_bottom > inner.scroll_y + vp_h {
                    item_bottom - vp_h
                } else {
                    inner.scroll_y
                }
            }
        };

        let clamped = target.clamp(0.0, inner.max_scroll_y);
        if (clamped - inner.scroll_y).abs() > 1e-4 {
            inner.scroll_y = clamped;
            inner.external_revision = inner.external_revision.wrapping_add(1);
        }
    }
}

impl ScrollableHandle for VirtualScrollHandle {
    fn offset_f64(&self) -> (f64, f64) {
        (0.0, -self.0.borrow().scroll_y)
    }

    fn set_offset_f64(&self, _x: f64, y: f64) {
        self.set_scroll_y(-y);
    }

    fn max_offset_f64(&self) -> (f64, f64) {
        (0.0, self.0.borrow().max_scroll_y)
    }

    fn viewport_size_f64(&self) -> (f64, f64) {
        let inner = self.0.borrow();
        (inner.viewport_width, inner.viewport_height)
    }

    fn set_offset_internal_f64(&self, _x: f64, y: f64) {
        self.set_scroll_y_internal(-y);
    }

    fn external_revision(&self) -> u64 {
        VirtualScrollHandle::external_revision(self)
    }
}

/// Axis along which [`PleasantScrollBar`] renders its thumb and line buttons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScrollBarOrientation {
    #[default]
    Vertical,
    Horizontal,
}

#[derive(Clone)]
struct ScrollBarIds {
    expand: ElementId,
    line_back: ElementId,
    line_back_ripple: ElementId,
    line_forward: ElementId,
    line_forward_ripple: ElementId,
    thumb: ElementId,
    track: ElementId,
}

struct ScrollBarState {
    ids: ScrollBarIds,
    is_hovered: bool,
    is_thumb_hovered: bool,
    is_dragging: bool,
    drag_start_pos: Pixels,
    drag_start_offset: f64,
    track_bounds: Option<Bounds<Pixels>>,
}

impl ScrollBarState {
    fn new(root_id: &ElementId) -> Self {
        let line_back = root_id.with_suffix("line-back");
        let line_forward = root_id.with_suffix("line-forward");
        Self {
            ids: ScrollBarIds {
                expand: root_id.with_suffix("sb-expand"),
                line_back_ripple: line_back.with_suffix("ripple"),
                line_back,
                line_forward_ripple: line_forward.with_suffix("ripple"),
                line_forward,
                thumb: root_id.with_suffix("thumb"),
                track: root_id.with_suffix("track"),
            },
            is_hovered: false,
            is_thumb_hovered: false,
            is_dragging: false,
            drag_start_pos: px(0.0),
            drag_start_offset: 0.0,
            track_bounds: None,
        }
    }
}

/// Interactive overlay scroll bar with auto-expanding thumb and repeating step arrows.
#[derive(IntoElement)]
pub struct PleasantScrollBar<H: ScrollableHandle = ScrollHandle> {
    id: ElementId,
    handle: H,
    orientation: ScrollBarOrientation,
    allow_auto_hide: bool,
    line_step: AbsoluteLength,
    disabled: bool,
    style: StyleRefinement,
}

impl<H: ScrollableHandle> PleasantScrollBar<H> {
    /// Creates a [`PleasantScrollBar`] attached to `handle` (vertical by default).
    pub fn new(id: impl Into<ElementId>, handle: H) -> Self {
        Self {
            id: id.into(),
            handle,
            orientation: ScrollBarOrientation::Vertical,
            allow_auto_hide: true,
            line_step: spx(DEFAULT_LINE_STEP).into(),
            disabled: false,
            style: StyleRefinement::default(),
        }
    }

    pub fn vertical(id: impl Into<ElementId>, handle: H) -> Self {
        Self::new(id, handle).orientation(ScrollBarOrientation::Vertical)
    }

    pub fn horizontal(id: impl Into<ElementId>, handle: H) -> Self {
        Self::new(id, handle).orientation(ScrollBarOrientation::Horizontal)
    }

    pub fn orientation(mut self, orientation: ScrollBarOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    pub fn allow_auto_hide(mut self, allow: bool) -> Self {
        self.allow_auto_hide = allow;
        self
    }

    pub fn line_step(mut self, step: impl Into<AbsoluteLength>) -> Self {
        self.line_step = step.into();
        self
    }
}

impl_disableable!(PleasantScrollBar<H: ScrollableHandle>);
impl_styled!(PleasantScrollBar<H: ScrollableHandle>);

impl<H: ScrollableHandle> RenderOnce for PleasantScrollBar<H> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_vertical = self.orientation == ScrollBarOrientation::Vertical;
        let (max_x, max_y) = self.handle.max_offset_f64();
        let (vp_w, vp_h) = self.handle.viewport_size_f64();
        let (off_x, off_y) = self.handle.offset_f64();

        let (max_scroll, viewport_len, current_scroll) = if is_vertical {
            (max_y, vp_h, (-off_y).max(0.0))
        } else {
            (max_x, vp_w, (-off_x).max(0.0))
        };

        if max_scroll <= SCROLL_EPSILON as f64 || viewport_len <= 0.5 {
            return Empty.into_any_element();
        }

        let theme = cx.global::<AppTheme>();
        let transparent = Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
        let track_bg: Hsla = theme.colors.control_color().into();
        let line_btn_hover: Hsla = theme
            .colors
            .apply_state(transparent, ControlState::Hover)
            .into();
        let line_btn_ripple: Hsla = theme
            .colors
            .state_overlay(transparent, ControlState::Pressed)
            .into();

        let dark_base: Hsla = theme.colors.text_color_2().into();
        let thumb_normal = dark_base.opacity(0.45);
        let thumb_hover = dark_base.opacity(0.65);
        let thumb_pressed = dark_base.opacity(0.85);

        let root_id = self.id;
        let state = window.use_keyed_state(root_id.with_suffix("sb-state"), cx, |_, _| {
            ScrollBarState::new(&root_id)
        });

        if self.disabled {
            let needs_reset = {
                let s = state.read(cx);
                s.is_dragging || s.is_hovered || s.is_thumb_hovered
            };
            if needs_reset {
                state.update(cx, |s, _| {
                    s.is_dragging = false;
                    s.is_hovered = false;
                    s.is_thumb_hovered = false;
                });
            }
        }

        let (is_hovered, is_thumb_hovered, is_dragging, track_bounds, ids) = {
            let s = state.read(cx);
            (
                !self.disabled && s.is_hovered,
                !self.disabled && s.is_thumb_hovered,
                !self.disabled && s.is_dragging,
                s.track_bounds,
                s.ids.clone(),
            )
        };

        let is_expanded = !self.allow_auto_hide || is_hovered || is_dragging;
        let expand_progress = use_bool_transition(
            ids.expand,
            is_expanded,
            (NORMAL_TRANSITION, PleasantEasing::EaseInOut),
            window,
            cx,
        );

        let thumb_color = if is_dragging {
            thumb_pressed
        } else if is_thumb_hovered {
            thumb_hover
        } else {
            thumb_normal
        };

        let metrics = compute_scrollbar_metrics(
            is_vertical,
            max_scroll,
            viewport_len,
            current_scroll,
            track_bounds,
            expand_progress,
            self.line_step,
            window,
        );

        let scroll_by = {
            let handle = self.handle.clone();
            move |delta: f64| -> bool {
                let (cur_x, cur_y) = handle.offset_f64();
                let (max_x, max_y) = handle.max_offset_f64();
                if is_vertical {
                    let next_y = (cur_y + delta).clamp(-max_y, 0.0);
                    if (next_y - cur_y).abs() < OFFSET_EPSILON {
                        return false;
                    }
                    handle.set_offset_f64(cur_x, next_y);
                } else {
                    let next_x = (cur_x + delta).clamp(-max_x, 0.0);
                    if (next_x - cur_x).abs() < OFFSET_EPSILON {
                        return false;
                    }
                    handle.set_offset_f64(next_x, cur_y);
                }
                true
            }
        };

        let step_back = scroll_by.clone();
        let step_forward = scroll_by.clone();
        let back_state = state.clone();
        let forward_state = state.clone();
        let (back_angle, forward_angle) = if is_vertical {
            (PI, 0.0)
        } else {
            (PI * 0.5, -PI * 0.5)
        };

        let back_button = render_line_button(
            LineButtonConfig {
                id: ids.line_back,
                ripple_id: ids.line_back_ripple,
                is_vertical,
                angle_rad: back_angle,
                opacity: expand_progress,
                disabled: self.disabled,
                icon_color: thumb_normal,
                hover_bg: line_btn_hover,
                ripple_color: line_btn_ripple,
            },
            move |cx| {
                if step_back(metrics.line_step) {
                    back_state.update(cx, |_, cx| cx.notify());
                }
            },
            window,
            cx,
        );

        let forward_button = render_line_button(
            LineButtonConfig {
                id: ids.line_forward,
                ripple_id: ids.line_forward_ripple,
                is_vertical,
                angle_rad: forward_angle,
                opacity: expand_progress,
                disabled: self.disabled,
                icon_color: thumb_normal,
                hover_bg: line_btn_hover,
                ripple_color: line_btn_ripple,
            },
            move |cx| {
                if step_forward(-metrics.line_step) {
                    forward_state.update(cx, |_, cx| cx.notify());
                }
            },
            window,
            cx,
        );

        let track_overlay = render_track_drag_canvas(
            state.clone(),
            self.handle,
            is_vertical,
            metrics.movable_track,
            self.disabled,
        );

        let thumb = render_thumb(
            ids.thumb,
            state.clone(),
            is_vertical,
            self.disabled,
            thumb_color,
            &metrics,
        );

        let track = render_track(
            ids.track,
            state.clone(),
            is_vertical,
            self.disabled,
            &metrics,
            scroll_by,
            track_overlay,
            thumb,
        );

        let root_hover_state = state;
        let mut root = div()
            .id(root_id)
            .relative()
            .flex()
            .map(|this| {
                if is_vertical {
                    this.flex_col().w(spx(BAR_THICKNESS)).h_full()
                } else {
                    this.flex_row().h(spx(BAR_THICKNESS)).w_full()
                }
            })
            .map(|this| {
                if self.disabled {
                    this.opacity(DISABLED_OPACITY)
                } else {
                    this.on_hover(move |&hovered, _window, cx| {
                        root_hover_state.update(cx, |s, cx| {
                            if s.is_hovered != hovered {
                                s.is_hovered = hovered;
                                cx.notify();
                            }
                        });
                    })
                }
            })
            .when(expand_progress > 0.01, |this| {
                this.child(
                    overlay_fill()
                        .rounded(spx(6.0))
                        .bg(track_bg)
                        .opacity(expand_progress),
                )
            })
            .child(back_button)
            .child(track)
            .child(forward_button);

        root.style().refine(&self.style);
        root.into_any_element()
    }
}

struct ScrollBarMetrics {
    viewport_len: f64,
    thumb_len: f64,
    movable_track: f64,
    thumb_pos: f64,
    thumb_thickness: f32,
    current_scroll: f64,
    line_step: f64,
}

#[allow(clippy::too_many_arguments)]
fn compute_scrollbar_metrics(
    is_vertical: bool,
    max_scroll: f64,
    viewport_len: f64,
    current_scroll: f64,
    track_bounds: Option<Bounds<Pixels>>,
    expand_progress: f32,
    line_step: AbsoluteLength,
    window: &Window,
) -> ScrollBarMetrics {
    let rem_scale = window_rem_scale(window) as f64;
    let min_thumb = (MIN_THUMB_LENGTH as f64) * rem_scale;
    let track_len = track_bounds
        .map(|b| {
            if is_vertical {
                f32::from(b.size.height) as f64
            } else {
                f32::from(b.size.width) as f64
            }
        })
        .unwrap_or((viewport_len - (LINE_BUTTON_SIZE as f64) * rem_scale * 2.0).max(min_thumb));

    let content_len = viewport_len + max_scroll;
    let thumb_len =
        ((viewport_len / content_len) * track_len).clamp(min_thumb.min(track_len), track_len);
    let movable_track = (track_len - thumb_len).max(1.0);
    let scroll_ratio = (current_scroll / max_scroll).clamp(0.0, 1.0);
    let thumb_pos = scroll_ratio * movable_track;
    let thumb_scale = THUMB_COLLAPSED_SCALE + (1.0 - THUMB_COLLAPSED_SCALE) * expand_progress;

    ScrollBarMetrics {
        viewport_len,
        thumb_len,
        movable_track,
        thumb_pos,
        thumb_thickness: THUMB_MAX_THICKNESS * thumb_scale,
        current_scroll,
        line_step: f32::from(line_step.to_pixels(window.rem_size())) as f64,
    }
}

fn render_track_drag_canvas<H: ScrollableHandle>(
    state: Entity<ScrollBarState>,
    handle: H,
    is_vertical: bool,
    movable_track: f64,
    disabled: bool,
) -> AnyElement {
    let track_state = state.clone();
    let drag_state = state;
    canvas(
        move |bounds, _window, cx| {
            let changed = track_state
                .read(cx)
                .track_bounds
                .map(|prev| !bounds_approx_eq(prev, bounds, BOUNDS_EPSILON))
                .unwrap_or(true);
            if changed {
                track_state.update(cx, |s, cx| {
                    s.track_bounds = Some(bounds);
                    cx.notify();
                });
            }
        },
        move |_bounds, _, window, cx| {
            if disabled || !drag_state.read(cx).is_dragging {
                return;
            }

            let move_state = drag_state.clone();
            let move_handle = handle.clone();
            let end_state = drag_state.clone();
            register_window_drag(
                move |cx| drag_state.read(cx).is_dragging,
                move |event, _window, cx| {
                    let (start_pos, start_offset) = {
                        let s = move_state.read(cx);
                        (s.drag_start_pos, s.drag_start_offset)
                    };

                    let cursor = if is_vertical {
                        event.position.y
                    } else {
                        event.position.x
                    };
                    let delta_px = f32::from(cursor - start_pos) as f64;
                    let (max_x, max_y) = move_handle.max_offset_f64();
                    let cur_max = if is_vertical { max_y } else { max_x };
                    let next_scroll = (start_offset + (delta_px / movable_track) * cur_max)
                        .clamp(0.0, cur_max);

                    let (cur_x, cur_y) = move_handle.offset_f64();
                    let changed = if is_vertical {
                        let target_y = -next_scroll;
                        let diff = (target_y - cur_y).abs() >= OFFSET_EPSILON;
                        if diff {
                            move_handle.set_offset_f64(cur_x, target_y);
                        }
                        diff
                    } else {
                        let target_x = -next_scroll;
                        let diff = (target_x - cur_x).abs() >= OFFSET_EPSILON;
                        if diff {
                            move_handle.set_offset_f64(target_x, cur_y);
                        }
                        diff
                    };

                    if changed {
                        move_state.update(cx, |_, cx| cx.notify());
                    }
                },
                move |_, _window, cx| {
                    end_state.update(cx, |s, cx| {
                        if s.is_dragging {
                            s.is_dragging = false;
                            cx.notify();
                        }
                    });
                },
                window,
            );
        },
    )
    .absolute()
    .inset_0()
    .size_full()
    .into_any_element()
}

fn render_thumb(
    thumb_id: ElementId,
    state: Entity<ScrollBarState>,
    is_vertical: bool,
    disabled: bool,
    thumb_color: Hsla,
    metrics: &ScrollBarMetrics,
) -> Stateful<Div> {
    let thumb_hover_state = state.clone();
    let thumb_down_state = state.clone();
    let thumb_up_state = state;
    let current_scroll = metrics.current_scroll;
    let inset = (BAR_THICKNESS - THUMB_MAX_THICKNESS) * 0.5;

    div()
        .id(thumb_id)
        .absolute()
        .rounded(spx(4.0))
        .bg(thumb_color)
        .map(|this| {
            if is_vertical {
                this.top(px(metrics.thumb_pos as f32))
                    .right(spx(inset))
                    .w(spx(metrics.thumb_thickness))
                    .h(px(metrics.thumb_len as f32))
            } else {
                this.left(px(metrics.thumb_pos as f32))
                    .bottom(spx(inset))
                    .h(spx(metrics.thumb_thickness))
                    .w(px(metrics.thumb_len as f32))
            }
        })
        .when(!disabled, |this| {
            this.cursor_pointer()
                .on_hover(move |&hovered, _window, cx| {
                    thumb_hover_state.update(cx, |s, cx| {
                        if s.is_thumb_hovered != hovered {
                            s.is_thumb_hovered = hovered;
                            cx.notify();
                        }
                    });
                })
                .on_mouse_down(MouseButton::Left, move |event, _window, cx| {
                    cx.stop_propagation();
                    let pos = if is_vertical {
                        event.position.y
                    } else {
                        event.position.x
                    };
                    thumb_down_state.update(cx, |s, cx| {
                        s.is_dragging = true;
                        s.drag_start_pos = pos;
                        s.drag_start_offset = current_scroll;
                        cx.notify();
                    });
                })
                .on_mouse_up(MouseButton::Left, move |_event, _window, cx| {
                    thumb_up_state.update(cx, |s, cx| {
                        if s.is_dragging {
                            s.is_dragging = false;
                            cx.notify();
                        }
                    });
                })
        })
}

#[allow(clippy::too_many_arguments)]
fn render_track(
    track_id: ElementId,
    state: Entity<ScrollBarState>,
    is_vertical: bool,
    disabled: bool,
    metrics: &ScrollBarMetrics,
    page_scroll: impl Fn(f64) -> bool + 'static,
    track_overlay: AnyElement,
    thumb: Stateful<Div>,
) -> Stateful<Div> {
    let thumb_pos = metrics.thumb_pos;
    let thumb_len = metrics.thumb_len;
    let viewport_len = metrics.viewport_len;

    div()
        .id(track_id)
        .relative()
        .flex_1()
        .map(|this| if is_vertical { this.w_full() } else { this.h_full() })
        .when(!disabled, |this| {
            this.on_mouse_down(MouseButton::Left, move |event, _window, cx| {
                cx.stop_propagation();
                let Some(bounds) = state.read(cx).track_bounds else {
                    return;
                };
                let click_rel = if is_vertical {
                    f32::from(event.position.y - bounds.top()) as f64
                } else {
                    f32::from(event.position.x - bounds.left()) as f64
                };
                let changed = if click_rel < thumb_pos {
                    page_scroll(viewport_len)
                } else if click_rel > thumb_pos + thumb_len {
                    page_scroll(-viewport_len)
                } else {
                    false
                };
                if changed {
                    state.update(cx, |_, cx| cx.notify());
                }
            })
        })
        .child(track_overlay)
        .child(thumb)
}

fn scrollbar_overlay<H: ScrollableHandle>(
    id: ElementId,
    handle: H,
    orientation: ScrollBarOrientation,
    inset_end: bool,
    allow_auto_hide: bool,
    line_step: Option<AbsoluteLength>,
    disabled: bool,
) -> Div {
    let mut sb = PleasantScrollBar::new(id, handle)
        .orientation(orientation)
        .allow_auto_hide(allow_auto_hide)
        .disabled(disabled);
    if let Some(step) = line_step {
        sb = sb.line_step(step);
    }

    let container = div().absolute();
    match orientation {
        ScrollBarOrientation::Vertical => container
            .top_0()
            .right_0()
            .when(inset_end, |d| d.bottom(spx(BAR_THICKNESS)))
            .when(!inset_end, |d| d.bottom_0()),
        ScrollBarOrientation::Horizontal => container
            .left_0()
            .bottom_0()
            .when(inset_end, |d| d.right(spx(BAR_THICKNESS)))
            .when(!inset_end, |d| d.right_0()),
    }
    .child(sb)
}

pub(crate) fn vertical_scrollbar_overlay<H: ScrollableHandle>(
    id: ElementId,
    handle: H,
    inset_bottom: bool,
    allow_auto_hide: bool,
    line_step: Option<AbsoluteLength>,
    disabled: bool,
) -> Div {
    scrollbar_overlay(
        id,
        handle,
        ScrollBarOrientation::Vertical,
        inset_bottom,
        allow_auto_hide,
        line_step,
        disabled,
    )
}

pub(crate) fn horizontal_scrollbar_overlay<H: ScrollableHandle>(
    id: ElementId,
    handle: H,
    inset_right: bool,
    allow_auto_hide: bool,
    line_step: Option<AbsoluteLength>,
    disabled: bool,
) -> Div {
    scrollbar_overlay(
        id,
        handle,
        ScrollBarOrientation::Horizontal,
        inset_right,
        allow_auto_hide,
        line_step,
        disabled,
    )
}

pub fn pleasant_textarea_scrollbar(
    id: impl Into<ElementId>,
    textarea: Entity<TextareaState>,
    ctx_slot: Rc<RefCell<Option<EditorScrollbarContext>>>,
    allow_auto_hide: bool,
) -> EditorScrollbarRenderer {
    pleasant_multiline_scrollbar(id, textarea, ctx_slot, allow_auto_hide)
}

pub fn pleasant_multiline_scrollbar<M: gpui_base::input::MultiLineMode>(
    id: impl Into<ElementId>,
    state: Entity<gpui_base::input::InputBaseState<M>>,
    ctx_slot: Rc<RefCell<Option<EditorScrollbarContext>>>,
    allow_auto_hide: bool,
) -> EditorScrollbarRenderer {
    let base_id = id.into();

    Rc::new(move |ctx: EditorScrollbarContext, _window, cx| {
        *ctx_slot.borrow_mut() = Some(ctx.clone());

        let (max_x, max_y) = ctx.max_offset_f64();
        let axis = ctx.axis();

        let show_vertical = matches!(axis, ScrollbarAxis::Vertical | ScrollbarAxis::Both)
            && max_y > SCROLL_EPSILON as f64
            && multiline_text_overflows_y(&state, &ctx, cx);
        let show_horizontal = matches!(axis, ScrollbarAxis::Horizontal | ScrollbarAxis::Both)
            && max_x > SCROLL_EPSILON as f64;

        if !show_vertical && !show_horizontal {
            return Empty.into_any_element();
        }

        overlay_fill()
            .when(show_vertical, |this| {
                this.child(vertical_scrollbar_overlay(
                    base_id.with_suffix("v-bar"),
                    ctx.clone(),
                    show_horizontal,
                    allow_auto_hide,
                    None,
                    false,
                ))
            })
            .when(show_horizontal, |this| {
                this.child(horizontal_scrollbar_overlay(
                    base_id.with_suffix("h-bar"),
                    ctx,
                    show_vertical,
                    allow_auto_hide,
                    None,
                    false,
                ))
            })
            .into_any_element()
    })
}

struct LineButtonConfig {
    id: ElementId,
    ripple_id: ElementId,
    is_vertical: bool,
    angle_rad: f32,
    opacity: f32,
    disabled: bool,
    icon_color: Hsla,
    hover_bg: Hsla,
    ripple_color: Hsla,
}

fn render_line_button(
    config: LineButtonConfig,
    on_press: impl Fn(&mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let LineButtonConfig {
        id,
        ripple_id,
        is_vertical,
        angle_rad,
        opacity,
        disabled,
        icon_color,
        hover_bg,
        ripple_color,
    } = config;
    let mut btn = center()
        .id(id)
        .rounded(spx(99.0))
        .map(|this| {
            if is_vertical {
                this.w(spx(BAR_THICKNESS)).h(spx(LINE_BUTTON_SIZE))
            } else {
                this.w(spx(LINE_BUTTON_SIZE)).h(spx(BAR_THICKNESS))
            }
        })
        .when(opacity > 0.01, |this| {
            this.opacity(opacity).child(
                PleasantIcon::CHEVRON_DOWN
                    .view()
                    .size(spx(12.0))
                    .text_color(icon_color)
                    .rotate(radians(angle_rad)),
            )
        });

    if !disabled && opacity > 0.05 {
        btn = btn
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .on_mouse_down(MouseButton::Left, move |_, _window, cx| {
                cx.stop_propagation();
                on_press(cx);
            })
            .with_ripple(ripple_id, RippleConfig::new(ripple_color).pill(), window, cx);
    }

    btn.into_any()
}

pub fn textarea_text_overflows_y(
    state: &Entity<TextareaState>,
    ctx: &EditorScrollbarContext,
    cx: &App,
) -> bool {
    multiline_text_overflows_y(state, ctx, cx)
}

pub fn multiline_text_overflows_y<M: gpui_base::input::MultiLineMode>(
    state: &Entity<gpui_base::input::InputBaseState<M>>,
    ctx: &EditorScrollbarContext,
    cx: &App,
) -> bool {
    let s = state.read(cx);
    let Some(line_h) = s.line_height() else {
        return false;
    };
    let rows = s.display_map().wrap_row_count().max(1) as f64;
    let text_h = rows * f32::from(line_h) as f64;
    let vp_h = f32::from(ctx.scroll_viewport_size().height) as f64;

    text_h > vp_h + SCROLL_EPSILON as f64 || ctx.offset_f64().1.abs() > 0.5
}