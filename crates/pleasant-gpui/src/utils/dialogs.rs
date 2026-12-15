use gpui::*;
use crate::controls::overlay::content_dialog::DialogResultFuture;
use crate::controls::overlay::message_box::{MessageBox, MessageBoxButton, MessageBoxButtonResult};
use crate::theme::AppTheme;
use crate::utils::rem_scale::spx;

pub fn confirm_dialog(
    title: impl Into<SharedString>,
    text: impl Into<SharedString>,
    confirm_label: impl Into<SharedString>,
    cancel_label: impl Into<SharedString>,
    danger: bool,
    window: &mut Window,
    cx: &mut App,
) -> DialogResultFuture<MessageBoxButtonResult> {
    let mut mb = MessageBox::new(title, text).buttons([
        MessageBoxButton::cancel().text(cancel_label),
        MessageBoxButton::new(confirm_label, "Confirm")
            .default(true)
            .is_key_down(true),
    ]);
    if danger {
        mb = mb.danger();
    }
    mb.show(window, cx)
}

pub fn dialog_footer(buttons: impl IntoIterator<Item = AnyElement>, cx: &App) -> Div {
    let bg = cx.global::<AppTheme>().colors.background_color_2();
    div()
        .w_full()
        .h(spx(80.0))
        .flex_shrink_0()
        .bg(bg)
        .px(spx(15.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(spx(10.0))
        .children(buttons)
}