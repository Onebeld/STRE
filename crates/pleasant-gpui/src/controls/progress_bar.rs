//! Linear progress indicator supporting determinate values and smooth indeterminate sweeps.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::progress_bar::PleasantProgressBar;
//!
//! let bar = PleasantProgressBar::new("download")
//!     .minimum(0.0)
//!     .maximum(100.0)
//!     .value(65.0);
//! # let _ = bar;
//! ```

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::constants::ROUNDED_CONTROL_CORNER_RADIUS;
use crate::{impl_corner_radius, impl_disableable, impl_styled};
use crate::utils::elements::ElementIdExt;
use crate::utils::progress::{
    normalize_progress, progress_gradient_brush, use_indeterminate_elapsed, use_progress_visuals,
    VALUE_TRANSITION_DURATION,
};
use crate::utils::rem_scale::{px_to_spx, spx};
use crate::utils::transition::{use_transition, PleasantEasing};

const INDETERMINATE_CYCLE_SECS: f32 = 2.0;

const DEFAULT_MIN_LENGTH: f32 = 200.0;
const DEFAULT_THICKNESS: f32 = 8.0;

const INDET_BAR1_SIZE: f32 = 0.40;
const INDET_BAR2_SIZE: f32 = 0.60;

/// Axis along which [`PleasantProgressBar`] grows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ProgressBarOrientation {
    #[default]
    Horizontal,
    Vertical,
}

/// Linear progress bar supporting determinate and indeterminate states.
#[derive(IntoElement)]
pub struct PleasantProgressBar {
    id: ElementId,
    value: f64,
    minimum: f64,
    maximum: f64,
    indeterminate: bool,
    orientation: ProgressBarOrientation,
    disabled: bool,
    background: Option<Rgba>,
    foreground: Option<Rgba>,
    corner_radius: Pixels,
    style: StyleRefinement,
}

