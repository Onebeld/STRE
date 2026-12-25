use std::path::{Path, PathBuf};
use std::time::Duration;
use engine::scanning::discover_target_game_packages;
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::input::InputState;
use gpui_base::{h_flex, v_flex, Disableable};
use pleasant_gpui::constants::CONTROL_CORNER_RADIUS;
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::check_box::PleasantCheckBox;
use pleasant_gpui::controls::combo_box::PleasantComboBox;
use pleasant_gpui::controls::overlay::content_dialog::{
    ContentDialog, DialogHandle, DialogResultFuture,
};
use pleasant_gpui::controls::text_box::PleasantTextBox;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::rem_scale::spx;
use pleasant_gpui::utils::style::{CornerRadiusExt, ResolvedCorners};
use rust_i18n::t;
use crate::common::define_path::locate_sims4;
use crate::settings::AppSettings;

#[derive(Debug, Clone)]
pub struct ExportData {
    pub path: PathBuf,
    pub preferred_language: Option<String>,
    pub include_jazz: bool,
}

struct ExportView {
    path_input: Entity<InputState>,
    path_error: Option<SharedString>,
    available_languages: Vec<String>,
    language_labels: Vec<SharedString>,
    selected_language_index: Option<usize>,
    include_jazz: bool,
    scanning_languages: bool,
    last_scanned_path: Option<String>,
    scan_task: Option<Task<()>>,
    _path_sub: Subscription,
    handle: DialogHandle<ExportData>,
}

impl ExportView {
    fn new(
        path_input: Entity<InputState>,
        handle: DialogHandle<ExportData>,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial_path = path_input.read(cx).value().trim().to_string();

        let _path_sub = cx.observe(&path_input, |this, input, cx| {
            let current = input.read(cx).value().trim().to_string();
            if this.last_scanned_path.as_deref() == Some(current.as_str()) {
                return;
            }
            this.path_error = None;
            this.schedule_language_scan(current, true, cx);
        });

        let mut view = Self {
            path_input,
            path_error: None,
            available_languages: Vec::new(),
            language_labels: Vec::new(),
            selected_language_index: None,
            include_jazz: true,
            scanning_languages: false,
            last_scanned_path: None,
            scan_task: None,
            _path_sub,
            handle,
        };

        if !initial_path.is_empty() {
            view.schedule_language_scan(initial_path, false, cx);
        }

        view
    }

    fn schedule_language_scan(
        &mut self,
        raw_path: String,
        debounce: bool,
        cx: &mut Context<Self>,
    ) {
        self.last_scanned_path = Some(raw_path.clone());
        let path = PathBuf::from(&raw_path);

        if raw_path.is_empty() || !path.is_dir() {
            self.scan_task = None;
            self.scanning_languages = false;
            self.available_languages.clear();
            self.language_labels.clear();
            self.selected_language_index = None;
            cx.notify();
            return;
        }

        self.scanning_languages = true;
        cx.notify();

        let app_locale = cx
            .try_global::<AppSettings>()
            .map(|s| s.locale.clone())
            .unwrap_or_else(|| "en".to_string());

        let task = cx.spawn(async move |this, cx| {
            if debounce {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
            }

            let scan_path = path.clone();
            let discovered = cx
                .background_executor()
                .spawn(async move { discover_target_game_packages(&scan_path, None) })
                .await;

            let _ = this.update(cx, |view, cx| {
                if view.last_scanned_path.as_deref() != Some(raw_path.as_str()) {
                    return;
                }

                view.scanning_languages = false;
                match discovered {
                    Ok(filtered) => {
                        let prev_selected = view
                            .selected_language_index
                            .and_then(|idx| view.available_languages.get(idx))
                            .cloned();

                        view.available_languages = filtered.available_languages;
                        view.language_labels = view
                            .available_languages
                            .iter()
                            .map(|lang| {
                                SharedString::from(
                                    lang.strip_prefix("Strings_")
                                        .unwrap_or(lang.as_str())
                                        .to_string(),
                                )
                            })
                            .collect();

                        view.selected_language_index = pick_default_language_index(
                            &view.available_languages,
                            prev_selected.as_deref(),
                            &app_locale,
                        );
                    }
                    Err(err) => {
                        log::warn!("Failed to scan game languages in '{}': {}", path.display(), err);
                        view.available_languages.clear();
                        view.language_labels.clear();
                        view.selected_language_index = None;
                    }
                }
                cx.notify();
            });
        });

        self.scan_task = Some(task);
    }

