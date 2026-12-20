//! Multi-layer box shadow presets calibrated for popups, cards, and modal dialogs.
//!
//! # Example
//!
//! ```rust
//! use pleasant_gpui::effects::shadow::ShadowPreset;
//!
//! let shadows = ShadowPreset::MEDIUM.into_box_shadows(1.0);
//! assert_eq!(shadows.len(), 1);
//! assert!(ShadowPreset::NONE.into_box_shadows(1.0).is_empty());
//! ```

use gpui::{hsla, point, px, BoxShadow};

/// Single shadow pass definition in a [`ShadowPreset`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowLayer {
    pub alpha: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur_radius: f32,
    pub spread_radius: f32,
}

/// Collection of [`ShadowLayer`] definitions convertible to GPUI [`BoxShadow`] lists.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowPreset(pub &'static [ShadowLayer]);

impl ShadowPreset {
    pub const NONE: Self = Self(&[]);

    pub const SMALL: Self = Self(&[ShadowLayer {
        alpha: 0.14,
        offset_x: 0.0,
        offset_y: 2.0,
        blur_radius: 8.0,
        spread_radius: 0.0,
    }]);

    pub const MEDIUM: Self = Self(&[ShadowLayer {
        alpha: 0.22,
        offset_x: 0.0,
        offset_y: 4.0,
        blur_radius: 16.0,
        spread_radius: 0.0,
    }]);

    pub const MODAL: Self = Self(&[ShadowLayer {
        alpha: 0x6E as f32 / 255.0,
        offset_x: 0.0,
        offset_y: 6.0,
        blur_radius: 60.0,
        spread_radius: 0.0,
    }]);

    pub const LARGE: Self = Self(&[
        ShadowLayer {
            alpha: 0.16,
            offset_x: 0.0,
            offset_y: 4.0,
            blur_radius: 12.0,
            spread_radius: 0.0,
        },
        ShadowLayer {
            alpha: 0.28,
            offset_x: 0.0,
            offset_y: 12.0,
            blur_radius: 32.0,
            spread_radius: 0.0,
        },
    ]);

    /// Scales every shadow layer's alpha by `opacity` and builds a `Vec<BoxShadow>`.
    pub fn into_box_shadows(self, opacity: f32) -> Vec<BoxShadow> {
        self.into_box_shadows_scaled(opacity, 1.0)
    }

    /// Scales every shadow layer's alpha by `opacity` and its geometry by `scale`.
    pub fn into_box_shadows_scaled(self, opacity: f32, scale: f32) -> Vec<BoxShadow> {
        let opacity = opacity.clamp(0.0, 1.0);
        let scale = scale.max(0.01);
        self.0
            .iter()
            .map(|layer| BoxShadow {
                color: hsla(0.0, 0.0, 0.0, layer.alpha * opacity),
                offset: point(px(layer.offset_x * scale), px(layer.offset_y * scale)),
                blur_radius: px(layer.blur_radius * scale),
                spread_radius: px(layer.spread_radius * scale),
                inset: false,
            })
            .collect()
    }
}