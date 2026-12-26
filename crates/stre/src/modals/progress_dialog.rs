use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use engine::database::{DatabaseStats, ResourceDatabase};
use engine::scanning::{IndexingStage, run_game_indexing};
use gpui::*;
use pleasant_gpui::controls::overlay::content_dialog::{
    ContentDialog, DialogHandle, DialogResultFuture,
};
use pleasant_gpui::controls::progress_bar::PleasantProgressBar;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::rem_scale::spx;
use rust_i18n::t;
use crate::common::define_path::{get_database_path, get_game_version};
use crate::modals::export_dialog::ExportData;

#[derive(Debug, Clone)]
pub enum TaskOutcome<R> {
    Completed(R),
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct IndexingSummary {
    pub stats: DatabaseStats,
    pub elapsed: Duration,
    pub game_version: Option<String>,
    pub db_path: PathBuf,
}

struct SharedIndexingState {
    stage: IndexingStage,
    result: Option<Result<IndexingSummary, String>>,
}

pub struct ProgressDialog<R: 'static> {
    title: SharedString,
    status: SharedString,
    _handle: DialogHandle<TaskOutcome<R>>,
    _task: Option<Task<()>>,
}

impl<R: 'static> ProgressDialog<R> {
    pub fn new(
        title: SharedString,
        initial_status: SharedString,
        handle: DialogHandle<TaskOutcome<R>>,
        window: &mut Window,
        cx: &mut Context<Self>,
        run_job: impl FnOnce(
            WeakEntity<Self>,
            DialogHandle<TaskOutcome<R>>,
            &mut Window,
            &mut Context<Self>,
        ) -> Task<()>
            + 'static,
    ) -> Self {
        let weak = cx.entity().downgrade();
        let task = run_job(weak, handle.clone(), window, cx);

        Self {
            title,
            status: initial_status,
            _handle: handle,
            _task: Some(task),
        }
    }

    pub fn set_status(&mut self, status: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status = status.into();
        cx.notify();
    }
}

impl<R: 'static> Render for ProgressDialog<R> {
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
                    .gap(spx(12.0))
                    .child(
                        div()
                            .text_size(spx(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(spx(13.0))
                            .text_color(theme.colors.text_color_2())
                            .child(self.status.clone()),
                    )
                    .child(
                        PleasantProgressBar::new("indexing-progress-bar")
                            .w_full()
                            .indeterminate(true),
                    ),
            )
    }
}

fn format_stage_text(stage: &IndexingStage) -> SharedString {
    match stage {
        IndexingStage::DiscoveringPackages => {
            t!("home.progress-dialog.discovering").into()
        }
        IndexingStage::BuildingPlan { packages_count } => {
            t!("home.progress-dialog.building-plan", count = packages_count).into()
        }
        IndexingStage::ExtractingResources {
            completed_units,
            total_units,
        } => t!(
            "home.progress-dialog.extracting",
            done = completed_units,
            total = total_units
        )
        .into(),
        IndexingStage::WritingDatabase { batches_count } => {
            t!("home.progress-dialog.writing-db", count = batches_count).into()
        }
        IndexingStage::Completed => t!("home.progress-dialog.completed").into(),
    }
}

pub fn show_indexing_progress(
    export_data: ExportData,
    window: &mut Window,
    cx: &mut App,
) -> DialogResultFuture<TaskOutcome<Result<IndexingSummary, String>>> {
    ContentDialog::<TaskOutcome<Result<IndexingSummary, String>>>::new()
        .min_width(spx(420.0))
        .close_on_escape(false)
        .close_on_backdrop_click(false)
        .content_view(move |handle, window, cx| {
            cx.new(|cx| {
                ProgressDialog::new(
                    t!("home.progress-dialog.title").into(),
                    t!("home.progress-dialog.preparing").into(),
                    handle,
                    window,
                    cx,
                    move |view, handle, window, cx| {
                        let shared = Arc::new(Mutex::new(SharedIndexingState {
                            stage: IndexingStage::DiscoveringPackages,
                            result: None,
                        }));

                        let worker_shared = Arc::clone(&shared);
                        let worker_done = Arc::new(std::sync::atomic::AtomicBool::new(false));
                        let worker_done_flag = Arc::clone(&worker_done);
                        std::thread::spawn(move || {
                            let outcome = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                                || execute_indexing_job(&export_data, &worker_shared),
                            )) {
                                Ok(res) => res,
                                Err(_) => Err("Indexing worker panicked unexpectedly".to_string()),
                            };
                            if let Ok(mut guard) = worker_shared.lock() {
                                guard.result = Some(outcome);
                            }
                            worker_done_flag.store(true, std::sync::atomic::Ordering::Release);
                        });

                        window.spawn(cx, async move |cx| {
                            let mut last_stage: Option<IndexingStage> = None;

                            loop {
                                cx.background_executor()
                                    .timer(Duration::from_millis(50))
                                    .await;

                                let (current_stage, maybe_result, poisoned) =
                                    match shared.lock() {
                                        Ok(mut guard) => (guard.stage, guard.result.take(), false),
                                        Err(_) => (
                                            IndexingStage::Completed,
                                            Some(Err(
                                                "Indexing worker terminated unexpectedly".to_string(),
                                            )),
                                            true,
                                        ),
                                    };

                                if !poisoned && last_stage.as_ref() != Some(&current_stage) {
                                    last_stage = Some(current_stage);
                                    let text = format_stage_text(&current_stage);
                                    let _ = cx.update(|_window, cx| {
                                        if let Some(view) = view.upgrade() {
                                            view.update(cx, |v, cx| {
                                                v.set_status(text, cx);
                                            });
                                        }
                                    });
                                }

                                let final_result = maybe_result.or_else(|| {
                                    worker_done
                                        .load(std::sync::atomic::Ordering::Acquire)
                                        .then(|| {
                                            Err("Indexing worker finished without a result"
                                                .to_string())
                                        })
                                });

                                if let Some(result) = final_result {
                                    let _ = cx.update(|window, cx| {
                                        handle.close(TaskOutcome::Completed(result), window, cx);
                                    });
                                    break;
                                }
                            }
                        })
                    },
                )
            })
        })
        .show(window, cx)
}

fn execute_indexing_job(
    export_data: &ExportData,
    shared: &Arc<Mutex<SharedIndexingState>>,
) -> Result<IndexingSummary, String> {
    let start = Instant::now();

    let db_path = get_database_path()
        .ok_or_else(|| "Could not resolve the Documents/STRE directory".to_string())?;

    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let mut db = ResourceDatabase::create(&db_path).map_err(|e| e.to_string())?;

    let stats = run_game_indexing(
        &export_data.path,
        export_data.preferred_language.as_deref(),
        export_data.include_jazz,
        &mut db,
        |stage| {
            if let Ok(mut guard) = shared.lock() {
                guard.stage = *stage;
            }
        },
    )
    .map_err(|e| e.to_string())?;

    let game_version = get_game_version(&export_data.path);
    if let Some(ref ver) = game_version {
        db.set_game_version(ver).map_err(|e| e.to_string())?;
    }

    drop(db);

    Ok(IndexingSummary {
        stats,
        elapsed: start.elapsed(),
        game_version,
        db_path,
    })
}
