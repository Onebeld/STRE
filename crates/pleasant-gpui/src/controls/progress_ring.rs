//! Circular arc progress ring with anti-aliased strokes and indeterminate rotation keyframes.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::progress_ring::PleasantProgressRing;
//! use pleasant_gpui::utils::rem_scale::spx;
//!
//! let ring = PleasantProgressRing::new("loading")
//!     .indeterminate(true)
//!     .size(spx(32.0));
//! # let _ = ring;
//! ```

use std::f32::consts::{PI, TAU};

use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::{impl_disableable, impl_styled};
use crate::utils::color::ColorExt;
use crate::utils::elements::ElementIdExt;
use crate::utils::progress::{
    normalize_progress, progress_gradient_brush, use_indeterminate_elapsed, use_progress_visuals,
    VALUE_TRANSITION_DURATION,
};
use crate::utils::rem_scale::{spx, window_rem_scale};
use crate::utils::transition::{use_transition, PleasantEasing};

const INDETERMINATE_CYCLE_SECS: f32 = 5.0;

const DEFAULT_THICKNESS: f32 = 3.0;
const MIN_SIZE_DEFAULT: f32 = 16.0;
const MIN_SIZE_PRESERVE_ASPECT: f32 = 32.0;

const FULL_CIRCLE_SEGMENTS: usize = 72;
const CAP_SEGMENTS: usize = 8;

const INDETERMINATE_KEYFRAMES: [(f32, f32, f32); 9] = [
    (0.000, -720.0, 0.0),
    (0.125, -540.0, 50.0),
    (0.250, -360.0, 100.0),
    (0.325, -180.0, 50.0),
    (0.500, 0.0, 5.0),
    (0.625, 180.0, 50.0),
    (0.750, 360.0, 100.0),
    (0.875, 540.0, 50.0),
    (1.000, 720.0, 0.0),
];

/// Circular determinate or indeterminate progress indicator.
#[derive(IntoElement)]
pub struct PleasantProgressRing {
    id: ElementId,
    value: f64,
    minimum: f64,
    maximum: f64,
    indeterminate: bool,
    preserve_aspect: bool,
    start_angle: f64,
    end_angle: f64,
    thickness: f32,
    disabled: bool,
    background: Option<Rgba>,
    foreground: Option<Rgba>,
    style: StyleRefinement,
}

impl PleasantProgressRing {
    /// Creates a circular [`PleasantProgressRing`] defaulting to range `0.0..=100.0`.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: 0.0,
            minimum: 0.0,
            maximum: 100.0,
            indeterminate: false,
            preserve_aspect: true,
            start_angle: 0.0,
            end_angle: 360.0,
            thickness: DEFAULT_THICKNESS,
            disabled: false,
            background: None,
            foreground: None,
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

    pub fn preserve_aspect(mut self, preserve: bool) -> Self {
        self.preserve_aspect = preserve;
        self
    }

    pub fn start_angle(mut self, degrees: f64) -> Self {
        self.start_angle = degrees;
        self
    }

    pub fn end_angle(mut self, degrees: f64) -> Self {
        self.end_angle = degrees;
        self
    }

    pub fn thickness(mut self, thickness: f32) -> Self {
        self.thickness = thickness.max(0.5);
        self
    }

    pub fn background(mut self, color: Rgba) -> Self {
        self.background = Some(color);
        self
    }

    pub fn foreground(mut self, color: Rgba) -> Self {
        self.foreground = Some(color);
        self
    }

    fn target_sweep_angle(&self) -> f32 {
        let ratio = normalize_progress(self.value, self.minimum, self.maximum);
        ratio * (self.end_angle - self.start_angle) as f32
    }
}

impl_disableable!(PleasantProgressRing);
impl_styled!(PleasantProgressRing);

impl RenderOnce for PleasantProgressRing {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let visuals = use_progress_visuals(
            &self.id,
            self.background,
            self.foreground,
            self.disabled,
            self.indeterminate,
            window,
            cx,
        );

