use gpui_base::input::InputState;
use gpui::*;
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::overlay::content_dialog::{ContentDialog, DialogHandle, DialogResultFuture};
use pleasant_gpui::controls::text_box::PleasantTextBox;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::rem_scale::spx;

#[derive(Debug, Clone)]
pub struct ExportData {
    pub path: String,
}

struct ExportView {
    path_input: Entity<InputState>,
    handle: DialogHandle<ExportData>,
}

impl ExportView {
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.path_input.read(cx).value().trim().to_string();

        self.handle.close(ExportData { path }, window, cx);
    }
}

impl Render for ExportView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .p(spx(20.0))
                    .flex()
                    .flex_col()
                    .gap(spx(14.0))
                    .child(
                        div()
                            .text_size(spx(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Новый проект"),
                    )
                    .child(
                        PleasantTextBox::new("dlg-project-path", &self.path_input)
                            .label("Папка")
                            .clearable(true),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(spx(72.0))
                    .px(spx(20.0))
                    .bg(theme.colors.background_color_2())
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(spx(10.0))
                    .child(
                        PleasantButton::new("dlg-cancel")
                            .label("Отмена")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.handle.dismiss(window, cx);
                            })),
                    )
                    .child(
                        PleasantButton::new("dlg-create")
                            .accent()
                            .label("Экспорт")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.submit(window, cx);
                            })),
                    ),
            )
    }
}

pub fn show_export_dialog(
    window: &mut Window,
    cx: &mut App,
) -> DialogResultFuture<ExportData> {
    let path_input = cx.new(|cx| InputState::new(window, cx).placeholder("C:\\Projects"));
    let initial_focus = path_input.focus_handle(cx);

    ContentDialog::<ExportData>::new()
        .min_width(px(420.0))
        .initial_focus(initial_focus)
        .content_view(move |handle, _window, cx| {
            cx.new(|_| ExportView {
                path_input,
                handle,
            })
        })
        .show(window, cx)
}