impl PleasantProgressBar {
    /// Creates a horizontal [`PleasantProgressBar`] in range `0.0..=100.0`.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: 0.0,
            minimum: 0.0,
            maximum: 100.0,
            indeterminate: false,
            orientation: ProgressBarOrientation::Horizontal,
            disabled: false,
            background: None,
            foreground: None,
            corner_radius: ROUNDED_CONTROL_CORNER_RADIUS,
            style: StyleRefinement::default(),
        }
    }

    pub fn value(mut self, value: f64) -> Self {
        self.value = value;
        self
    }

    pub fn progress(mut self, progress: f32) -> Self {
        self.minimum = 0.0;
        self.maximum = 1.0;
        self.value = progress as f64;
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

    pub fn indeterminate(mut self, enabled: bool) -> Self {
        self.indeterminate = enabled;
        self
    }

    pub fn orientation(mut self, orientation: ProgressBarOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    pub fn horizontal(self) -> Self {
        self.orientation(ProgressBarOrientation::Horizontal)
    }

    pub fn vertical(self) -> Self {
        self.orientation(ProgressBarOrientation::Vertical)
    }

    pub fn background(mut self, color: Rgba) -> Self {
        self.background = Some(color);
        self
    }

    pub fn foreground(mut self, color: Rgba) -> Self {
        self.foreground = Some(color);
        self
    }

    fn normalized_value(&self) -> f32 {
        normalize_progress(self.value, self.minimum, self.maximum)
    }
}

impl_disableable!(PleasantProgressBar);
impl_styled!(PleasantProgressBar);
impl_corner_radius!(PleasantProgressBar);

impl RenderOnce for PleasantProgressBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_horizontal = self.orientation == ProgressBarOrientation::Horizontal;
        let visuals = use_progress_visuals(
            &self.id,
            self.background,
            self.foreground,
            self.disabled,
            self.indeterminate,
            window,
            cx,
        );

        let angle = if is_horizontal { 90.0 } else { 0.0 };
        let indicator_bg = progress_gradient_brush(visuals.fg_start, visuals.fg_end, angle, 1.0);

        let animated_ratio = use_transition(
            self.id.with_suffix("value"),
            self.normalized_value(),
            (VALUE_TRANSITION_DURATION, PleasantEasing::EaseOutCubic),
            window,
            cx,
        );

        let show_determinate = visuals.det_opacity > 0.001 && animated_ratio > 0.0001;
        let show_indeterminate = visuals.indet_opacity > 0.001;

        let (bar1_pos, bar2_pos) = if show_indeterminate {
            let elapsed = use_indeterminate_elapsed(
                self.id.with_suffix("indet-clock"),
                self.disabled,
                false,
                window,
                cx,
            );

            let cycle_t = (elapsed % INDETERMINATE_CYCLE_SECS) / INDETERMINATE_CYCLE_SECS;

            let t1 = (cycle_t / 0.75).clamp(0.0, 1.0);
            let e1 = cubic_bezier_key_spline(t1);
            let pos1 = -INDET_BAR1_SIZE + (1.0 + INDET_BAR1_SIZE) * e1;

            let t2 = ((cycle_t - 0.375) / 0.625).clamp(0.0, 1.0);
            let e2 = cubic_bezier_key_spline(t2);
            let pos2 = -INDET_BAR2_SIZE + (1.0 + INDET_BAR2_SIZE) * e2;

            (pos1, pos2)
        } else {
            (-INDET_BAR1_SIZE, -INDET_BAR2_SIZE)
        };

        let mut root = div()
            .id(self.id)
            .relative()
            .overflow_hidden()
            .rounded(px_to_spx(self.corner_radius))
            .bg(visuals.track)
            .when(is_horizontal, |this| {
                this.min_w(spx(DEFAULT_MIN_LENGTH)).h(spx(DEFAULT_THICKNESS))
            })
            .when(!is_horizontal, |this| {
                this.w(spx(DEFAULT_THICKNESS)).min_h(spx(DEFAULT_MIN_LENGTH))
            })
            .when(show_determinate, |this| {
                this.child(
                    div()
                        .absolute()
                        .opacity(visuals.det_opacity)
                        .rounded(px_to_spx(self.corner_radius))
                        .bg(indicator_bg)
                        .when(is_horizontal, |bar| {
                            bar.top_0().bottom_0().left_0().w(relative(animated_ratio))
                        })
                        .when(!is_horizontal, |bar| {
                            bar.left_0().right_0().bottom_0().h(relative(animated_ratio))
                        }),
                )
            })
            .when(show_indeterminate, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .opacity(visuals.indet_opacity)
                        .child(indeterminate_bar(
                            is_horizontal,
                            bar1_pos,
                            INDET_BAR1_SIZE,
                            self.corner_radius,
                            indicator_bg,
                        ))
                        .child(indeterminate_bar(
                            is_horizontal,
                            bar2_pos,
                            INDET_BAR2_SIZE,
                            self.corner_radius,
                            indicator_bg,
                        )),
                )
            });

        root.style().refine(&self.style);
        root
    }
}

fn indeterminate_bar(
    is_horizontal: bool,
    pos: f32,
    size: f32,
    corner_radius: Pixels,
    bg: Background,
) -> Div {
    div()
        .absolute()
        .rounded(px_to_spx(corner_radius))
        .bg(bg)
        .when(is_horizontal, |bar| {
            bar.top_0().bottom_0().left(relative(pos)).w(relative(size))
        })
        .when(!is_horizontal, |bar| {
            bar.left_0()
                .right_0()
                .bottom(relative(pos))
                .h(relative(size))
        })
}

#[inline]
fn cubic_bezier_key_spline(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.0 || x >= 1.0 {
        return x;
    }

    const X1: f32 = 0.4;
    const X2: f32 = 0.6;
    let mut u = x;
    for _ in 0..4 {
        let inv = 1.0 - u;
        let bx = 3.0 * inv * inv * u * X1 + 3.0 * inv * u * u * X2 + u * u * u;
        let dbx = 3.0 * inv * inv * X1
            + 6.0 * inv * u * (X2 - X1)
            + 3.0 * u * u * (1.0 - X2);
        if dbx.abs() < 1e-6 {
            break;
        }
        u = (u - (bx - x) / dbx).clamp(0.0, 1.0);
    }

    u * u * (3.0 - 2.0 * u)
}