//! Color contrast selection, alpha adjustment, RGB packing, and linear interpolation.
//!
//! # Example
//!
//! ```rust
//! use pleasant_gpui::utils::color::{pack_rgb, unpack_rgb};
//!
//! let hex = pack_rgb(37.0, 99.0, 235.0);
//! assert_eq!(hex, 0x2563EB);
//! assert_eq!(unpack_rgb(hex), (37.0, 99.0, 235.0));
//! ```

use gpui::{rgb, Hsla, Rgba};

/// Computes perceived relative luminance (`0.0..=1.0`) for an [`Rgba`] color.
#[inline]
pub fn relative_luminance(color: Rgba) -> f32 {
    0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
}

/// Returns `true` when `color` is light enough to require dark foreground text.
#[inline]
pub fn is_light_rgba(color: Rgba) -> bool {
    relative_luminance(color) > 155.0 / 255.0
}

/// Selects dark or white foreground contrast color based on relative luminance of `bg`.
#[inline]
pub fn contrast_rgba(bg: Rgba) -> Rgba {
    if is_light_rgba(bg) {
        rgb(0x111827)
    } else {
        rgb(0xffffff)
    }
}

/// Ergonomic alpha and accessible contrast helpers for `Rgba` and `Hsla`.
pub trait ColorExt: Sized {
    /// Returns a copy with alpha replaced by `alpha`.
    fn with_alpha(self, alpha: f32) -> Self;
    /// Returns a copy with alpha multiplied by `factor`.
    fn multiply_alpha(self, factor: f32) -> Self;
    /// Chooses dark or light text color contrasting with `self`.
    fn contrast_foreground(self) -> Hsla;
}

impl ColorExt for Rgba {
    #[inline]
    fn with_alpha(mut self, alpha: f32) -> Self {
        self.a = alpha;
        self
    }

    #[inline]
    fn multiply_alpha(mut self, factor: f32) -> Self {
        self.a *= factor;
        self
    }

    #[inline]
    fn contrast_foreground(self) -> Hsla {
        contrast_rgba(self).into()
    }
}

impl ColorExt for Hsla {
    #[inline]
    fn with_alpha(mut self, alpha: f32) -> Self {
        self.a = alpha;
        self
    }

    #[inline]
    fn multiply_alpha(mut self, factor: f32) -> Self {
        self.a *= factor;
        self
    }

    #[inline]
    fn contrast_foreground(self) -> Hsla {
        contrast_rgba(Rgba::from(self)).into()
    }
}

/// Unpacks a `0xRRGGBB` integer into `(r, g, b)` floats (`0.0..=255.0`).
pub fn unpack_rgb(hex: u32) -> (f32, f32, f32) {
    (
        ((hex >> 16) & 0xff) as f32,
        ((hex >> 8) & 0xff) as f32,
        (hex & 0xff) as f32,
    )
}

/// Packs `(r, g, b)` channel values (`0.0..=255.0`) into a `0xRRGGBB` integer.
pub fn pack_rgb(r: f32, g: f32, b: f32) -> u32 {
    let r = r.clamp(0.0, 255.0).round() as u32;
    let g = g.clamp(0.0, 255.0).round() as u32;
    let b = b.clamp(0.0, 255.0).round() as u32;
    (r << 16) | (g << 8) | b
}

/// Linearly interpolates between `from` and `to` in RGBA space by factor `t`.
pub fn lerp_color(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let a = Rgba::from(from);
    let b = Rgba::from(to);

    Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }.into()
}

/// Composites `fg` over `bg` using straight-alpha Porter-Duff source-over blending.
pub fn composite_over(fg: Rgba, bg: Rgba) -> Rgba {
    let fg_a = fg.a.clamp(0.0, 1.0);
    let bg_a = bg.a.clamp(0.0, 1.0);
    let out_a = fg_a + bg_a * (1.0 - fg_a);
    if out_a <= 1e-6 {
        return Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
    }

    let inv_fg_a = 1.0 - fg_a;
    Rgba {
        r: (fg.r * fg_a + bg.r * bg_a * inv_fg_a) / out_a,
        g: (fg.g * fg_a + bg.g * bg_a * inv_fg_a) / out_a,
        b: (fg.b * fg_a + bg.b * bg_a * inv_fg_a) / out_a,
        a: out_a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composite_over_blends_opaque_and_translucent_layers() {
        let white = rgb(0xffffff);
        let dark_overlay = rgb(0x000000).with_alpha(0.1);
        let out = composite_over(dark_overlay, white);
        assert!((out.r - 0.9).abs() < 1e-4);
        assert!((out.g - 0.9).abs() < 1e-4);
        assert!((out.b - 0.9).abs() < 1e-4);
        assert!((out.a - 1.0).abs() < 1e-4);

        let transparent = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
        let over_empty = composite_over(dark_overlay, transparent);
        assert!((over_empty.a - 0.1).abs() < 1e-4);
        assert!(over_empty.r.abs() < 1e-4);
    }

    #[test]
    fn pack_and_unpack_rgb_roundtrip() {
        assert_eq!(unpack_rgb(0x123456), (18.0, 52.0, 86.0));
        assert_eq!(pack_rgb(18.0, 52.0, 86.0), 0x123456);
        assert_eq!(pack_rgb(-10.0, 300.0, 128.4), 0x00FF80);
    }

    #[test]
    fn contrast_foreground_chooses_dark_on_light_and_light_on_dark() {
        assert_eq!(contrast_rgba(rgb(0xffffff)), rgb(0x111827));
        assert_eq!(contrast_rgba(rgb(0x000000)), rgb(0xffffff));
        let white_hsla: Hsla = rgb(0xffffff).into();
        assert_eq!(white_hsla.contrast_foreground(), rgb(0x111827).into());
    }

    #[test]
    fn alpha_helpers_update_alpha_correctly() {
        let base = rgb(0x336699);
        assert!((base.with_alpha(0.4).a - 0.4).abs() < 1e-6);
        assert!((base.with_alpha(0.8).multiply_alpha(0.5).a - 0.4).abs() < 1e-6);
    }

    #[test]
    fn lerp_color_interpolates_endpoints() {
        let a: Hsla = rgb(0x000000).into();
        let b: Hsla = rgb(0xffffff).into();
        let mid = Rgba::from(lerp_color(a, b, 0.5));
        assert!((mid.r - 0.5).abs() < 1e-4);
        assert!((mid.g - 0.5).abs() < 1e-4);
        assert!((mid.b - 0.5).abs() < 1e-4);
    }
}