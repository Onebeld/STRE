//! Internal bounding-box geometry helpers (padding and border inset calculations).

use gpui::{point, Bounds, Pixels, Size, Style, size, px};

pub(crate) fn size_approx_eq(a: Size<Pixels>, b: Size<Pixels>, eps: f32) -> bool {
    (f32::from(a.width) - f32::from(b.width)).abs() <= eps
        && (f32::from(a.height) - f32::from(b.height)).abs() <= eps
}

pub(crate) fn bounds_approx_eq(a: Bounds<Pixels>, b: Bounds<Pixels>, eps: f32) -> bool {
    (f32::from(a.origin.x) - f32::from(b.origin.x)).abs() <= eps
        && (f32::from(a.origin.y) - f32::from(b.origin.y)).abs() <= eps
        && size_approx_eq(a.size, b.size, eps)
}

pub(crate) fn content_bounds(bounds: Bounds<Pixels>, style: &Style, rem_size: Pixels) -> Bounds<Pixels> {
    let parent_w = bounds.size.width.into();
    let parent_h = bounds.size.height.into();

    let left = style.border_widths.left.to_pixels(rem_size)
        + style.padding.left.to_pixels(parent_w, rem_size);
    let right = style.border_widths.right.to_pixels(rem_size)
        + style.padding.right.to_pixels(parent_w, rem_size);
    let top = style.border_widths.top.to_pixels(rem_size)
        + style.padding.top.to_pixels(parent_h, rem_size);
    let bottom = style.border_widths.bottom.to_pixels(rem_size)
        + style.padding.bottom.to_pixels(parent_h, rem_size);

    Bounds::new(
        point(bounds.origin.x + left, bounds.origin.y + top),
        size(
            (bounds.size.width - left - right).max(px(0.0)),
            (bounds.size.height - top - bottom).max(px(0.0)),
        ),
    )
}