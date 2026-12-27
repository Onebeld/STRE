use std::time::{Duration, Instant};
use gpui::*;
use crate::state_layer::ControlState;
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::color::ColorExt;
use crate::utils::elements::ElementIdExt;
use crate::utils::transition::{use_bool_transition, use_transition, PleasantEasing};

pub(crate) const VALUE_TRANSITION_DURATION: Duration = Duration::from_millis(250);
pub(crate) const MODE_FADE_DURATION: Duration = Duration::from_millis(197);
pub(crate) const COLOR_TRANSITION_DURATION: Duration = Duration::from_millis(500);

pub(crate) struct ProgressProps {
    pub value: f64,
    pub minimum: f64,
    pub maximum: f64,
    pub indeterminate: bool,
    pub background: Option<Rgba>,
    pub foreground: Option<Rgba>,
}

impl Default for ProgressProps {
    fn default() -> Self {
        Self {
            value: 0.0,
            minimum: 0.0,
            maximum: 100.0,
            indeterminate: false,
            background: None,
            foreground: None,
        }
    }
}

impl ProgressProps {
    pub fn normalized_value(&self) -> f32 {
        normalize_progress(self.value, self.minimum, self.maximum)
    }
}

macro_rules! impl_progress_props {
    ($ty:ty) => {
        impl $ty {
            pub fn value(mut self, value: f64) -> Self {
                self.props.value = value;
                self
            }

            pub fn progress(mut self, progress: f32) -> Self {
                self.props.minimum = 0.0;
                self.props.maximum = 1.0;
                self.props.value = progress as f64;
                self
            }

            pub fn minimum(mut self, min: f64) -> Self {
                self.props.minimum = min;
                self
            }

            pub fn maximum(mut self, max: f64) -> Self {
                self.props.maximum = max;
                self
            }

            pub fn indeterminate(mut self, enabled: bool) -> Self {
                self.props.indeterminate = enabled;
                self
            }

            pub fn background(mut self, color: Rgba) -> Self {
                self.props.background = Some(color);
                self
            }

            pub fn foreground(mut self, color: Rgba) -> Self {
                self.props.foreground = Some(color);
                self
            }
        }
    };
}

pub(crate) use impl_progress_props;

pub(crate) struct ProgressVisuals {
    pub track: Rgba,
    pub fg_start: Rgba,
    pub fg_end: Rgba,
    pub indet_opacity: f32,
    pub det_opacity: f32,
}

pub(crate) fn use_progress_visuals(
    id: &ElementId,
    background: Option<Rgba>,
    foreground: Option<Rgba>,
    disabled: bool,
    indeterminate: bool,
    window: &mut Window,
    cx: &mut App,
) -> ProgressVisuals {
    let track = {
        let colors = &cx.global::<AppTheme>().colors;
        background.unwrap_or_else(|| colors.apply_state(colors.control_color(), ControlState::Pressed))
    };
    let (target_start, target_end) = if disabled {
        let colors = &cx.global::<AppTheme>().colors;
        let disabled_color = colors.apply_state(colors.control_color(), ControlState::Pressed);
        (disabled_color, disabled_color)
    } else if let Some(custom) = foreground {
        (custom, custom)
    } else {
        let accent = cx.global::<SystemAccent>();
        (accent.color, accent.light_2)
    };

    let fg_start = use_transition(
        id.with_suffix("fg-start"),
        target_start,
        (COLOR_TRANSITION_DURATION, PleasantEasing::EaseOut),
        window,
        cx,
    );
    let fg_end = use_transition(
        id.with_suffix("fg-end"),
        target_end,
        (COLOR_TRANSITION_DURATION, PleasantEasing::EaseOut),
        window,
        cx,
    );

    let indet_opacity = use_bool_transition(
        id.with_suffix("indet-mode"),
        indeterminate,
        (MODE_FADE_DURATION, PleasantEasing::Linear),
        window,
        cx,
    );

    ProgressVisuals {
        track,
        fg_start,
        fg_end,
        indet_opacity,
        det_opacity: 1.0 - indet_opacity,
    }
}

pub(crate) fn progress_gradient_brush(
    start: Rgba,
    end: Rgba,
    angle_deg: f32,
    opacity: f32,
) -> Background {
    let s = start.multiply_alpha(opacity);
    let e = end.multiply_alpha(opacity);
    if s == e {
        Background::from(s)
    } else {
        linear_gradient(
            angle_deg,
            linear_color_stop(s, 0.0),
            linear_color_stop(e, 1.0),
        )
    }
}

pub(crate) fn normalize_progress(value: f64, minimum: f64, maximum: f64) -> f32 {
    if !value.is_finite() || !minimum.is_finite() || !maximum.is_finite() {
        return 0.0;
    }
    let range = maximum - minimum;
    if range <= f64::EPSILON {
        return 0.0;
    }
    ((value - minimum) / range).clamp(0.0, 1.0) as f32
}

struct IndeterminateClock {
    started_at: Instant,
    frozen_elapsed: Option<f32>,
}

pub(crate) fn use_indeterminate_elapsed(
    id: ElementId,
    disabled: bool,
    freeze_on_disable: bool,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let clock = window.use_keyed_state(id, cx, |_, _| IndeterminateClock {
        started_at: Instant::now(),
        frozen_elapsed: None,
    });

    let elapsed = clock.update(cx, |c, _| {
        if freeze_on_disable {
            if disabled {
                *c.frozen_elapsed
                    .get_or_insert_with(|| c.started_at.elapsed().as_secs_f32())
            } else {
                if let Some(frozen) = c.frozen_elapsed.take() {
                    let delta = if frozen.is_finite() && frozen > 0.0 {
                        Duration::from_secs_f32(frozen)
                    } else {
                        Duration::ZERO
                    };
                    c.started_at = Instant::now().checked_sub(delta).unwrap_or_else(Instant::now);
                }
                c.started_at.elapsed().as_secs_f32()
            }
        } else {
            c.started_at.elapsed().as_secs_f32()
        }
    });

    if !disabled {
        window.request_animation_frame();
    }

    elapsed
}

#[cfg(test)]
mod tests {
    use super::normalize_progress;

    #[test]
    fn normalize_progress_clamps_and_handles_degenerate_ranges() {
        assert_eq!(normalize_progress(50.0, 0.0, 100.0), 0.5);
        assert_eq!(normalize_progress(-10.0, 0.0, 100.0), 0.0);
        assert_eq!(normalize_progress(150.0, 0.0, 100.0), 1.0);
        assert_eq!(normalize_progress(10.0, 10.0, 10.0), 0.0);
        assert_eq!(normalize_progress(10.0, 20.0, 10.0), 0.0);
    }
}
