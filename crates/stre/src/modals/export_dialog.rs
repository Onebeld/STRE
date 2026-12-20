use gpui_base::input::InputState;
use gpui::*;
use gpui_base::{h_flex, StyledExt};
use rust_i18n::t;
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::overlay::content_dialog::{ContentDialog, DialogHandle, DialogResultFuture};
use pleasant_gpui::controls::text_box::PleasantTextBox;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::rem_scale::spx;
use pleasant_gpui::utils::style::ResolvedCorners;
use crate::common::define_path::locate_sims4;

#[derive(Debug, Clone)]
pub struct ExportData {
    pub path: String,
}

struct ExportView {
    path_input: Entity<InputState>,
    handle: DialogHandle<ExportData>,
}

impl ExportView {
    fn open_folder_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SharedString::from(t!("system.select-folder")))
        });

        let window_handle = window.window_handle();

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                if let Some(folder_path) = paths.into_iter().next() {
                    let path_str = folder_path.to_string_lossy().to_string();

                    window_handle.update(cx, |_, window, cx| {
                        this.update(cx, |view, cx| {
                            view.path_input.update(cx, |state, cx| {
                                state.set_value(path_str, window, cx);
                            })
                        })
                            .ok();
                    })
                    .ok();
                }
            }
        })
        .detach();
    }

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
                            .child(t!("home.extract-tunings")),
                    )
                    .child(
                        PleasantTextBox::new("dlg-project-path", &self.path_input)
                            .label(t!("home.export-dialog.input"))
                            .clearable(true),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .h(spx(100.0))
                    .px(spx(20.0))
                    .bg(theme.colors.background_color_2())
                    .flex_1()
                    .items_center()
                    .gap(spx(10.0))
                    .child(
                        PleasantButton::new("dlg-cancel")
                            .label(t!("system.cancel"))
                            .flex_1()
                            .w_auto()
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.handle.dismiss(window, cx);
                            })),
                    )
                    .child(
                        PleasantButton::new("dlg-create")
                            .accent()
                            .flex_1()
                            .w_auto()
                            .label(t!("home.export-dialog.extract"))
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
    
    if let Some(path) = locate_sims4() {
        let path_str = path.to_string_lossy().to_string();
        
        path_input.update(cx, |state, cx| {
            state.set_value(path_str, window, cx);
        })
    }

    ContentDialog::<ExportData>::new()
        .min_width(spx(420.0))
        .initial_focus(initial_focus)
        .content_view(move |handle, _window, cx| {
            cx.new(|_| ExportView {
                path_input,
                handle,
            })
        })
        .show(window, cx)
}