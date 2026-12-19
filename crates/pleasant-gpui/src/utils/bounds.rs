//! Internal bounding-box geometry helpers (padding and border inset calculations).

use gpui::{point, Bounds, Pixels, Style, size, px};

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