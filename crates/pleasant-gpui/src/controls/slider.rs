//! Continuous or stepped range slider supporting horizontal/vertical tracks, tick bars,
//! pointer dragging, scroll wheel nudges, and keyboard navigation.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::slider::{PleasantSlider, TickPlacement};
//!
//! let slider = PleasantSlider::new("brightness")
//!     .minimum(0.0)
//!     .maximum(100.0)
//!     .default_value(75.0)
//!     .step(5.0)
//!     .tick_frequency(25.0)
//!     .tick_placement(TickPlacement::BottomRight)
//!     .on_change(|value, _window, _cx| {
//!         let _ = value;
//!     });
//! # let _ = slider;
//! ```

use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::{impl_disableable, impl_styled};
use crate::state_layer::ControlState;
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::callbacks::SharedValueHandler;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{register_window_drag, use_pointer_state, StatefulInteractiveExt};
use crate::utils::layout::center;
use crate::utils::rem_scale::{spx, window_rem_scale};
use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_transition, PleasantEasing};

const THUMB_SCALE_DURATION: Duration = Duration::from_millis(167);
const THUMB_OUTER_SIZE: f32 = 18.0;
const THUMB_INNER_BASE: f32 = 12.0;
const TRACK_THICKNESS: f32 = 4.0;
const TICK_BAR_HEIGHT: f32 = 4.0;

/// Axis along which [`PleasantSlider`] renders its track and thumb.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SliderOrientation {
    #[default]
    Horizontal,
    Vertical,
}

/// Side(s) of the [`PleasantSlider`] track where tick marks are drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TickPlacement {
    #[default]
    None,
    TopLeft,
    BottomRight,
    Outside,
}

impl TickPlacement {
    fn show_leading(self) -> bool {
        matches!(self, Self::TopLeft | Self::Outside)
    }

    fn show_trailing(self) -> bool {
        matches!(self, Self::BottomRight | Self::Outside)
    }
}

struct SliderState {
    value: f64,
    is_dragging: bool,
    track_bounds: Option<Bounds<Pixels>>,
    focus_handle: FocusHandle,
}

/// Interactive slider supporting pointer scrubbing, ticks, and wheel/keyboard stepping.
#[derive(IntoElement)]
pub struct PleasantSlider {
    id: ElementId,
    value: Option<f64>,
    default_value: f64,
    minimum: f64,
    maximum: f64,
    step: f64,
    tick_frequency: f64,
    snap_to_ticks: bool,
    tick_placement: TickPlacement,
    ticks: Vec<f64>,
    orientation: SliderOrientation,
    disabled: bool,
    on_change: Option<SharedValueHandler<f64>>,
    style: StyleRefinement,
}

impl PleasantSlider {
    /// Creates a horizontal [`PleasantSlider`] with range `0.0..=100.0`.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: None,
            default_value: 0.0,
            minimum: 0.0,
            maximum: 100.0,
            step: 0.0,
            tick_frequency: 0.0,
            snap_to_ticks: false,
            tick_placement: TickPlacement::None,
            ticks: Vec::new(),
            orientation: SliderOrientation::Horizontal,
            disabled: false,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn value(mut self, value: f64) -> Self {
        self.value = Some(value);
        self
    }

    pub fn default_value(mut self, value: f64) -> Self {
        self.default_value = value;
        self
    }

    pub fn minimum(mut self, min: f64) -> Self {
        self.minimum = min;
        self
    }

    pub fn maximum(mut self, max: f64) -> Self {
        self.maximum = max;
        self
    }

    pub fn step(mut self, step: f64) -> Self {
        self.step = step.max(0.0);
        self
    }

    pub fn tick_frequency(mut self, freq: f64) -> Self {
        self.tick_frequency = freq.max(0.0);
        self
    }

    pub fn snap_to_ticks(mut self, snap: bool) -> Self {
        self.snap_to_ticks = snap;
        self
    }

    pub fn tick_placement(mut self, placement: TickPlacement) -> Self {
        self.tick_placement = placement;
        self
    }

    pub fn ticks(mut self, ticks: impl IntoIterator<Item = f64>) -> Self {
        self.ticks = ticks.into_iter().collect();
        self
    }

