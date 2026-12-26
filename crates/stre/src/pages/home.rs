use std::time::Duration;
use gpui::*;
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::overlay::PleasantOverlayHost;
use pleasant_gpui::controls::overlay::message_box::{
    MessageBox, MessageBoxButton, MessageBoxButtonResult,
};
use pleasant_gpui::utils::rem_scale::spx;
use rust_i18n::t;
use crate::common::database::{check_database_status, DatabaseStatus};
use crate::helpers::ui::show_alert;
use crate::modals::export_dialog::show_export_dialog;
use crate::modals::progress_dialog::{show_indexing_progress, TaskOutcome};
use crate::vectors::AppIcons;

pub enum HomeEvent {
    OpenSettings,
    OpenAbout,
    OpenSearch,
}

struct StartupPromptShown;
impl Global for StartupPromptShown {}

pub struct HomePage;

impl EventEmitter<HomeEvent> for HomePage {}

impl HomePage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::schedule_startup_prompt(window, cx);
        Self
    }

    fn schedule_startup_prompt(window: &mut Window, cx: &mut Context<Self>) {
        if cx.has_global::<StartupPromptShown>() {
            return;
        }

        let status = cx
            .try_global::<DatabaseStatus>()
            .cloned()
            .unwrap_or(DatabaseStatus::NotFound);

        let should_prompt = matches!(
            status,
            DatabaseStatus::Ready {
                version_mismatch: true,
                ..
            } | DatabaseStatus::OpenError { .. }
        );

        if !should_prompt {
            return;
        }

        cx.set_global(StartupPromptShown);
        let window_handle = window.window_handle();

        cx.spawn(async move |this, cx| {
            // Wait until PleasantWindow mounts PleasantOverlayHost (bounded retry).
            for _ in 0..30 {
                let host_ready = window_handle
                    .update(cx, |_, window, cx| {
                        PleasantOverlayHost::for_window(window, cx).is_some()
                    })
                    .unwrap_or(false);
                if host_ready {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
            }

            let prompt_future = window_handle
                .update(cx, |_, window, cx| match &status {
                    DatabaseStatus::Ready {
                        version_mismatch: true,
                        db_game_version,
                        current_game_version,
                        ..
                    } => {
                        let unknown = t!("home.startup.version-unknown").to_string();
                        let db_ver = db_game_version.as_deref().unwrap_or(&unknown);
                        let cur_ver = current_game_version.as_deref().unwrap_or(&unknown);
                        let message = t!(
                            "home.startup.version-mismatch-message",
                            db_version = db_ver,
                            current_version = cur_ver
                        );
                        Some(
                            MessageBox::new(
                                t!("home.startup.version-mismatch-title"),
                                message,
                            )
                            .buttons([
                                MessageBoxButton::yes().text(t!("system.yes")),
                                MessageBoxButton::no().text(t!("system.no")),
                            ])
                            .show(window, cx),
                        )
                    }
                    DatabaseStatus::OpenError { error, .. } => {
                        let message = t!("home.startup.db-error-message", error = error);
                        Some(
                            MessageBox::new(t!("home.startup.db-error-title"), message)
                                .danger()
                                .buttons([
                                    MessageBoxButton::yes().text(t!("system.yes")),
                                    MessageBoxButton::no().text(t!("system.no")),
                                ])
                                .show(window, cx),
                        )
                    }
                    _ => None,
                })
                .ok()
                .flatten();

            let Some(prompt_future) = prompt_future else {
                return;
            };

            if let Some(MessageBoxButtonResult::Yes) = prompt_future.await {
                let _ = window_handle.update(cx, |_, window, cx| {
                    let _ = this.update(cx, |home, cx| {
                        home.start_indexing_flow(window, cx);
                    });
                });
            }
        })
        .detach();
    }

    fn refresh_database_status(&mut self, cx: &mut Context<Self>) {
        let next_status = check_database_status();
        cx.set_global(next_status);
        cx.notify();
    }

    fn start_indexing_flow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let initial_path = cx
            .try_global::<DatabaseStatus>()
            .and_then(|s| s.base_path());

        let export_future = show_export_dialog(initial_path, window, cx);
        let window_handle = window.window_handle();

        cx.spawn(async move |this, cx| {
            let Some(export_data) = export_future.await else {
                return;
            };

            let progress_future = window_handle
                .update(cx, |_, window, cx| {
                    show_indexing_progress(export_data, window, cx)
                })
                .ok();

            let Some(progress_future) = progress_future else {
                return;
            };

            let Some(TaskOutcome::Completed(result)) = progress_future.await else {
                return;
            };

            let _ = window_handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |home, cx| {
                    home.refresh_database_status(cx);
                });

                match result {
                    Ok(summary) => {
                        let details = t!(
                            "home.indexing-result.success-message",
                            packages = summary.stats.packages_count,
                            resources = summary.stats.resources_count,
                            strings = summary.stats.stbl_strings_count,
                            deps = summary.stats.resource_dependencies_count,
                            seconds = format!("{:.2}", summary.elapsed.as_secs_f64()),
                        );
                        show_alert(
                            t!("home.indexing-result.success-title"),
                            details,
                            false,
                            window,
                            cx,
                        );
                    }
                    Err(err) => {
                        show_alert(
                            t!("home.indexing-result.error-title"),
                            err,
                            true,
                            window,
                            cx,
                        );
                    }
                }
            });
        })
        .detach();
    }
}

impl Render for HomePage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_db_ready = cx
            .try_global::<DatabaseStatus>()
            .is_some_and(DatabaseStatus::is_ready);

        div()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .size_full()
            .gap_4()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .mb_5()
                    .child(AppIcons::APP_LOGO.view().size(spx(50.0)))
                    .child(
                        AppIcons::APP_TITLE
                            .view()
                            .h_auto()
                            .w(spx(200.0)),
                    ),
            )
            .child(if is_db_ready {
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        PleasantButton::new("btn-tuning-search")
                            .accent()
                            .medium()
                            .label(t!("home.tuning-search"))
                            .w_72()
                            .on_click(cx.listener(|this, event, window, cx| {
                                cx.emit(HomeEvent::OpenSearch)
                            })),
                    )
                    .child(
                        PleasantButton::new("btn-re-index")
                            .medium()
                            .label(t!("home.re-index"))
                            .w_72()
                            .on_click(cx.listener(|this, _event, window, cx| {
                                this.start_indexing_flow(window, cx);
                            })),
                    )
                    .into_any_element()
            } else {
                PleasantButton::new("btn-extract")
                    .accent()
                    .medium()
                    .label(t!("home.extract-tunings"))
                    .w_72()
                    .on_click(cx.listener(|this, _event, window, cx| {
                        this.start_indexing_flow(window, cx);
                    }))
                    .into_any_element()
            })
            .child(
                div()
                    .absolute()
                    .bottom_1()
                    .right_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        PleasantButton::new("btn-go-settings")
                            .icon(AppIcons::SETTINGS)
                            .label(t!("settings.title"))
                            .on_click(cx.listener(|_this, _event, _window, cx| {
                                cx.emit(HomeEvent::OpenSettings);
                            })),
                    )
                    .child(
                        PleasantButton::new("btn-go-about")
                            .icon(AppIcons::INFORMATION)
                            .label(t!("about.title"))
                            .on_click(cx.listener(|_this, _event, _window, cx| {
                                cx.emit(HomeEvent::OpenAbout);
                            })),
                    ),
            )
    }
}
