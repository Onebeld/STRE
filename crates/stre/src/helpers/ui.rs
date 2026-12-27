use std::cell::RefCell;
use std::rc::Rc;
use gpui::*;
use gpui_base::input::InputState;
use gpui_base::{h_flex};
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::overlay::content_dialog::{
    ContentDialog, DialogHandle, DialogResultFuture,
};
use pleasant_gpui::controls::overlay::message_box::{MessageBox, MessageBoxButton};
use pleasant_gpui::controls::text_box::PleasantTextBox;
use pleasant_gpui::controls::tool_tip::TooltipExt;
use pleasant_gpui::icons::PleasantIcon;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::dialogs::dialog_action_row;
use pleasant_gpui::utils::rem_scale::spx;
use rust_i18n::t;
use pleasant_gpui::typography::{TextRole, TypographyExt};
use crate::vectors::AppIcons;

pub fn page_header(
    icon: impl IntoElement,
    title: impl Into<SharedString>,
    on_back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    h_flex()
        .items_center()
        .gap_2()
        .text_role(TextRole::Title)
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

pub trait ConfirmDialogView: Render + Sized {
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>);
}

pub struct ConfirmDialogSpec {
    pub min_width: Rems,
    pub max_width: Option<Rems>,
    pub initial_focus: Option<FocusHandle>,
    pub cancel_id: ElementId,
    pub confirm_id: ElementId,
    pub confirm_label: SharedString,
}

pub fn show_confirm_dialog<V: ConfirmDialogView, R: 'static>(
    spec: ConfirmDialogSpec,
    window: &mut Window,
    cx: &mut App,
    build_view: impl FnOnce(DialogHandle<R>, &mut Window, &mut Context<V>) -> V + 'static,
) -> DialogResultFuture<R> {
    let view_slot: Rc<RefCell<Option<WeakEntity<V>>>> = Rc::new(RefCell::new(None));
    let slot_content = Rc::clone(&view_slot);
    let ConfirmDialogSpec {
        min_width,
        max_width,
        initial_focus,
        cancel_id,
        confirm_id,
        confirm_label,
    } = spec;

    let mut dialog = ContentDialog::<R>::new().min_width(min_width);
    if let Some(w) = max_width {
        dialog = dialog.max_width(w);
    }
    if let Some(fh) = initial_focus {
        dialog = dialog.initial_focus(fh);
    }

    dialog
        .content_view(move |handle, window, cx| {
            let entity = cx.new(|cx| build_view(handle, window, cx));
            *slot_content.borrow_mut() = Some(entity.downgrade());
            entity
        })
        .bottom_panel_height(spx(72.0))
        .bottom_panel(move |handle, _window, _cx| {
            let cancel_handle = handle.clone();
            let slot = Rc::clone(&view_slot);
            dialog_confirm_footer(
                cancel_id.clone(),
                confirm_id.clone(),
                confirm_label.clone(),
                move |_, window, cx| cancel_handle.dismiss(window, cx),
                move |_, window, cx| {
                    if let Some(view) = slot.borrow().as_ref().and_then(WeakEntity::upgrade) {
                        view.update(cx, |v, cx| v.confirm(window, cx));
                    }
                },
            )
        })
        .show(window, cx)
}
