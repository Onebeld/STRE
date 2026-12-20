use std::time::Duration;
use gpui::*;
use pleasant_gpui::controls::overlay::content_dialog::{ContentDialog, DialogHandle, DialogResultFuture};
use pleasant_gpui::system_accent::SystemAccent;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::rem_scale::spx;

#[derive(Debug, Clone)]
pub enum TaskOutcome<R> {
    Completed(R),
    Cancelled,
}

pub struct ProgressDialog<R: 'static> {
    title: SharedString,
    status: SharedString,
    progress: f32,
    handle: DialogHandle<TaskOutcome<R>>,
    task: Option<Task<()>>,
}

impl<R: 'static> ProgressDialog<R> {
    pub fn new(
        title: SharedString,
        handle: DialogHandle<TaskOutcome<R>>,
        window: &mut Window,
        cx: &mut Context<Self>,
        run_job: impl FnOnce(
            WeakEntity<Self>,
            DialogHandle<TaskOutcome<R>>,
            &mut Window,
            &mut Context<Self>,
        ) -> Task<()> + 'static
    ) -> Self {
        let weak = cx.entity().downgrade();
        let task = run_job(weak, handle.clone(), window, cx);

        Self {
            title,
            status: "Подготовка...".into(),
            progress: 0.0,
            handle,
            task: Some(task),
        }
    }

    pub fn set_progress(
        &mut self,
        progress: f32,
        status: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.progress = progress.clamp(0.0, 1.0);
        self.status = status.into();
        cx.notify();
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.task = None;
        self.handle.close(TaskOutcome::Cancelled, window, cx);
    }
}

impl<R: 'static> Render for ProgressDialog<R> {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let accent = cx.global::<SystemAccent>().color;
        let percent = (self.progress * 100.0).round() as u32;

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
                    .gap(spx(12.0))
                    .child(
                        div()
                            .text_size(spx(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(spx(13.0))
                            .text_color(theme.colors.text_color_2())
                            .child(self.status.clone())
                            .child(format!("{percent}%")),
                    )
                    // Полоса прогресса
                    .child(
                        div()
                            .w_full()
                            .h(spx(6.0))
                            .rounded_full()
                            .bg(theme.colors.control_color_2())
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(self.progress))
                                    .rounded_full()
                                    .bg(accent),
                            ),
                    ),
            )
    }
}

pub fn show_export_progress(
    project_name: String,
    window: &mut Window,
    cx: &mut App,
) -> DialogResultFuture<TaskOutcome<String>> {
    ContentDialog::<TaskOutcome<String>>::new()
        .min_width(spx(400.0))
        .close_on_escape(false)
        .close_on_backdrop_click(false)
        .content_view(move |handle, window, cx| {
            cx.new(|cx| {
                ProgressDialog::new(
                    format!("Экспорт «{project_name}»").into(),
                    handle,
                    window,
                    cx,
                    move |view, handle, window, cx| {
                        window.spawn(cx, async move |cx| {
                            let steps = 5;
                            for step in 1..=steps {
                                // Тяжёлую работу выносим в background_executor
                                cx.background_executor()
                                    .timer(Duration::from_millis(500))
                                    .await;

                                let _ = cx.update(|_window, cx| {
                                    if let Some(view) = view.upgrade() {
                                        view.update(cx, |v, cx| {
                                            v.set_progress(
                                                step as f32 / steps as f32,
                                                format!("Шаг {step} из {steps}..."),
                                                cx,
                                            );
                                        });
                                    }
                                });
                            }

                            let _ = cx.update(|window, cx| {
                                handle.close(
                                    TaskOutcome::Completed(format!("{project_name}.zip")),
                                    window,
                                    cx,
                                );
                            });
                        })
                    },
                )
            })
        })
        .show(window, cx)
}