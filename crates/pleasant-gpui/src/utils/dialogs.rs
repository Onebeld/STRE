//! High-level modal confirmation dialog and footer layout helpers.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::utils::dialogs::confirm_dialog;
//!
//! # fn prompt(window: &mut Window, cx: &mut App) {
//! let _future = confirm_dialog(
//!     "Discard changes?",
//!     "Unsaved edits will be lost.",
//!     "Discard",
//!     "Keep editing",
//!     true,
//!     window,
//!     cx,
//! );
//! # }
//! ```

use gpui::*;
use crate::controls::overlay::content_dialog::DialogResultFuture;
use crate::controls::overlay::message_box::{MessageBox, MessageBoxButton, MessageBoxButtonResult};
use crate::theme::AppTheme;
use crate::utils::rem_scale::spx;

/// Displays a two-button confirmation [`MessageBox`] resolving to the clicked button result.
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

/// Horizontal footer button row suitable for [`ContentDialog::bottom_panel`](crate::controls::overlay::content_dialog::ContentDialog::bottom_panel).
pub fn dialog_action_row(buttons: impl IntoIterator<Item = AnyElement>) -> Div {
    div()
        .w_full()
        .px(spx(15.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(spx(10.0))
        .children(buttons)
}

/// Standard `80px` modal footer action bar containing `buttons`.
pub fn dialog_footer(buttons: impl IntoIterator<Item = AnyElement>, cx: &App) -> Div {
    let bg = cx.global::<AppTheme>().colors.background_color_2();
    dialog_action_row(buttons)
        .h(spx(80.0))
        .flex_shrink_0()
        .bg(bg)
}