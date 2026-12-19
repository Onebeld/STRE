//! Themed UI building blocks: hairline dividers, surface cards, and form rows.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::toggle_switch::PleasantToggleSwitch;
//! use pleasant_gpui::utils::ui::{divider_h, form_row, surface_card};
//!
//! # fn build_card(cx: &App) -> Div {
//! surface_card(cx)
//!     .child(form_row("Enable alerts", PleasantToggleSwitch::new("alerts"), cx))
//!     .child(divider_h(cx))
//! # }
//! ```

use gpui::*;
use crate::constants::CONTROL_CORNER_RADIUS;
use crate::theme::AppTheme;
use crate::utils::rem_scale::{px_to_spx, spx};

/// Horizontal `1px` hairline divider tinted with the theme border color.
pub fn divider_h(cx: &App) -> Div {
    let color = cx.global::<AppTheme>().colors.control_border_color();
    div().w_full().h(spx(1.0)).flex_shrink_0().bg(color)
}

/// Vertical `1px` hairline divider tinted with the theme border color.
pub fn divider_v(cx: &App) -> Div {
    let color = cx.global::<AppTheme>().colors.control_border_color();
    div().h_full().w(spx(1.0)).flex_shrink_0().bg(color)
}

/// Bordered vertical surface card with `16px` padding and rounded corners.
pub fn surface_card(cx: &App) -> Div {
    let theme = cx.global::<AppTheme>();
    div()
        .flex()
        .flex_col()
        .rounded(px_to_spx(CONTROL_CORNER_RADIUS))
        .bg(theme.colors.background_color_2())
        .border_1()
        .border_color(theme.colors.control_border_color())
        .p(spx(16.0))
}

/// Two-column form row with a label on the left and a `control` on the right.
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