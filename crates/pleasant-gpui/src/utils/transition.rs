//! Easing curves, interpolated value state machines, and keyed GPUI frame-transition hooks.
//!
//! # Example
//!
//! ```rust
//! use pleasant_gpui::utils::transition::{Lerp, PleasantEasing};
//!
//! let eased = PleasantEasing::EaseOutCubic.apply(0.5);
//! assert!(eased > 0.5);
//! assert_eq!(0.0_f32.lerp(10.0, 0.25), 2.5);
//! ```

use std::f32::consts::{FRAC_PI_2, PI};
use std::time::{Duration, Instant};
use gpui::{App, ElementId, Hsla, Rgba, Window};

/// Standard easing curves used across PleasantUI control transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PleasantEasing {
    Linear,
    EaseIn,
    #[default]
    EaseOut,
    EaseInOut,
    EaseOutSine,
    EaseInOutSine,
    EaseOutCubic,
    EaseOutExpo,
}

impl PleasantEasing {
    #[inline]
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t,
            Self::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Self::EaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
                }
            }
            Self::EaseOutSine => (t * FRAC_PI_2).sin(),
            Self::EaseInOutSine => -((PI * t).cos() - 1.0) / 2.0,
            Self::EaseOutCubic => 1.0 - (1.0 - t).powi(3),
            Self::EaseOutExpo => {
                const K: f32 = 7.0;
                (1.0 - (-K * t).exp()) / (1.0 - (-K).exp())
            }
        }
    }
}

/// Trait for visual values that interpolate smoothly between animation frames.
pub trait Lerp: Copy + PartialEq {
    /// Returns `true` when this value is valid for interpolation (e.g. finite floats).
    #[inline]
    fn is_valid(self) -> bool {
        true
    }

    /// Interpolates linearly from `self` toward `target` at normalized fraction `t` (`0.0..=1.0`).
    fn lerp(self, target: Self, t: f32) -> Self;
}

impl Lerp for f32 {
    #[inline]
    fn is_valid(self) -> bool {
        self.is_finite()
    }

    #[inline]
    fn lerp(self, target: Self, t: f32) -> Self {
        self + (target - self) * t
    }
}

impl Lerp for Rgba {
    #[inline]
    fn is_valid(self) -> bool {
        self.r.is_finite() && self.g.is_finite() && self.b.is_finite() && self.a.is_finite()
    }

    #[inline]
    fn lerp(self, target: Self, t: f32) -> Self {
        Self {
            r: self.r.lerp(target.r, t),
            g: self.g.lerp(target.g, t),
            b: self.b.lerp(target.b, t),
            a: self.a.lerp(target.a, t),
        }
    }
}

impl Lerp for Hsla {
    #[inline]
    fn is_valid(self) -> bool {
        self.h.is_finite() && self.s.is_finite() && self.l.is_finite() && self.a.is_finite()
    }

    #[inline]
    fn lerp(self, target: Self, t: f32) -> Self {
        crate::utils::color::lerp_color(self, target, t)
    }
}

/// Stateful value transition tracker evaluated inside render passes.
#[derive(Debug, Clone)]
pub struct PleasantTransition<T: Lerp> {
    from: T,
    to: T,
    started_at: Option<Instant>,
    duration: Duration,
    easing: PleasantEasing,
}

impl<T: Lerp> PleasantTransition<T> {
    pub fn new(initial: T, duration: Duration) -> Self {
        Self {
            from: initial,
            to: initial,
            started_at: None,
            duration,
            easing: PleasantEasing::default()
        }
    }

    pub fn with_easing(mut self, easing: PleasantEasing) -> Self {
        self.easing = easing;
        self
    }

    pub fn set_easing(&mut self, easing: PleasantEasing) {
        self.easing = easing;
    }

    pub fn evaluate(&mut self, target: T, window: &mut Window) -> T {
        self.evaluate_with_duration(target, self.duration, window)
    }

    pub fn evaluate_with_duration(
        &mut self,
        target: T,
        duration: Duration,
        window: &mut Window,
    ) -> T {
        self.evaluate_with(target, duration, self.easing, window)
    }