        let animated_sweep = use_transition(
            self.id.with_suffix("sweep"),
            self.target_sweep_angle(),
            (VALUE_TRANSITION_DURATION, PleasantEasing::EaseOutCubic),
            window,
            cx,
        );

        let show_indeterminate = visuals.indet_opacity > 0.001;
        let (indet_start_deg, indet_sweep_deg) = if show_indeterminate {
            let elapsed = use_indeterminate_elapsed(
                self.id.with_suffix("indet-clock"),
                self.disabled,
                true,
                window,
                cx,
            );
            let cue = (elapsed % INDETERMINATE_CYCLE_SECS) / INDETERMINATE_CYCLE_SECS;
            sample_indeterminate_keyframes(cue)
        } else {
            (0.0, 0.0)
        };

        let min_size = if self.preserve_aspect {
            MIN_SIZE_PRESERVE_ASPECT
        } else {
            MIN_SIZE_DEFAULT
        };

        let preserve_aspect = self.preserve_aspect;
        let base_thickness = self.thickness;
        let start_angle_deg = self.start_angle as f32;

        let ring_canvas = canvas(
            |_, _, _| {},
            move |bounds, _, window, _cx| {
                let w = f32::from(bounds.size.width);
                let h = f32::from(bounds.size.height);
                if w <= 0.5 || h <= 0.5 {
                    return;
                }

                let rem_scale = window_rem_scale(window);
                let thickness = (base_thickness * rem_scale).min(w.min(h) * 0.5).max(1.0);

                let (ring_w, ring_h) = if preserve_aspect {
                    let side = w.min(h);
                    (side, side)
                } else {
                    (w, h)
                };

                let rx = ((ring_w - thickness) * 0.5).max(0.5);
                let ry = ((ring_h - thickness) * 0.5).max(0.5);
                let cx = f32::from(bounds.left()) + w * 0.5;
                let cy = f32::from(bounds.top()) + h * 0.5;

                if visuals.det_opacity > 0.001 {
                    let track_bg = visuals.track.multiply_alpha(visuals.det_opacity);
                    paint_ellipse_stroke(window, cx, cy, rx, ry, thickness, Background::from(track_bg));

                    if animated_sweep.abs() > 0.05 {
                        let fill_bg = progress_gradient_brush(
                            visuals.fg_start,
                            visuals.fg_end,
                            135.0,
                            visuals.det_opacity,
                        );
                        paint_arc(
                            window,
                            cx,
                            cy,
                            rx,
                            ry,
                            thickness,
                            start_angle_deg,
                            animated_sweep,
                            fill_bg,
                        );
                    }
                }

                if visuals.indet_opacity > 0.001 && indet_sweep_deg.abs() > 0.05 {
                    let fill_bg = progress_gradient_brush(
                        visuals.fg_start,
                        visuals.fg_end,
                        135.0,
                        visuals.indet_opacity,
                    );
                    paint_arc(
                        window,
                        cx,
                        cy,
                        rx,
                        ry,
                        thickness,
                        indet_start_deg,
                        indet_sweep_deg,
                        fill_bg,
                    );
                }
            },
        )
            .size_full();

        let mut root = div()
            .id(self.id)
            .relative()
            .min_w(spx(min_size))
            .min_h(spx(min_size))
            .when(self.preserve_aspect, |this| {
                this.w(spx(min_size)).h(spx(min_size))
            })
            .child(ring_canvas);

        root.style().refine(&self.style);
        root
    }
}

fn sample_indeterminate_keyframes(cue: f32) -> (f32, f32) {
    let cue = cue.clamp(0.0, 1.0);
    for pair in INDETERMINATE_KEYFRAMES.windows(2) {
        let (c0, s0, w0) = pair[0];
        let (c1, s1, w1) = pair[1];
        if cue <= c1 {
            let t = if (c1 - c0).abs() > f32::EPSILON {
                (cue - c0) / (c1 - c0)
            } else {
                0.0
            };
            return (s0 + (s1 - s0) * t, w0 + (w1 - w0) * t);
        }
    }
    let &(_, s, w) = INDETERMINATE_KEYFRAMES.last().unwrap();
    (s, w)
}