    fn open_folder_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SharedString::from(t!("system.select-folder"))),
        });

        let window_handle = window.window_handle();

        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(folder_path) = paths.into_iter().next()
            {
                let path_str = folder_path.to_string_lossy().to_string();

                let _ = window_handle.update(cx, |_, window, cx| {
                    let _ = this.update(cx, |view, cx| {
                        view.path_error = None;
                        view.path_input.update(cx, |state, cx| {
                            state.set_value(path_str.clone(), window, cx);
                        });
                        view.schedule_language_scan(path_str, false, cx);
                    });
                });
            }
        })
        .detach();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw_path = self.path_input.read(cx).value().trim().to_string();
        let path = PathBuf::from(&raw_path);

        if raw_path.is_empty() || !Path::new(&path).is_dir() {
            self.path_error = Some(SharedString::from(t!("home.export-dialog.invalid-path")));
            cx.notify();
            return;
        }

        let preferred_language = self
            .selected_language_index
            .and_then(|idx| self.available_languages.get(idx))
            .cloned();

        self.handle.close(
            ExportData {
                path,
                preferred_language,
                include_jazz: self.include_jazz,
            },
            window,
            cx,
        );
    }
}

fn pick_default_language_index(
    available: &[String],
    prev_selected: Option<&str>,
    app_locale: &str,
) -> Option<usize> {
    if available.is_empty() {
        return None;
    }

    if let Some(prev) = prev_selected
        && let Some(idx) = available.iter().position(|lang| lang.eq_ignore_ascii_case(prev))
    {
        return Some(idx);
    }

    let preferred_by_locale = match app_locale {
        "ru" => "Strings_RUS_RU",
        _ => "Strings_ENG_US",
    };

    available
        .iter()
        .position(|lang| lang.eq_ignore_ascii_case(preferred_by_locale))
        .or(Some(0))
}

impl Render for ExportView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let text_secondary = theme.colors.text_color_2();
        let footer_corners = ResolvedCorners::uniform(CONTROL_CORNER_RADIUS)
            .inset(px(1.0), window.rem_size())
            .bottom_only();

        let lang_placeholder = if self.scanning_languages {
            SharedString::from(t!("home.export-dialog.scanning-languages"))
        } else {
            SharedString::from(t!("home.export-dialog.no-languages"))
        };

        let on_language_change = cx.listener(|this, index: &usize, _window, cx| {
            this.selected_language_index = Some(*index);
            cx.notify();
        });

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
                        h_flex()
                            .w_full()
                            .items_end()
                            .gap(spx(8.0))
                            .child(
                                PleasantTextBox::new("dlg-project-path", &self.path_input)
                                    .label(t!("home.export-dialog.input"))
                                    .clearable(true)
                                    .flex_1()
                                    .when_some(self.path_error.clone(), |tb, err| tb.error(err)),
                            )
                            .child(
                                PleasantButton::new("dlg-browse")
                                    .label(t!("system.browse"))
                                    .h(spx(32.0))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_folder_dialog(window, cx);
                                    })),
                            ),
                    )
                    .child(
                        v_flex()
                            .w_full()
                            .gap(spx(4.0))
                            .child(
                                div()
                                    .pl(spx(2.0))
                                    .text_size(spx(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(text_secondary)
                                    .child(t!("home.export-dialog.language")),
                            )
                            .child(
                                PleasantComboBox::new("dlg-language-selector")
                                    .w_full()
                                    .max_drop_down_height(spx(240.0))
                                    .disabled(
                                        self.available_languages.is_empty()
                                            || self.scanning_languages,
                                    )
                                    .placeholder(lang_placeholder)
                                    .selected_index(self.selected_language_index)
                                    .items(self.language_labels.iter().cloned())
                                    .on_change(move |index, window, cx| {
                                        on_language_change(&index, window, cx);
                                    }),
                            ),
                    )
                    .child(
                        PleasantCheckBox::new("dlg-include-jazz")
                            .checked(Some(self.include_jazz))
                            .label(t!("home.export-dialog.include-jazz"))
                            .on_change(cx.listener(|this, next: &Option<bool>, _window, cx| {
                                this.include_jazz = next.unwrap_or(false);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .h(spx(72.0))
                    .px(spx(20.0))
                    .bg(theme.colors.background_color_2())
                    .adapt_corners(footer_corners)
                    .flex_shrink_0()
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
    initial_path: Option<PathBuf>,
    window: &mut Window,
    cx: &mut App,
) -> DialogResultFuture<ExportData> {
    let placeholder = t!("home.export-dialog.placeholder").to_string();
    let path_input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
    let initial_focus = path_input.focus_handle(cx);

    if let Some(path) = initial_path.or_else(locate_sims4) {
        let path_str = path.to_string_lossy().to_string();

        path_input.update(cx, |state, cx| {
            state.set_value(path_str, window, cx);
        });
    }

    ContentDialog::<ExportData>::new()
        .min_width(spx(460.0))
        .initial_focus(initial_focus)
        .content_view(move |handle, _window, cx| {
            cx.new(|cx| ExportView::new(path_input, handle, cx))
        })
        .show(window, cx)
}
