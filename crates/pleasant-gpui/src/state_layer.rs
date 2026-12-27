//! Adaptive interaction State Layers for control surfaces.
//!
//! A [`StateLayer`] computes a translucent darkening (black) or lightening (white) overlay
//! based on the perceived luminance of the composited base surface, eliminating the need
//! for separate theme tokens per interaction state (`Rest`, `Hover`, `Selected`, `Pressed`).

use gpui::{div, Div, ParentElement, Rgba, Styled};

use crate::utils::color::{composite_over, is_light_rgba, ColorExt};
use crate::utils::interactive::PointerState;

/// Overlay opacity for the idle/resting state (`0%`).
pub const STATE_REST_OPACITY: f32 = 0.0;
/// Overlay opacity when hovered (`5%`).
pub const STATE_HOVER_OPACITY: f32 = 0.05;
/// Overlay opacity when selected or active (`7%`).
pub const STATE_SELECTED_OPACITY: f32 = 0.07;
/// Overlay opacity when pressed or selected-and-hot (`9%`).
pub const STATE_PRESSED_OPACITY: f32 = 0.09;

/// Interaction state mapped to a [`StateLayer`] opacity coefficient.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ControlState {
    #[default]
    Rest,
    Hover,
    Selected,
    Pressed,
}

impl ControlState {
    /// Resolves a [`ControlState`] from pointer hover/press flags.
    #[inline]
    pub const fn from_pointer(pointer: PointerState) -> Self {
        if pointer.pressed {
            Self::Pressed
        } else if pointer.hovered {
            Self::Hover
        } else {
            Self::Rest
        }
    }

    /// Resolves a [`ControlState`] from both selection status and pointer state.
    #[inline]
    pub const fn from_interaction(selected: bool, pointer: PointerState) -> Self {
        if pointer.pressed || (selected && pointer.hovered) {
            Self::Pressed
        } else if selected {
            Self::Selected
        } else if pointer.hovered {
            Self::Hover
        } else {
            Self::Rest
        }
    }

    /// Returns the State Layer opacity coefficient for this state.
    #[inline]
    pub const fn opacity(self) -> f32 {
        match self {
            Self::Rest => STATE_REST_OPACITY,
            Self::Hover => STATE_HOVER_OPACITY,
            Self::Selected => STATE_SELECTED_OPACITY,
            Self::Pressed => STATE_PRESSED_OPACITY,
        }
    }
}

/// Adaptive overlay layer computed from a control's interaction state and surface luminance.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StateLayer {
    opacity: f32,
}

impl StateLayer {
    /// Creates a [`StateLayer`] using the opacity coefficient for `state`.
    #[inline]
    pub const fn new(state: ControlState) -> Self {
        Self {
            opacity: state.opacity(),
        }
    }

    /// Idle/resting state layer (`0%` opacity).
    #[inline]
    pub const fn rest() -> Self {
        Self::new(ControlState::Rest)
    }

    /// Hovered state layer (`5%` opacity).
    #[inline]
    pub const fn hover() -> Self {
        Self::new(ControlState::Hover)
    }

    /// Selected/active state layer (`7%` opacity).
    #[inline]
    pub const fn selected() -> Self {
        Self::new(ControlState::Selected)
    }

    /// Pressed state layer (`9%` opacity).
    #[inline]
    pub const fn pressed() -> Self {
        Self::new(ControlState::Pressed)
    }

    /// Creates a [`StateLayer`] with an explicit clamped opacity (`0.0..=1.0`).
    #[inline]
    pub const fn from_opacity(opacity: f32) -> Self {
        Self {
            opacity: opacity.clamp(0.0, 1.0),
        }
    }

    /// Creates a [`StateLayer`] from [`PointerState`].
    #[inline]
    pub const fn from_pointer(pointer: PointerState) -> Self {
        Self::new(ControlState::from_pointer(pointer))
    }

    /// Creates a [`StateLayer`] from selection and [`PointerState`].
    #[inline]
    pub const fn from_interaction(selected: bool, pointer: PointerState) -> Self {
        Self::new(ControlState::from_interaction(selected, pointer))
    }

