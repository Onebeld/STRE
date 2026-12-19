//! Internal rotation angle quantization and device-pixel alignment helpers for views.

use gpui::{point, px, size, Bounds, Pixels, Radians, Length, DefiniteLength};

pub(crate) fn quantize_angle(rotation: Option<Radians>) -> u16 {
    let Some(rad) = rotation else {
        return 0;
    };
    if !rad.0.is_finite() {
        return 0;
    }
    let deg = rad.0.to_degrees().rem_euclid(360.0);
    ((deg * 4.0).round() as u32 % 1440) as u16
}

pub(crate) fn rotated_aabb_size(w: f32, h: f32, angle_qdeg: u16) -> (f32, f32) {
    if angle_qdeg == 0 {
        return (w, h);
    }
    let rad = (angle_qdeg as f32 * 0.25).to_radians();
    let cos = rad.cos().abs();
    let sin = rad.sin().abs();
    (w * cos + h * sin, w * sin + h * cos)
}

pub(crate) fn centered_bounds(
    base: Bounds<Pixels>,
    target_w: f32,
    target_h: f32,
) -> Bounds<Pixels> {
    let cx = base.origin.x + base.size.width * 0.5;
    let cy = base.origin.y + base.size.height * 0.5;
    Bounds::new(
        point(cx - px(target_w * 0.5), cy - px(target_h * 0.5)),
        size(px(target_w), px(target_h)),
    )
}

#[inline]
pub(crate) fn snap_px(value: f32, scale: f32) -> f32 {
    (value * scale).round() / scale
}

pub(crate) fn snap_length_to_device_pixels(len: Length, rem_size: Pixels, scale: f32) -> Length {
    match len {
        Length::Definite(DefiniteLength::Absolute(abs)) => {
            let p = f32::from(abs.to_pixels(rem_size));
            if p > 0.0 {
                px((p * scale).round().max(1.0) / scale).into()
            } else {
                len
            }
        }
        other => other,
    }
}

pub(crate) fn snap_bounds_to_device_pixels(
    base: Bounds<Pixels>,
    pix_w: u32,
    pix_h: u32,
    scale: f32,
) -> Bounds<Pixels> {
    let cx_px = (f32::from(base.origin.x) + f32::from(base.size.width) * 0.5) * scale;
    let cy_px = (f32::from(base.origin.y) + f32::from(base.size.height) * 0.5) * scale;

    let origin_x_px = (cx_px - pix_w as f32 * 0.5).round();
    let origin_y_px = (cy_px - pix_h as f32 * 0.5).round();

    Bounds::new(
        point(px(origin_x_px / scale), px(origin_y_px / scale)),
        size(px(pix_w as f32 / scale), px(pix_h as f32 / scale)),
    )
}