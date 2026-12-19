//! Shorthand flex-layout container builders and spacing helpers.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::utils::layout::{h_stack, spacer, v_stack};
//! use pleasant_gpui::utils::rem_scale::spx;
//!
//! let layout = v_stack()
//!     .gap(spx(8.0))
//!     .child(h_stack().child("Left").child(spacer()).child("Right"));
//! # let _ = layout;
//! ```

use gpui::*;

/// Vertical flex column with `min_w_0()` and `min_h_0()`.
#[inline]
pub fn v_stack() -> Div {
    div().flex().flex_col().min_w_0().min_h_0()
}

/// Horizontal flex row centered vertically with `min_w_0()` and `min_h_0()`.
#[inline]
pub fn h_stack() -> Div {
    div().flex().flex_row().items_center().min_w_0().min_h_0()
}

/// Wrapping horizontal flex row (`flex_wrap`).
#[inline]
pub fn wrap_row() -> Div {
    div().flex().flex_row().flex_wrap().min_w_0()
}

/// Flex container centering its children along both axes.
#[inline]
pub fn center() -> Div {
    div().flex().items_center().justify_center()
}

/// Flexible spacer (`flex_1()`) expanding to fill remaining row or column space.
#[inline]
pub fn spacer() -> Div {
    div().flex_1()
}

/// Full-bleed absolutely positioned overlay (`absolute().inset_0().size_full()`).
#[inline]
pub fn overlay_fill() -> Div {
    div().absolute().inset_0().size_full()
}

/// Fixed non-shrinking horizontal spacer of `width`.
#[inline]
pub fn h_gap(width: impl Into<Length> + std::clone::Clone) -> Div {
    div().w(width).flex_shrink_0()
}

/// Fixed non-shrinking vertical spacer of `height`.
#[inline]
pub fn v_gap(height: impl Into<Length> + std::clone::Clone) -> Div {
    div().h(height).flex_shrink_0()
}