    /// Returns this layer's opacity coefficient (`0.0..=1.0`).
    #[inline]
    pub const fn opacity(self) -> f32 {
        self.opacity
    }

    /// Returns full-alpha black when the composited `base` over `surface` is light,
    /// or full-alpha white when it is dark.
    #[inline]
    pub fn tint_for(base: Rgba, surface: Rgba) -> Rgba {
        let effective = if base.a >= 0.999 {
            base
        } else {
            composite_over(base, surface)
        };
        if is_light_rgba(effective) {
            Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            }
        } else {
            Rgba {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            }
        }
    }

    /// Returns the translucent overlay color for `base` (resolved against `surface`).
    #[inline]
    pub fn overlay_color(self, base: Rgba, surface: Rgba) -> Rgba {
        Self::tint_for(base, surface).with_alpha(self.opacity)
    }

    /// Composites this state layer over `base` using `surface` to resolve light vs. dark polarity.
    #[inline]
    pub fn apply(self, base: Rgba, surface: Rgba) -> Rgba {
        if self.opacity <= 1e-6 {
            return base;
        }
        let overlay = self.overlay_color(base, surface);
        composite_over(overlay, base)
    }

    /// Builds an optional absolute overlay element positioned across its parent container.
    #[inline]
    pub fn overlay_element(self, base: Rgba, surface: Rgba) -> Div {
        div()
            .absolute()
            .inset_0()
            .bg(self.overlay_color(base, surface))
    }
}

/// Convenience extension for appending a [`StateLayer`] overlay child onto containers.
pub trait StateLayerExt: ParentElement + Sized {
    /// Attaches an absolute overlay child for `layer` when its opacity is non-zero.
    fn with_state_layer(self, layer: StateLayer, base: Rgba, surface: Rgba) -> Self {
        if layer.opacity() <= 1e-6 {
            self
        } else {
            self.child(layer.overlay_element(base, surface))
        }
    }
}

impl<E: ParentElement> StateLayerExt for E {}

#[cfg(test)]
mod tests {
    use gpui::rgb;

    use super::*;

    #[test]
    fn opacity_coefficients_match_spec() {
        assert_eq!(ControlState::Rest.opacity(), 0.0);
        assert_eq!(ControlState::Hover.opacity(), 0.05);
        assert_eq!(ControlState::Selected.opacity(), 0.07);
        assert_eq!(ControlState::Pressed.opacity(), 0.09);
    }

    #[test]
    fn light_base_darkens_and_dark_base_lightens() {
        let light_surface = rgb(0xF0F0F0);
        let dark_surface = rgb(0x191919);

        let light_hover = StateLayer::hover().apply(light_surface, light_surface);
        assert!(light_hover.r < light_surface.r);
        assert!(light_hover.g < light_surface.g);
        assert!(light_hover.b < light_surface.b);

        let dark_hover = StateLayer::hover().apply(dark_surface, dark_surface);
        assert!(dark_hover.r > dark_surface.r);
        assert!(dark_hover.g > dark_surface.g);
        assert!(dark_hover.b > dark_surface.b);
    }

    #[test]
    fn translucent_base_uses_surface_polarity() {
        let light_control = gpui::rgba(0x0000000B);
        let light_surface = rgb(0xF0F0F0);
        let overlay = StateLayer::hover().overlay_color(light_control, light_surface);
        assert_eq!(overlay.r, 0.0);
        assert!((overlay.a - 0.05).abs() < 1e-6);

        let dark_control = gpui::rgba(0xFFFFFF0F);
        let dark_surface = rgb(0x191919);
        let dark_overlay = StateLayer::pressed().overlay_color(dark_control, dark_surface);
        assert_eq!(dark_overlay.r, 1.0);
        assert!((dark_overlay.a - 0.09).abs() < 1e-6);
    }

    #[test]
    fn rest_state_preserves_base_color_unchanged() {
        let base = gpui::rgba(0x7DB28A33);
        let surface = rgb(0xCFE6D9);
        assert_eq!(StateLayer::rest().apply(base, surface), base);
    }
}
