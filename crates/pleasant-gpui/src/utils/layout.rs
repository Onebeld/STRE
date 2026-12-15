use gpui::*;

#[inline]
pub fn v_stack() -> Div {
    div().flex().flex_col().min_w_0().min_h_0()
}

#[inline]
pub fn h_stack() -> Div {
    div().flex().flex_row().items_center().min_w_0().min_h_0()
}

#[inline]
pub fn wrap_row() -> Div {
    div().flex().flex_row().flex_wrap().min_w_0()
}

#[inline]
pub fn center() -> Div {
    div().flex().items_center().justify_center()
}

#[inline]
pub fn spacer() -> Div {
    div().flex_1()
}

#[inline]
pub fn overlay_fill() -> Div {
    div().absolute().inset_0().size_full()
}

#[inline]
pub fn h_gap(width: impl Into<Length> + std::clone::Clone) -> Div {
    div().w(width).flex_shrink_0()
}

#[inline]
pub fn v_gap(height: impl Into<Length> + std::clone::Clone) -> Div {
    div().h(height).flex_shrink_0()
}