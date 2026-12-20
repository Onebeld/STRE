//! Corner-rounding helpers for stacked or grouped control lists.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::utils::controls::grouped_corners;
//! use pleasant_gpui::utils::rem_scale::spx;
//!
//! let middle = grouped_corners(div().rounded(spx(8.0)), 1, 3);
//! # let _ = middle;
//! ```

use gpui::Styled;

/// Adjusts top/bottom corners of item `index` inside a vertically stacked group of `total` items.
pub fn grouped_corners<E: Styled>(el: E, index: usize, total: usize) -> E {
    if total <= 1 {
        el
    } else if index == 0 {
        el.rounded_b_none()
    } else if index + 1 == total {
        el.rounded_t_none()
    } else {
        el.rounded_none()
    }
}