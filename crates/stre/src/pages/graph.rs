use engine::database::ResourceDatabase;
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::{h_flex, v_flex, StyledExt};
use pleasant_gpui::constants::{CONTROL_CORNER_RADIUS, ROUNDED_CONTROL_CORNER_RADIUS};
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::overlay::message_box::{MessageBox, MessageBoxButton};
use pleasant_gpui::controls::progress_ring::PleasantProgressRing;
use pleasant_gpui::controls::tool_tip::TooltipExt;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::rem_scale::spx;
use rust_i18n::t;
use crate::common::database::DatabaseStatus;
use crate::common::define_path::get_database_path;
use crate::components::dependency_graph::{
    DependencyGraph, DependencyGraphEvent, GraphData,
};
use crate::vectors::AppIcons;

pub enum GraphEvent {
    GoBack,
}

pub struct GraphPage {
    graph: Entity<DependencyGraph>,
    _graph_sub: Subscription,
    total_dependencies_count: Option<u64>,
    is_loading: bool,
    load_generation: u64,
    load_task: Option<Task<()>>,
}

impl EventEmitter<GraphEvent> for GraphPage {}

impl GraphPage {
    pub fn new(instance: u64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let graph = cx.new(|cx| DependencyGraph::new(window, cx));
        let _graph_sub = cx.subscribe_in(
            &graph,
            window,
            |this, _, event: &DependencyGraphEvent, window, cx| match event {
                DependencyGraphEvent::NavigateToResource(next_id) => {
                    this.load_resource(*next_id, window, cx);
                }
            },
        );

        let total_dependencies_count = cx.try_global::<DatabaseStatus>().and_then(|s| match s {
            DatabaseStatus::Ready { stats, .. } => Some(stats.resource_dependencies_count),
            _ => None,
        });

        let mut page = Self {
            graph,
            _graph_sub,
            total_dependencies_count,
            is_loading: true,
            load_generation: 0,
            load_task: None,
        };

        page.load_resource(instance, window, cx);
        page
    }

    fn load_resource(&mut self, instance: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.is_loading = true;
        self.load_generation += 1;
        let generation = self.load_generation;
        let unknown_label = t!("graph.unknown-type").to_string();
        let need_total_count = self.total_dependencies_count.is_none();
        let window_handle = window.window_handle();
        cx.notify();

        let task = cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    let Some(db_path) = get_database_path() else {
                        return Err("Database path could not be resolved".to_string());
                    };
                    let db = ResourceDatabase::open(&db_path).map_err(|e| e.to_string())?;
                    let bundle = db
                        .get_all_dependencies_by_id(instance, true)
                        .map_err(|e| e.to_string())?;
                    let total_deps = if need_total_count {
                        db.get_stats()
                            .ok()
                            .map(|s| s.resource_dependencies_count)
                    } else {
                        None
                    };
                    let data = GraphData::from_bundle(bundle, &unknown_label);
                    Ok((data, total_deps))
                })
                .await;

            let _ = this.update(cx, |page, cx| {
                if page.load_generation != generation {
                    return;
                }
                page.is_loading = false;
                match loaded {
                    Ok((data, total_deps)) => {
                        if let Some(count) = total_deps {
                            page.total_dependencies_count = Some(count);
                        }
                        page.graph.update(cx, |g, cx| g.set_data(data, cx));
                    }
                    Err(err) => {
                        log::error!("Failed to load dependency graph for {}: {}", instance, err);
                        let _ = window_handle.update(cx, |_, window, cx| {
                            MessageBox::new(t!("graph.error-title"), err)
                                .danger()
                                .button(MessageBoxButton::ok().text(t!("system.ok")))
                                .open(window, cx, |_, _, _| {});
                        });
                    }
                }
                cx.notify();
            });
        });

        self.load_task = Some(task);
    }

    fn render_header(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let pill_bg = theme.colors.background_color_2();
        let text_secondary = theme.colors.text_color_2();

        h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .mb_2()
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .font_semibold()
                    .text_2xl()
                    .child(
                        PleasantButton::new("go-back")
                            .icon(AppIcons::ARROW_LEFT)
                            .size(spx(32.0))
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.emit(GraphEvent::GoBack);
                            }))
                            .with_tooltip(
                                "go_back_tooltip",
                                t!("pleasant_gpui.common.back"),
                                false,
                            ),
                    )
                    .child(AppIcons::GRAPH_HUB.view().size(spx(24.0)))
                    .child(t!("graph.title")),
            )
            .when_some(self.total_dependencies_count, |row, count| {
                row.child(
                    h_flex()
                        .h(spx(30.0))
                        .px(spx(12.0))
                        .gap(spx(6.0))
                        .items_center()
                        .rounded(ROUNDED_CONTROL_CORNER_RADIUS)
                        .bg(pill_bg)
                        .border_1()
                        .border_color(theme.colors.control_border_color())
                        .text_size(spx(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(text_secondary)
                        .child(
                            AppIcons::GRAPH_HUB
                                .view()
                                .size(spx(14.0))
                                .text_color(text_secondary),
                        )
                        .child(format_with_commas(count)),
                )
            })
    }
}

fn format_with_commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

impl Render for GraphPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let text_secondary = theme.colors.text_color_2();

        v_flex()
            .gap_1()
            .size_full()
            .child(self.render_header(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.graph.clone())
                    .when(self.is_loading, |this| {
                        this.child(
                            v_flex()
                                .id("graph-loading-overlay")
                                .occlude()
                                .absolute()
                                .inset_0()
                                .size_full()
                                .rounded(CONTROL_CORNER_RADIUS)
                                .bg(hsla(0.0, 0.0, 0.0, 0.35))
                                .items_center()
                                .justify_center()
                                .gap(spx(10.0))
                                .child(
                                    PleasantProgressRing::new("graph-loading-ring")
                                        .indeterminate(true)
                                        .size(spx(36.0)),
                                )
                                .child(
                                    div()
                                        .text_size(spx(13.0))
                                        .text_color(text_secondary)
                                        .child(t!("graph.loading")),
                                ),
                        )
                    }),
            )
    }
}
