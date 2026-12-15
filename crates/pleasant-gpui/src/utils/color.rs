use gpui::{rgb, Hsla, Rgba};
use crate::theme::ThemeColors;
use crate::utils::interactive::PointerState;

impl ThemeColors {
    pub fn control_bg(&self, pointer: PointerState) -> Rgba {
        if pointer.pressed {
            self.control_color_3()
        } else if pointer.hovered {
            self.control_color_2()
        } else {
            self.control_color_1()
        }
    }
}

pub trait ColorExt {
    fn with_alpha(self, alpha: f32) -> Self;
    fn contrast_foreground(self) -> Hsla;
}

impl ColorExt for Rgba {
    #[inline]
    fn with_alpha(mut self, alpha: f32) -> Self {
        self.a = alpha;
        self
    }

    #[inline]
    fn contrast_foreground(self) -> Hsla {
        let luminance = 0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b;
        if luminance > 155.0 / 255.0 {
            rgb(0x111827).into()
        } else {
            rgb(0xffffff).into()
        }
    }
}

pub fn unpack_rgb(hex: u32) -> (f32, f32, f32) {
    (
        ((hex >> 16) & 0xff) as f32,
        ((hex >> 8) & 0xff) as f32,
        (hex & 0xff) as f32,
    )
}

pub fn pack_rgb(r: f32, g: f32, b: f32) -> u32 {
    let r = r.clamp(0.0, 255.0).round() as u32;
    let g = g.clamp(0.0, 255.0).round() as u32;
    let b = b.clamp(0.0, 255.0).round() as u32;
    (r << 16) | (g << 8) | b
}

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