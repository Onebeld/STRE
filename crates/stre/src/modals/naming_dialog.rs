use std::cell::RefCell;
use std::rc::Rc;
use engine::dbpf::converter::NamingConvention;
use gpui::*;
use gpui_base::v_flex;
use pleasant_gpui::controls::check_box::PleasantCheckBox;
use pleasant_gpui::controls::overlay::content_dialog::{
    ContentDialog, DialogHandle, DialogResultFuture,
};
use pleasant_gpui::controls::radio_button::PleasantRadioButton;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::rem_scale::spx;
use rust_i18n::t;
use crate::helpers::ui::dialog_confirm_footer;

const CONVENTIONS: [NamingConvention; 5] = [
    NamingConvention::TgiOnly,
    NamingConvention::TgiName,
    NamingConvention::NameOnly,
    NamingConvention::Native,
    NamingConvention::S4PeAsmJazz,
];

#[derive(Debug, Clone, Copy)]
pub struct NamingChoice {
    pub convention: NamingConvention,
    pub remember: bool,
}

struct NamingDialogView {
    resource_type: u32,
    instance: u64,
    resource_name: String,
    selected: NamingConvention,
    remember: bool,
    handle: DialogHandle<NamingChoice>,
}

impl NamingDialogView {
    fn convention_label(convention: NamingConvention) -> SharedString {
        match convention {
            NamingConvention::TgiOnly => t!("tuning-search.naming-dialog.tgi-only").into(),
            NamingConvention::TgiName => t!("tuning-search.naming-dialog.tgi-name").into(),
            NamingConvention::NameOnly => t!("tuning-search.naming-dialog.name-only").into(),
            NamingConvention::Native => t!("tuning-search.naming-dialog.native").into(),
            NamingConvention::S4PeAsmJazz => t!("tuning-search.naming-dialog.s4pe-asm-jazz").into(),
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.handle.close(
            NamingChoice {
                convention: self.selected,
                remember: self.remember,
            },
            window,
            cx,
        );
    }
}

impl Render for NamingDialogView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let text_secondary = theme.colors.text_color_2();
        let view = cx.entity().downgrade();

        div()
            .size_full()
            .p(spx(20.0))
            .flex()
            .flex_col()
            .gap(spx(14.0))
            .child(
                div()
                    .text_size(spx(18.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("tuning-search.naming-dialog.title")),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap(spx(10.0))
                    .children(CONVENTIONS.iter().enumerate().map(|(idx, &conv)| {
                        let preview = conv.format_filename(
                            self.resource_type,
                            self.instance,
                            &self.resource_name,
                        );
                        let label = Self::convention_label(conv);

                        PleasantRadioButton::new(("naming-opt", idx))
                            .checked(self.selected == conv)
                            .content(
                                v_flex()
                                    .gap(spx(2.0))
                                    .child(
                                        div()
                                            .text_size(spx(13.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(label),
                                    )
                                    .child(
                                        div()
                                            .text_size(spx(11.0))
                                            .text_color(text_secondary)
                                            .truncate()
                                            .child(preview),
                                    ),
                            )
                            .on_select({
                                let view = view.clone();
                                move |_window, cx| {
                                    let _ = view.update(cx, |this, cx| {
                                        this.selected = conv;
                                        cx.notify();
                                    });
                                }
                            })
                    })),
            )
            .child(
                PleasantCheckBox::new("dlg-remember-naming")
                    .checked(Some(self.remember))
                    .label(t!("tuning-search.naming-dialog.remember"))
                    .on_change(cx.listener(|this, next: &Option<bool>, _window, cx| {
                        this.remember = next.unwrap_or(false);
                        cx.notify();
                    })),
            )
    }
}

pub fn show_naming_dialog(
    resource_type: u32,
    instance: u64,
    resource_name: String,
    window: &mut Window,
    cx: &mut App,
) -> DialogResultFuture<NamingChoice> {
    let view_slot: Rc<RefCell<Option<WeakEntity<NamingDialogView>>>> = Rc::new(RefCell::new(None));
    let slot_content = Rc::clone(&view_slot);

    ContentDialog::<NamingChoice>::new()
        .min_width(spx(500.0))
        .max_width(spx(640.0))
        .content_view(move |handle, _window, cx| {
            let entity = cx.new(|_| NamingDialogView {
                resource_type,
                instance,
                resource_name,
                selected: NamingConvention::TgiName,
                remember: false,
                handle,
            });
            *slot_content.borrow_mut() = Some(entity.downgrade());
            entity
        })
        .bottom_panel_height(spx(72.0))
        .bottom_panel(move |handle, _window, _cx| {
            let cancel_handle = handle.clone();
            let slot = Rc::clone(&view_slot);
            dialog_confirm_footer(
                "dlg-naming-cancel",
                "dlg-naming-confirm",
                t!("tuning-search.naming-dialog.confirm"),
                move |_, window, cx| cancel_handle.dismiss(window, cx),
                move |_, window, cx| {
                    if let Some(view) = slot.borrow().as_ref().and_then(WeakEntity::upgrade) {
                        view.update(cx, |v, cx| v.submit(window, cx));
                    }
                },
            )
        })
        .show(window, cx)
}
