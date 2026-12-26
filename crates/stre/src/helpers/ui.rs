use gpui::*;
use gpui_base::input::InputState;
use gpui_base::{h_flex, StyledExt};
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::overlay::message_box::{MessageBox, MessageBoxButton};
use pleasant_gpui::controls::text_box::PleasantTextBox;
use pleasant_gpui::controls::tool_tip::TooltipExt;
use pleasant_gpui::icons::PleasantIcon;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::dialogs::dialog_action_row;
use pleasant_gpui::utils::rem_scale::spx;
use rust_i18n::t;
use crate::vectors::AppIcons;

pub fn page_header(
    icon: impl IntoElement,
    title: impl Into<SharedString>,
    on_back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    h_flex()
        .items_center()
        .gap_2()
        .font_semibold()
        .text_2xl()
        .mb_2()
        .child(
            PleasantButton::new("go-back")
                .icon(AppIcons::ARROW_LEFT)
                .size(spx(32.0))
                .on_click(on_back)
                .with_tooltip("go_back_tooltip", t!("pleasant_gpui.common.back"), false),
        )
        .child(icon)
        .child(title.into())
}

pub fn search_text_box(
    id: impl Into<ElementId>,
    state: &Entity<InputState>,
    cx: &App,
) -> PleasantTextBox {
    let text_secondary = cx.global::<AppTheme>().colors.text_color_2();
    PleasantTextBox::new(id, state)
        .clearable(true)
        .inner_left(
            PleasantIcon::SEARCH
                .view()
                .size(spx(14.0))
                .ml(spx(8.0))
                .text_color(text_secondary),
        )
}

pub fn show_alert(
    title: impl Into<SharedString>,
    message: impl Into<SharedString>,
    danger: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let mut box_builder = MessageBox::new(title, message)
        .button(MessageBoxButton::ok().text(t!("system.ok")));
    if danger {
        box_builder = box_builder.danger();
    }
    box_builder.open(window, cx, |_, _, _| {});
}

pub fn dialog_confirm_footer(
    cancel_id: impl Into<ElementId>,
    confirm_id: impl Into<ElementId>,
    confirm_label: impl Into<SharedString>,
    on_cancel: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_confirm: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    dialog_action_row([
        PleasantButton::new(cancel_id)
            .label(t!("system.cancel"))
            .flex_1()
            .w_auto()
            .on_click(on_cancel)
            .into_any_element(),
        PleasantButton::new(confirm_id)
            .accent()
            .flex_1()
            .w_auto()
            .label(confirm_label)
            .on_click(on_confirm)
            .into_any_element(),
    ])
    .px(spx(20.0))
}
