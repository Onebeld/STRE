use gpui_kit::{Hsla, Rgba};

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