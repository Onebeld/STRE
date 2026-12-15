use gpui::*;
use crate::constants::CONTROL_CORNER_RADIUS;
use crate::theme::AppTheme;
use crate::utils::rem_scale::spx;

pub fn divider_h(cx: &App) -> Div {
    let color = cx.global::<AppTheme>().colors.control_border_color();
    div().w_full().h(spx(1.0)).flex_shrink_0().bg(color)
}

pub fn divider_v(cx: &App) -> Div {
    let color = cx.global::<AppTheme>().colors.control_border_color();
    div().h_full().w(px(1.0)).flex_shrink_0().bg(color)
}

pub fn surface_card(cx: &App) -> Div {
    let theme = cx.global::<AppTheme>();
    div()
        .flex()
        .flex_col()
        .rounded(CONTROL_CORNER_RADIUS)
        .bg(theme.colors.background_color_2())
        .border_1()
        .border_color(theme.colors.control_border_color())
        .p(spx(16.0))
}

pub fn form_row(
    label: impl Into<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    let color = cx.global::<AppTheme>().colors.text_color_1();
    div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(spx(12.0))
        .child(div().text_color(color).child(label.into()))
        .child(control)
}