    pub fn orientation(mut self, orientation: SliderOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    pub fn horizontal(self) -> Self {
        self.orientation(SliderOrientation::Horizontal)
    }

    pub fn vertical(self) -> Self {
        self.orientation(SliderOrientation::Vertical)
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(f64, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl_disableable!(PleasantSlider);
impl_styled!(PleasantSlider);

impl RenderOnce for PleasantSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let min = self.minimum;
        let max = self.maximum.max(min);
        let default_val = self.default_value.clamp(min, max);

        let state = window.use_keyed_state(self.id.with_suffix("slider-state"), cx, |_, cx| {
            SliderState {
                value: default_val,
                is_dragging: false,
                track_bounds: None,
                focus_handle: cx.focus_handle(),
            }
        });

        let controlled = self.value.is_some();
        let raw_value = self.value.unwrap_or_else(|| state.read(cx).value);
        let current_value = snap_slider_value(
            raw_value,
            min,
            max,
            self.step,
            self.tick_frequency,
            self.snap_to_ticks,
            &self.ticks,
        );
        let ratio = value_to_ratio(current_value, min, max);

        let (pointer_state, pointer) =
            use_pointer_state(self.id.with_suffix("ptr"), self.disabled, window, cx);

        if self.disabled && state.read(cx).is_dragging {
            state.update(cx, |s, _| s.is_dragging = false);
        }

        let is_dragging = !self.disabled && state.read(cx).is_dragging;
        let is_hot = !self.disabled && (pointer.is_hot() || is_dragging);

        let target_thumb_scale = if self.disabled {
            1.167_f32
        } else if pointer.pressed || is_dragging {
            0.71_f32
        } else if pointer.hovered {
            1.167_f32
        } else {
            0.86_f32
        };

        let thumb_scale = use_transition(
            self.id.with_suffix("thumb-scale"),
            target_thumb_scale,
            (THUMB_SCALE_DURATION, PleasantEasing::EaseOut),
            window,
            cx,
        );

        let is_horizontal = self.orientation == SliderOrientation::Horizontal;
        let palette = SliderPalette::resolve(is_hot, cx);

        let step = self.step;
        let tick_freq = self.tick_frequency;
        let snap_ticks = self.snap_to_ticks;
        let ticks = self.ticks;
        let on_change = self.on_change;

        let apply_value: SharedValueHandler<f64> = {
            let state = state.clone();
            let ticks = ticks.clone();
            let on_change = on_change.clone();
            Rc::new(move |next_raw: f64, window: &mut Window, cx: &mut App| {
                let snapped = snap_slider_value(
                    next_raw,
                    min,
                    max,
                    step,
                    tick_freq,
                    snap_ticks,
                    &ticks,
                );
                let prev = if controlled {
                    current_value
                } else {
                    state.read(cx).value
                };
                if !controlled {
                    state.update(cx, |s, cx| {
                        if (s.value - snapped).abs() > 1e-9 {
                            s.value = snapped;
                            cx.notify();
                        }
                    });
                }
                if (snapped - prev).abs() > 1e-9
                    && let Some(ref cb) = on_change
                {
                    cb(snapped, window, cx);
                }
            })
        };

        let rail_content = render_slider_rail(is_horizontal, ratio, thumb_scale, palette);
        let track_area = render_slider_track(
            self.id.with_suffix("track"),
            state.clone(),
            is_horizontal,
            min,
            max,
            self.disabled,
            rail_content,
            apply_value.clone(),
        );

        let show_ticks = self.tick_placement != TickPlacement::None
            && (self.tick_frequency > 0.0 || !ticks.is_empty());
        let leading_ticks = show_ticks && self.tick_placement.show_leading();
        let trailing_ticks = show_ticks && self.tick_placement.show_trailing();

        let focus_handle = state.read(cx).focus_handle.clone();
        let key_step = if self.step > 0.0 {
            self.step
        } else if self.tick_frequency > 0.0 {
            self.tick_frequency
        } else {
            ((max - min) / 100.0).max(1e-6)
        };

        let mut root = div()
            .id(self.id)
            .flex()
            .map(|this| {
                if is_horizontal {
                    this.flex_col().min_w(spx(100.0)).gap(spx(4.0))
                } else {
                    this.flex_row().min_h(spx(100.0)).gap(spx(4.0))
                }
            })
            .disabled_style(self.disabled)
            .when(!self.disabled, |this| {
                let key_state = state.clone();
                let key_apply = apply_value.clone();
                this.cursor_pointer()
                    .track_focus(&focus_handle)
                    .track_pointer(&pointer_state)
                    .on_key_down(move |ev, window, cx| {
                        let cur = if controlled {
                            current_value
                        } else {
                            key_state.read(cx).value
                        };
                        let next = match ev.keystroke.key.as_str() {
                            "left" | "down" => Some(cur - key_step),
                            "right" | "up" => Some(cur + key_step),
                            "home" => Some(min),
                            "end" => Some(max),
                            _ => None,
                        };
                        if let Some(val) = next {
                            cx.stop_propagation();
                            key_apply(val, window, cx);
                        }
                    })
            })
            .when(leading_ticks, |this| {
                this.child(render_slider_ticks(
                    is_horizontal,
                    min,
                    max,
                    tick_freq,
                    ticks.clone(),
                    palette.tick_color,
                ))
            })
            .child(track_area)
            .when(trailing_ticks, |this| {
                this.child(render_slider_ticks(
                    is_horizontal,
                    min,
                    max,
                    tick_freq,
                    ticks,
                    palette.tick_color,
                ))
            });

        root.style().refine(&self.style);
        root
    }
}

#[derive(Clone, Copy)]
struct SliderPalette {
    track_bg: Rgba,
    fill_bg: Rgba,
    thumb_inner_color: Rgba,
    thumb_outer_bg: Rgba,
    thumb_outer_border: Rgba,
    tick_color: Hsla,
}

impl SliderPalette {
    fn resolve(is_hot: bool, cx: &App) -> Self {
        let colors = &cx.global::<AppTheme>().colors;
        let accent = *cx.global::<SystemAccent>();
        let control_base = colors.control_color();
        Self {
            track_bg: colors.apply_state(control_base, ControlState::Pressed),
            fill_bg: if is_hot { accent.light_3 } else { accent.light_2 },
            thumb_inner_color: if is_hot { accent.light_2 } else { accent.light_1 },
            thumb_outer_bg: control_base,
            thumb_outer_border: colors.control_border_color(),
            tick_color: accent.light_1.into(),
        }
    }
}

fn render_slider_rail(
    is_horizontal: bool,
    ratio: f32,
    thumb_scale: f32,
    palette: SliderPalette,
) -> Div {
    let thumb_element = center()
        .size(spx(THUMB_OUTER_SIZE))
        .rounded_full()
        .border_1()
        .border_color(palette.thumb_outer_border)
        .bg(palette.thumb_outer_bg)
        .child(
            div()
                .size(spx(THUMB_INNER_BASE * thumb_scale))
                .rounded_full()
                .bg(palette.thumb_inner_color),
        );

    div()
        .relative()
        .size_full()
        .flex()
        .map(|this| if is_horizontal { this.items_center() } else { this.justify_center() })
        .child(
            div()
                .relative()
                .overflow_hidden()
                .rounded(spx(2.0))
                .bg(palette.track_bg)
                .map(|this| {
                    if is_horizontal {
                        this.w_full().h(spx(TRACK_THICKNESS))
                    } else {
                        this.h_full().w(spx(TRACK_THICKNESS))
                    }
                })
                .child(
                    div()
                        .absolute()
                        .rounded(spx(2.0))
                        .bg(palette.fill_bg)
                        .map(|this| {
                            if is_horizontal {
                                this.top_0().bottom_0().left_0().w(relative(ratio))
                            } else {
                                this.left_0().right_0().bottom_0().h(relative(ratio))
                            }
                        }),
                ),
        )
        .child(
            div()
                .absolute()
                .flex()
                .map(|this| {
                    if is_horizontal {
                        this.top_0()
                            .bottom_0()
                            .left(relative(ratio))
                            .ml(spx(-THUMB_OUTER_SIZE * 0.5))
                            .items_center()
                    } else {
                        this.left_0()
                            .right_0()
                            .bottom(relative(ratio))
                            .mb(spx(-THUMB_OUTER_SIZE * 0.5))
                            .justify_center()
                    }
                })
                .child(thumb_element),
        )
}

#[allow(clippy::too_many_arguments)]
fn render_slider_track(
    track_id: ElementId,
    state: Entity<SliderState>,
    is_horizontal: bool,
    min: f64,
    max: f64,
    disabled: bool,
    rail_content: Div,
    apply_value: SharedValueHandler<f64>,
) -> Stateful<Div> {
    let track_state = state.clone();
    let drag_state = state.clone();
    let drag_apply = apply_value.clone();

    let track_observer = canvas(
        move |bounds, _window, cx| {
            if track_state.read(cx).track_bounds != Some(bounds) {
                track_state.update(cx, |s, _| s.track_bounds = Some(bounds));
            }
        },
        move |bounds, _, window, cx| {
            if disabled || !drag_state.read(cx).is_dragging {
                return;
            }

            let move_apply = drag_apply.clone();
            let end_state = drag_state.clone();
            register_window_drag(
                move |cx| drag_state.read(cx).is_dragging,
                move |event, window, cx| {
                    let next_ratio = position_to_ratio(
                        event.position,
                        bounds,
                        is_horizontal,
                        window_rem_scale(window),
                    );
                    move_apply(ratio_to_value(next_ratio, min, max), window, cx);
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
    .size_full();

    div()
        .id(track_id)
        .relative()
        .map(|this| {
            if is_horizontal {
                this.w_full().h(spx(THUMB_OUTER_SIZE))
            } else {
                this.h_full().w(spx(THUMB_OUTER_SIZE))
            }
        })
        .child(
            div()
                .size_full()
                .map(|this| {
                    if is_horizontal {
                        this.px(spx(THUMB_OUTER_SIZE * 0.5))
                    } else {
                        this.py(spx(THUMB_OUTER_SIZE * 0.5))
                    }
                })
                .child(rail_content),
        )
        .child(track_observer)
        .when(!disabled, |this| {
            let down_state = state.clone();
            let up_state = state.clone();
            let up_out_state = state;
            this.on_mouse_down(MouseButton::Left, move |event, window, cx| {
                let bounds = down_state.read(cx).track_bounds;
                down_state.update(cx, |s, cx| {
                    s.focus_handle.focus(window, cx);
                    s.is_dragging = true;
                    cx.notify();
                });
                if let Some(bounds) = bounds {
                    let next_ratio = position_to_ratio(
                        event.position,
                        bounds,
                        is_horizontal,
                        window_rem_scale(window),
                    );
                    apply_value(ratio_to_value(next_ratio, min, max), window, cx);
                }
            })
            .on_mouse_up(MouseButton::Left, move |_, _window, cx| {
                up_state.update(cx, |s, cx| {
                    if s.is_dragging {
                        s.is_dragging = false;
                        cx.notify();
                    }
                });
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _window, cx| {
                up_out_state.update(cx, |s, cx| {
                    if s.is_dragging {
                        s.is_dragging = false;
                        cx.notify();
                    }
                });
            })
        })
}

fn render_slider_ticks(
    is_horizontal: bool,
    min: f64,
    max: f64,
    tick_freq: f64,
    ticks_list: Vec<f64>,
    tick_color: Hsla,
) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _cx| {
            let inset = THUMB_OUTER_SIZE * 0.5 * window_rem_scale(window);
            let ratios = collect_tick_ratios(min, max, tick_freq, &ticks_list);
            for r in ratios {
                let rect = if is_horizontal {
                    let span = (f32::from(bounds.size.width) - inset * 2.0).max(0.0);
                    let x = bounds.left() + px(inset + span * r);
                    Bounds::new(point(x, bounds.top()), size(px(1.0), bounds.size.height))
                } else {
                    let span = (f32::from(bounds.size.height) - inset * 2.0).max(0.0);
                    let y = bounds.bottom() - px(inset + span * r);
                    Bounds::new(point(bounds.left(), y), size(bounds.size.width, px(1.0)))
                };
                window.paint_quad(fill(rect, tick_color));
            }
        },
    )
    .map(|this| {
        if is_horizontal {
            this.w_full().h(spx(TICK_BAR_HEIGHT))
        } else {
            this.h_full().w(spx(TICK_BAR_HEIGHT))
        }
    })
    .into_any_element()
}

fn position_to_ratio(
    pos: Point<Pixels>,
    bounds: Bounds<Pixels>,
    is_horizontal: bool,
    scale: f32,
) -> f32 {
    let inset = THUMB_OUTER_SIZE * 0.5 * scale.max(0.01);
    if is_horizontal {
        let span = (f32::from(bounds.size.width) - inset * 2.0).max(1.0);
        ((f32::from(pos.x - bounds.left()) - inset) / span).clamp(0.0, 1.0)
    } else {
        let span = (f32::from(bounds.size.height) - inset * 2.0).max(1.0);
        ((f32::from(bounds.bottom() - pos.y) - inset) / span).clamp(0.0, 1.0)
    }
}

pub(crate) fn value_to_ratio(value: f64, min: f64, max: f64) -> f32 {
    crate::utils::progress::normalize_progress(value, min, max)
}

pub(crate) fn ratio_to_value(ratio: f32, min: f64, max: f64) -> f64 {
    min + (max - min) * (ratio.clamp(0.0, 1.0) as f64)
}

pub(crate) fn snap_slider_value(
    value: f64,
    min: f64,
    max: f64,
    step: f64,
    tick_frequency: f64,
    snap_to_ticks: bool,
    ticks: &[f64],
) -> f64 {
    if !value.is_finite() {
        return min;
    }
    let clamped = value.clamp(min, max);
    if snap_to_ticks {
        if !ticks.is_empty() {
            return ticks
                .iter()
                .copied()
                .filter(|t| *t >= min && *t <= max)
                .min_by(|a, b| (a - clamped).abs().total_cmp(&(b - clamped).abs()))
                .unwrap_or(clamped);
        }
        if tick_frequency > 0.0 {
            let n = ((clamped - min) / tick_frequency).round();
            return (min + n * tick_frequency).clamp(min, max);
        }
    }
    if step > 0.0 {
        let n = ((clamped - min) / step).round();
        return (min + n * step).clamp(min, max);
    }
    clamped
}

fn collect_tick_ratios(min: f64, max: f64, tick_frequency: f64, ticks: &[f64]) -> Vec<f32> {
    if !ticks.is_empty() {
        return ticks
            .iter()
            .copied()
            .filter(|t| *t >= min && *t <= max)
            .map(|t| value_to_ratio(t, min, max))
            .collect();
    }
    if tick_frequency <= 0.0 || max <= min {
        return Vec::new();
    }
    let count = (((max - min) / tick_frequency).floor() as usize).min(200);
    (0..=count)
        .map(|i| value_to_ratio((min + i as f64 * tick_frequency).min(max), min, max))
        .collect()
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size, Bounds};
    use super::{position_to_ratio, ratio_to_value, snap_slider_value, value_to_ratio};

    #[test]
    fn ratio_conversions_clamp_and_map_endpoints() {
        assert_eq!(value_to_ratio(50.0, 0.0, 100.0), 0.5);
        assert_eq!(value_to_ratio(-5.0, 0.0, 100.0), 0.0);
        assert_eq!(value_to_ratio(150.0, 0.0, 100.0), 1.0);
        assert_eq!(value_to_ratio(10.0, 10.0, 10.0), 0.0);
        assert_eq!(ratio_to_value(0.25, 0.0, 200.0), 50.0);
    }

    #[test]
    fn position_to_ratio_tracks_thumb_center_across_edges_and_scales() {
        let bounds = Bounds::new(point(px(10.0), px(20.0)), size(px(218.0), px(18.0)));
        assert_eq!(position_to_ratio(point(px(19.0), px(29.0)), bounds, true, 1.0), 0.0);
        assert_eq!(position_to_ratio(point(px(119.0), px(29.0)), bounds, true, 1.0), 0.5);
        assert_eq!(position_to_ratio(point(px(219.0), px(29.0)), bounds, true, 1.0), 1.0);
        assert_eq!(position_to_ratio(point(px(10.0), px(29.0)), bounds, true, 1.0), 0.0);

        let scaled_bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(227.0), px(27.0)));
        // At 1.5x scale, inset = 13.5px and usable span = 200px
        assert_eq!(position_to_ratio(point(px(13.5), px(13.5)), scaled_bounds, true, 1.5), 0.0);
        assert_eq!(position_to_ratio(point(px(113.5), px(13.5)), scaled_bounds, true, 1.5), 0.5);
        assert_eq!(position_to_ratio(point(px(213.5), px(13.5)), scaled_bounds, true, 1.5), 1.0);
    }

    #[test]
    fn snap_slider_value_respects_ticks_and_step() {
        assert_eq!(snap_slider_value(23.0, 0.0, 100.0, 5.0, 0.0, false, &[]), 25.0);
        assert_eq!(snap_slider_value(17.0, 0.0, 100.0, 5.0, 10.0, true, &[]), 20.0);
        assert_eq!(
            snap_slider_value(33.0, 0.0, 100.0, 1.0, 0.0, true, &[0.0, 25.0, 75.0, 100.0]),
            25.0
        );
        assert_eq!(snap_slider_value(150.0, 0.0, 100.0, 5.0, 0.0, false, &[]), 100.0);
    }
}