    pub fn evaluate_with(
        &mut self,
        target: T,
        duration: Duration,
        easing: PleasantEasing,
        window: &mut Window,
    ) -> T {
        if !target.is_valid() {
            return self.to;
        }

        let now = Instant::now();

        if target != self.to {
            self.from = self.sample(now);
            self.to = target;
            self.duration = duration;
            self.easing = easing;
            self.started_at = Some(now);
        }

        let Some(start) = self.started_at else {
            return self.to;
        };

        let elapsed = now.saturating_duration_since(start);
        if elapsed >= self.duration {
            self.from = self.to;
            self.started_at = None;
            return self.to;
        }

        window.request_animation_frame();
        self.sample(now)
    }

    fn sample(&self, now: Instant) -> T {
        let Some(start) = self.started_at else {
            return self.to;
        };
        if self.duration.is_zero() {
            return self.to;
        }
        let raw_t = (now.saturating_duration_since(start).as_secs_f32()
            / self.duration.as_secs_f32())
            .clamp(0.0, 1.0);
        let eased = self.easing.apply(raw_t);
        self.from.lerp(self.to, eased)
    }
}

/// Duration and easing curve specification for a one-way transition.
#[derive(Debug, Clone, Copy)]
pub struct TransitionSpec {
    pub duration: Duration,
    pub easing: PleasantEasing,
}

impl TransitionSpec {
    pub const fn new(duration: Duration) -> Self {
        Self {
            duration,
            easing: PleasantEasing::EaseOut,
        }
    }

    pub const fn with_easing(mut self, easing: PleasantEasing) -> Self {
        self.easing = easing;
        self
    }

    pub fn with_reverse(self, exit: impl Into<TransitionSpec>) -> DirectionalSpec {
        DirectionalSpec {
            enter: self,
            exit: exit.into(),
        }
    }
}

impl From<Duration> for TransitionSpec {
    fn from(duration: Duration) -> Self {
        Self {
            duration,
            easing: PleasantEasing::default(),
        }
    }
}

impl From<(Duration, PleasantEasing)> for TransitionSpec {
    fn from((duration, easing): (Duration, PleasantEasing)) -> Self {
        Self { duration, easing }
    }
}

/// Evaluates a keyed transition toward `target` during element rendering.
pub fn use_transition_from<T: Lerp + 'static>(
    id: impl Into<ElementId>,
    initial: T,
    target: T,
    spec: impl Into<TransitionSpec>,
    window: &mut Window,
    cx: &mut App,
) -> T {
    let spec = spec.into();
    let state = window.use_keyed_state(id.into(), cx, |_, _| {
        PleasantTransition::new(initial, spec.duration).with_easing(spec.easing)
    });

    state.update(cx, |transition, _| {
        transition.evaluate_with(target, spec.duration, spec.easing, window)
    })
}

pub fn use_transition<T: Lerp + 'static>(
    id: impl Into<ElementId>,
    target: T,
    spec: impl Into<TransitionSpec>,
    window: &mut Window,
    cx: &mut App,
) -> T {
    use_transition_from(id, target, target, spec, window, cx)
}

/// Asymmetric enter/exit [`TransitionSpec`] pair for boolean toggles.
#[derive(Debug, Clone, Copy)]
pub struct DirectionalSpec {
    pub enter: TransitionSpec,
    pub exit: TransitionSpec,
}

impl From<Duration> for DirectionalSpec {
    fn from(duration: Duration) -> Self {
        let spec = TransitionSpec::from(duration);
        Self { enter: spec, exit: spec }
    }
}

impl From<(Duration, PleasantEasing)> for DirectionalSpec {
    fn from(pair: (Duration, PleasantEasing)) -> Self {
        let spec = TransitionSpec::from(pair);
        Self { enter: spec, exit: spec }
    }
}

impl From<TransitionSpec> for DirectionalSpec {
    fn from(spec: TransitionSpec) -> Self {
        Self { enter: spec, exit: spec }
    }
}

/// Keyed boolean transition returning an eased `0.0..=1.0` progress scalar.
pub fn use_bool_transition(
    id: impl Into<ElementId>,
    active: bool,
    spec: impl Into<DirectionalSpec>,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    use_bool_transition_from(id, active, active, spec, window, cx)
}

pub fn use_bool_transition_from(
    id: impl Into<ElementId>,
    initial: bool,
    active: bool,
    spec: impl Into<DirectionalSpec>,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let spec = spec.into();
    let current = if active { spec.enter } else { spec.exit };
    let initial_val = if initial { 1.0_f32 } else { 0.0_f32 };
    let target_val = if active { 1.0_f32 } else { 0.0_f32 };
    use_transition_from(id, initial_val, target_val, current, window, cx)
}