fn paint_ellipse_stroke(
    window: &mut Window,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    thickness: f32,
    bg: Background,
) {
    let mut builder = PathBuilder::stroke(px(thickness));
    for i in 0..FULL_CIRCLE_SEGMENTS {
        let angle = (i as f32 / FULL_CIRCLE_SEGMENTS as f32) * TAU;
        let (sin_a, cos_a) = angle.sin_cos();
        let pt = point(px(cx + rx * cos_a), px(cy + ry * sin_a));
        if i == 0 {
            builder.move_to(pt);
        } else {
            builder.line_to(pt);
        }
    }
    builder.close();

    if let Ok(path) = builder.build() {
        window.paint_path(path, bg);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_arc(
    window: &mut Window,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    thickness: f32,
    start_deg: f32,
    sweep_deg: f32,
    bg: Background,
) {
    if sweep_deg.abs() >= 359.9 {
        paint_ellipse_stroke(window, cx, cy, rx, ry, thickness, bg);
        return;
    }

    let (a0, a1) = if sweep_deg >= 0.0 {
        (start_deg.to_radians(), (start_deg + sweep_deg).to_radians())
    } else {
        ((start_deg + sweep_deg).to_radians(), start_deg.to_radians())
    };

    let sweep_rad = a1 - a0;
    let steps = ((sweep_rad / TAU) * FULL_CIRCLE_SEGMENTS as f32)
        .ceil()
        .max(6.0) as usize;
    let half_t = thickness * 0.5;

    let sample_edge = |angle: f32, sign: f32| -> Point<Pixels> {
        let (sin_a, cos_a) = angle.sin_cos();
        let px_c = cx + rx * cos_a;
        let py_c = cy + ry * sin_a;
        let nx = ry * cos_a;
        let ny = rx * sin_a;
        let len = nx.hypot(ny).max(1e-5);
        point(
            px(px_c + (nx / len) * half_t * sign),
            px(py_c + (ny / len) * half_t * sign),
        )
    };

    let normal_angle = |angle: f32| -> f32 {
        let (sin_a, cos_a) = angle.sin_cos();
        (rx * sin_a).atan2(ry * cos_a)
    };

    let mut builder = PathBuilder::fill();

    for i in 0..=steps {
        let a = a0 + sweep_rad * (i as f32 / steps as f32);
        let pt = sample_edge(a, 1.0);
        if i == 0 {
            builder.move_to(pt);
        } else {
            builder.line_to(pt);
        }
    }

    let (sin1, cos1) = a1.sin_cos();
    let end_cx = cx + rx * cos1;
    let end_cy = cy + ry * sin1;
    let n1 = normal_angle(a1);
    for i in 1..CAP_SEGMENTS {
        let cap_a = n1 + PI * (i as f32 / CAP_SEGMENTS as f32);
        let (s, c) = cap_a.sin_cos();
        builder.line_to(point(px(end_cx + half_t * c), px(end_cy + half_t * s)));
    }

    for i in (0..=steps).rev() {
        let a = a0 + sweep_rad * (i as f32 / steps as f32);
        builder.line_to(sample_edge(a, -1.0));
    }

    let (sin0, cos0) = a0.sin_cos();
    let start_cx = cx + rx * cos0;
    let start_cy = cy + ry * sin0;
    let n0 = normal_angle(a0);
    for i in 1..CAP_SEGMENTS {
        let cap_a = n0 + PI + PI * (i as f32 / CAP_SEGMENTS as f32);
        let (s, c) = cap_a.sin_cos();
        builder.line_to(point(px(start_cx + half_t * c), px(start_cy + half_t * s)));
    }

    builder.close();

    if let Ok(path) = builder.build() {
        window.paint_path(path, bg);
    }
}