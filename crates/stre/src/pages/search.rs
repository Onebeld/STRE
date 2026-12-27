use std::collections::{BTreeMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;
use std::time::Duration;
use engine::database::{
    addon_display_name, extract_addon_code, AddonEntry, InstanceTypeEntry, TuningSearchFilter,
    XmlNameEntry,
};
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::input::InputState;
use gpui_base::{Disableable, h_flex, v_flex};
use pleasant_gpui::constants::{CONTROL_CORNER_RADIUS, ROUNDED_CONTROL_CORNER_RADIUS};
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::check_box::PleasantCheckBox;
use pleasant_gpui::controls::list_box::PleasantListBox;
use pleasant_gpui::controls::popup::{PleasantPopup, PopupAlign, PopupPlacement, use_anchor_bounds};
use pleasant_gpui::controls::progress_ring::PleasantProgressRing;
use pleasant_gpui::controls::scroll_viewer::PleasantScrollViewer;
use pleasant_gpui::controls::toggle_button::PleasantToggleButton;
use pleasant_gpui::icons::PleasantIcon;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::input::{input_state, InputEntityExt};
use pleasant_gpui::utils::layout::overlay_fill;
use pleasant_gpui::utils::rem_scale::spx;
use pleasant_gpui::utils::style::{CornerRadiusExt, ResolvedCorners};
use rust_i18n::t;
use pleasant_gpui::controls::tool_tip::TooltipExt;
use pleasant_gpui::typography::{TextRole, TypographyExt};
use pleasant_gpui::utils::formatting::FormatWithSpaces;
use crate::common::database::{open_database, DatabaseStatus};
use crate::common::xml_actions::{export_tuning_xml, open_tuning_xml};
use crate::helpers::ui::{page_header, search_text_box};
use crate::vectors::AppIcons;

const SEARCH_DEBOUNCE_MS: u64 = 500;

pub enum SearchEvent {
    GoBack,
    OpenGraph(u64),
}

#[derive(Clone)]
struct SearchResultItem {
    entry: XmlNameEntry,
    expansion_name: String,
    group_name: String,
}

enum SearchRowKind {
    Header {
        group_name: SharedString,
        count: usize,
    },
    Item(usize),
}

struct PreparedSearchData {
    items: Vec<SearchResultItem>,
    rows: Vec<SearchRowKind>,
    row_to_item: Vec<Option<usize>>,
    group_starts: Vec<usize>,
}

#[derive(Clone, Default)]
struct SearchListModel {
    items: Rc<Vec<SearchResultItem>>,
    rows: Rc<Vec<SearchRowKind>>,
    row_to_item: Rc<Vec<Option<usize>>>,
    group_starts: Rc<Vec<usize>>,
}

impl PreparedSearchData {
    fn from_hits(hits: Vec<XmlNameEntry>, module_label: &str) -> Self {
        let items: Vec<SearchResultItem> = hits
            .into_iter()
            .map(|entry| {
                let expansion_name =
                    addon_display_name(&extract_addon_code(&entry.relative_package_path));
                let group_name = if entry.instance_type.is_empty() {
                    module_label.to_string()
                } else {
                    entry.instance_type.clone()
                };
                SearchResultItem {
                    entry,
                    expansion_name,
                    group_name,
                }
            })
            .collect();

        let mut buckets: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (idx, item) in items.iter().enumerate() {
            buckets
                .entry(item.group_name.clone())
                .or_default()
                .push(idx);
        }

        let total_rows = items.len() + buckets.len();
        let mut rows = Vec::with_capacity(total_rows);
        let mut row_to_item = Vec::with_capacity(total_rows);
        let mut group_starts = Vec::with_capacity(buckets.len());

        for (group_name, indices) in buckets {
            group_starts.push(rows.len());
            row_to_item.push(None);
            rows.push(SearchRowKind::Header {
                group_name: SharedString::from(group_name),
                count: indices.len(),
            });
            for idx in indices {
                row_to_item.push(Some(idx));
                rows.push(SearchRowKind::Item(idx));
            }
        }

        Self {
            items,
            rows,
            row_to_item,
            group_starts,
        }
    }

    fn into_model(self) -> SearchListModel {
        SearchListModel {
            items: Rc::new(self.items),
            rows: Rc::new(self.rows),
            row_to_item: Rc::new(self.row_to_item),
            group_starts: Rc::new(self.group_starts),
        }
    }
}

#[derive(Clone)]
struct SearchListError {
    title: SharedString,
    details: SharedString,
}

fn is_database_locked_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    [
        "used by another process",
        "cannot access the file",
        "conflicting lock",
        "could not set lock",
        "database is locked",
        "sharing violation",
        "permission denied",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn classify_database_error(err: String) -> SearchListError {
    let title = if is_database_locked_error(&err) {
        t!("tuning-search.db-inaccessible").into()
    } else {
        t!("tuning-search.db-error").into()
    };
    SearchListError {
        title,
        details: SharedString::from(err),
    }
}

pub struct SearchPage {
    search_input: Entity<InputState>,
    last_query: String,
    _search_input_sub: Subscription,

    total_resources_count: Option<u64>,

    groups_filter_input: Entity<InputState>,
    groups_filter_query: String,
    _groups_filter_sub: Subscription,

    addons_filter_input: Entity<InputState>,
    addons_filter_query: String,
    _addons_filter_sub: Subscription,

    available_types: Vec<InstanceTypeEntry>,
    selected_type_ids: HashSet<u8>,
    groups_popup_open: bool,

    available_addons: Vec<AddonEntry>,
    selected_addon_ids: HashSet<u32>,
    addons_popup_open: bool,

    list_model: SearchListModel,
    load_error: Option<SearchListError>,
    selected_index: Option<usize>,
    is_loading: bool,
    search_generation: u64,
    results_generation: u64,
    search_task: Option<Task<()>>,
}

impl EventEmitter<SearchEvent> for SearchPage {}

impl SearchPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search_input = input_state(
            t!("tuning-search.search-placeholder").to_string(),
            "",
            window,
            cx,
        );
        let _search_input_sub = cx.observe(&search_input, |this, input, cx| {
            let current = input.text(cx).to_string();
            if current == this.last_query {
                return;
            }
            this.last_query = current;
            this.schedule_search(cx);
        });

        let filter_placeholder = t!("tuning-search.filter.search-placeholder").to_string();

        let groups_filter_input = input_state(filter_placeholder.clone(), "", window, cx);
        let _groups_filter_sub = cx.observe(&groups_filter_input, |this, input, cx| {
            let current = input.text(cx).to_string();
            if current != this.groups_filter_query {
                this.groups_filter_query = current;
                cx.notify();
            }
        });

        let addons_filter_input = input_state(filter_placeholder, "", window, cx);
        let _addons_filter_sub = cx.observe(&addons_filter_input, |this, input, cx| {
            let current = input.text(cx).to_string();
            if current != this.addons_filter_query {
                this.addons_filter_query = current;
                cx.notify();
            }
        });

        let total_resources_count = cx.try_global::<DatabaseStatus>().and_then(|s| match s {
            DatabaseStatus::Ready { stats, .. } => Some(stats.resources_count),
            _ => None,
        });

        let mut page = Self {
            search_input,
            last_query: String::new(),
            _search_input_sub,
            total_resources_count,
            groups_filter_input,
            groups_filter_query: String::new(),
            _groups_filter_sub,
            addons_filter_input,
            addons_filter_query: String::new(),
            _addons_filter_sub,
            available_types: Vec::new(),
            selected_type_ids: HashSet::new(),
            groups_popup_open: false,
            available_addons: Vec::new(),
            selected_addon_ids: HashSet::new(),
            addons_popup_open: false,
            list_model: SearchListModel::default(),
            load_error: None,
            selected_index: None,
            is_loading: true,
            search_generation: 0,
            results_generation: 0,
            search_task: None,
        };

        page.load_initial_data(cx);
        page
    }

    fn load_initial_data(&mut self, cx: &mut Context<Self>) {
        self.is_loading = true;
        self.load_error = None;
        self.search_generation += 1;
        let generation = self.search_generation;
        let module_label = t!("tuning-search.module-group").to_string();
        cx.notify();

        let task = cx.spawn(async move |this, cx| {
            let initial = cx
                .background_executor()
                .spawn(async move {
                    let db = open_database()?;
                    let types = db.get_instance_types().map_err(|e| e.to_string())?;
                    let addons = db.get_addons().map_err(|e| e.to_string())?;
                    let hits = db
                        .search_tuning_resources(&TuningSearchFilter {
                            query: String::new(),
                            instance_type_ids: None,
                            addon_ids: None,
                            limit: 0,
                        })
                        .map_err(|e| e.to_string())?;
                    let prepared = PreparedSearchData::from_hits(hits, &module_label);
                    Ok::<_, String>((types, addons, prepared))
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                match initial {
                    Ok((types, addons, prepared)) => {
                        view.available_types = types;
                        view.available_addons = addons;
                        if view.search_generation == generation {
                            view.is_loading = false;
                            view.load_error = None;
                            view.list_model = prepared.into_model();
                            view.results_generation += 1;
                            view.selected_index = None;
                        }
                    }
                    Err(err) => {
                        log::error!("Failed to load initial tuning search data: {}", err);
                        if view.search_generation == generation {
                            view.is_loading = false;
                            view.list_model = SearchListModel::default();
                            view.results_generation += 1;
                            view.selected_index = None;
                            view.load_error = Some(classify_database_error(err));
                        }
                    }
                }
                cx.notify();
            });
        });

        self.search_task = Some(task);
    }

    fn build_filter(&self) -> TuningSearchFilter {
        let instance_type_ids = if self.selected_type_ids.is_empty() {
            None
        } else {
            Some(self.selected_type_ids.iter().copied().collect())
        };

        let addon_ids = if self.selected_addon_ids.is_empty() {
            None
        } else {
            Some(self.selected_addon_ids.iter().copied().collect())
        };

        TuningSearchFilter {
            query: self.last_query.clone(),
            instance_type_ids,
            addon_ids,
            limit: 0,
        }
    }

    fn schedule_search(&mut self, cx: &mut Context<Self>) {
        self.run_search(SEARCH_DEBOUNCE_MS, cx);
    }

    fn retry_load(&mut self, cx: &mut Context<Self>) {
        if self.available_types.is_empty() && self.available_addons.is_empty() {
            self.load_initial_data(cx);
        } else {
            self.run_search(0, cx);
        }
    }

    fn run_search(&mut self, debounce_ms: u64, cx: &mut Context<Self>) {
        self.search_generation += 1;
        let generation = self.search_generation;
        let module_label = t!("tuning-search.module-group").to_string();

        let task = cx.spawn(async move |this, cx| {
            if debounce_ms > 0 {
                cx.background_executor()
                    .timer(Duration::from_millis(debounce_ms))
                    .await;
            }

            let filter = this
                .update(cx, |view, cx| {
                    if view.search_generation != generation {
                        return None;
                    }
                    view.is_loading = true;
                    view.load_error = None;
                    view.selected_index = None;
                    cx.notify();
                    Some(view.build_filter())
                })
                .ok()
                .flatten();

            let Some(filter) = filter else {
                return;
            };

            let search_result = cx
                .background_executor()
                .spawn(async move {
                    let db = open_database()?;
                    let hits = db
                        .search_tuning_resources(&filter)
                        .map_err(|e| e.to_string())?;
                    Ok::<_, String>(PreparedSearchData::from_hits(hits, &module_label))
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                if view.search_generation != generation {
                    return;
                }
                view.is_loading = false;
                match search_result {
                    Ok(prepared) => {
                        view.load_error = None;
                        view.list_model = prepared.into_model();
                        view.results_generation += 1;
                        view.selected_index = None;
                    }
                    Err(err) => {
                        log::error!("Tuning search failed: {}", err);
                        view.list_model = SearchListModel::default();
                        view.results_generation += 1;
                        view.selected_index = None;
                        view.load_error = Some(classify_database_error(err));
                    }
                }
                cx.notify();
            });
        });

        self.search_task = Some(task);
    }

    fn is_groups_filter_active(&self) -> bool {
        !self.selected_type_ids.is_empty()
    }

    fn is_addons_filter_active(&self) -> bool {
        !self.selected_addon_ids.is_empty()
    }

    fn selected_entry(&self) -> Option<XmlNameEntry> {
        self.selected_index
            .and_then(|idx| self.list_model.items.get(idx))
            .map(|item| item.entry.clone())
    }

    fn toggle_filter_id<T: Eq + Hash>(set: &mut HashSet<T>, id: T) {
        if !set.remove(&id) {
            set.insert(id);
        }
    }

    fn commit_filter_change(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self.schedule_search(cx);
    }

    fn toggle_type(&mut self, type_id: u8, cx: &mut Context<Self>) {
        Self::toggle_filter_id(&mut self.selected_type_ids, type_id);
        self.commit_filter_change(cx);
    }

    fn select_all_types(&mut self, cx: &mut Context<Self>) {
        self.selected_type_ids = self
            .available_types
            .iter()
            .map(|t| t.instance_type_id)
            .collect();
        self.commit_filter_change(cx);
    }

    fn clear_types(&mut self, cx: &mut Context<Self>) {
        if self.selected_type_ids.is_empty() {
            return;
        }
        self.selected_type_ids.clear();
        self.commit_filter_change(cx);
    }

    fn toggle_addon(&mut self, addon_id: u32, cx: &mut Context<Self>) {
        Self::toggle_filter_id(&mut self.selected_addon_ids, addon_id);
        self.commit_filter_change(cx);
    }

    fn select_all_addons(&mut self, cx: &mut Context<Self>) {
        self.selected_addon_ids = self
            .available_addons
            .iter()
            .map(|a| a.addon_id)
            .collect();
        self.commit_filter_change(cx);
    }

    fn clear_addons(&mut self, cx: &mut Context<Self>) {
        if self.selected_addon_ids.is_empty() {
            return;
        }
        self.selected_addon_ids.clear();
        self.commit_filter_change(cx);
    }

    fn render_header(&self, cx: &Context<Self>) -> impl IntoElement {
        let colors = &cx.global::<AppTheme>().colors;
        let pill_bg = colors.background_color_2();
        let text_secondary = colors.text_color_2();

        h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .mb_2()
            .child(page_header(
                PleasantIcon::SEARCH.view().size(spx(24.0)),
                t!("tuning-search.title"),
                cx.listener(|_, _, _, cx| {
                    cx.emit(SearchEvent::GoBack);
                }),
            ).mb_0())
            .when_some(self.total_resources_count, |row, count| {
                row.child(
                    h_flex()
                        .h(spx(30.0))
                        .px(spx(12.0))
                        .gap(spx(6.0))
                        .items_center()
                        .rounded(ROUNDED_CONTROL_CORNER_RADIUS)
                        .bg(pill_bg)
                        .text_role(TextRole::Caption)
                        .text_color(text_secondary)
                        .child(
                            AppIcons::GRAPH_HUB
                                .view()
                                .size(spx(14.0))
                                .text_color(text_secondary),
                        )
                        .child(count.to_spaced_string())
                        .with_tooltip("tuning-count_tooltip", t!("tuning-search.count"), false),
                )
            })
    }

    fn render_filter(
        toggle_id: &'static str,
        label: impl Into<SharedString>,
        active: bool,
        tracker: AnyElement,
        on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        h_flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    .relative()
                    .child(tracker)
                    .child(
                        PleasantToggleButton::new(toggle_id)
                            .checked(active)
                            .label(label)
                            .on_change(on_toggle),
                    ),
            )
    }

    fn render_filter_popup_shell(
        bg: Rgba,
        spec: FilterPopupShellSpec<'_>,
        content: AnyElement,
        cx: &App,
    ) -> PleasantPopup {
        PleasantPopup::new(spec.popup_id)
            .open(spec.open)
            .anchor_bounds(spec.anchor_bounds)
            .placement(PopupPlacement::Bottom)
            .align(PopupAlign::End)
            .match_anchor_width(false)
            .min_w(spx(spec.min_w))
            .max_width(spx(spec.max_w))
            .on_dismiss(spec.on_dismiss)
            .child(
                v_flex()
                    .w(spx(spec.body_w))
                    .p_2()
                    .gap_2()
                    .child(search_text_box(spec.search_id, spec.search_input, cx).w_full())
                    .child(
                        h_flex()
                            .w_full()
                            .gap(spx(6.0))
                            .child(
                                PleasantButton::new(spec.select_all_id)
                                    .xsmall()
                                    .flex_1()
                                    .label(t!("tuning-search.filter.select-all"))
                                    .on_click(spec.on_select_all),
                            )
                            .child(
                                PleasantButton::new(spec.clear_id)
                                    .disabled(!spec.has_selected)
                                    .xsmall()
                                    .flex_1()
                                    .label(t!("tuning-search.filter.clear"))
                                    .on_click(spec.on_clear),
                            )
                    )
                    .child(
                        div()
                            .bg(bg)
                            .rounded(CONTROL_CORNER_RADIUS)
                            .child(content)
                    ),
            )
    }

    fn render_groups_popup(
        &self,
        anchor_bounds: Option<Bounds<Pixels>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let background_color = cx.global::<AppTheme>().colors.background_color_2();

        let query = self.groups_filter_query.trim().to_lowercase();
        let has_selected = self.is_groups_filter_active();
        let view = cx.entity().downgrade();

        let body = PleasantScrollViewer::new("scroll-filter-groups")
            .w_full()
            .h(spx(260.0))
            .px_2()
            .child(
                v_flex().w_full().gap(spx(2.0)).children(
                    self.available_types
                        .iter()
                        .filter(|t| query.is_empty() || t.name.to_lowercase().contains(&query))
                        .map(|entry| {
                            let id = entry.instance_type_id;
                            let checked = self.selected_type_ids.contains(&id);
                            PleasantCheckBox::new(("group-chk", id as usize))
                                .w_full()
                                .checked(Some(checked))
                                .label(entry.name.clone())
                                .on_change(cx.listener(move |this, _, _, cx| {
                                    this.toggle_type(id, cx);
                                }))
                        }),
                ),
            )
            .into_any_element();

        Self::render_filter_popup_shell(
            background_color,
            FilterPopupShellSpec {
                popup_id: "popup-filter-groups",
                open: self.groups_popup_open,
                anchor_bounds,
                min_w: 280.0,
                max_w: 360.0,
                body_w: 280.0,
                search_id: "groups-filter-search",
                search_input: &self.groups_filter_input,
                select_all_id: "groups-select-all",
                clear_id: "groups-clear",
                has_selected,
                on_dismiss: Box::new(move |_, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.groups_popup_open = false;
                        cx.notify();
                    });
                }),
                on_select_all: Box::new(cx.listener(|this, _, _, cx| this.select_all_types(cx))),
                on_clear: Box::new(cx.listener(|this, _, _, cx| this.clear_types(cx))),
            },
            body,
            cx,
        )
    }

    fn render_addons_popup(
        &self,
        anchor_bounds: Option<Bounds<Pixels>>,
        rem_size: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (background_color, border_color, header_bg, text_secondary) = {
            let colors = &cx.global::<AppTheme>().colors;
            (
                colors.background_color_2(),
                colors.control_border_color(),
                colors.background_color_3(),
                colors.text_color_2(),
            )
        };
        let table_corners = ResolvedCorners::uniform(CONTROL_CORNER_RADIUS).inset(px(1.0), rem_size);

        let query = self.addons_filter_query.trim().to_lowercase();
        let filtered: Vec<&AddonEntry> = self
            .available_addons
            .iter()
            .filter(|a| {
                query.is_empty()
                    || a.name.to_lowercase().contains(&query)
                    || a.code.to_lowercase().contains(&query)
            })
            .collect();
        let has_selected = self.is_addons_filter_active();
        let addons_len = filtered.len();
        let view = cx.entity().downgrade();

        let body = v_flex()
            .w_full()
            .rounded(CONTROL_CORNER_RADIUS)
            .border_1()
            .border_color(border_color)
            .overflow_hidden()
            .child(
                h_flex()
                    .w_full()
                    .h(spx(28.0))
                    .px(spx(8.0))
                    .gap(spx(8.0))
                    .bg(header_bg)
                    .adapt_corners(table_corners.top_only())
                    .border_b_1()
                    .border_color(border_color)
                    .text_size(spx(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(text_secondary)
                    .child(div().w(spx(24.0)))
                    .child(
                        div()
                            .w(spx(48.0))
                            .child(t!("tuning-search.filter.code-table-header")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .child(t!("tuning-search.filter.addons-table-header")),
                    ),
            )
            .child(
                PleasantScrollViewer::new("scroll-filter-addons")
                    .w_full()
                    .h(spx(260.0))
                    .adapt_corners(table_corners.bottom_only())
                    .child(
                        v_flex().w_full().children(filtered.into_iter().enumerate().map(
                            |(idx, addon)| {
                                let id = addon.addon_id;
                                let checked = self.selected_addon_ids.contains(&id);
                                let is_last = idx + 1 == addons_len;

                                div()
                                    .w_full()
                                    .px(spx(8.0))
                                    .py(spx(2.0))
                                    .when(!is_last, |row| {
                                        row.border_b_1().border_color(border_color)
                                    })
                                    .child(
                                        PleasantCheckBox::new(("addon-chk", id as usize))
                                            .w_full()
                                            .checked(Some(checked))
                                            .content(
                                                h_flex()
                                                    .w_full()
                                                    .items_center()
                                                    .gap(spx(8.0))
                                                    .child(
                                                        div()
                                                            .w(spx(48.0))
                                                            .text_size(spx(12.0))
                                                            .text_color(text_secondary)
                                                            .truncate()
                                                            .child(addon.code.clone()),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .text_size(spx(13.0))
                                                            .truncate()
                                                            .child(addon.name.clone()),
                                                    ),
                                            )
                                            .on_change(cx.listener(move |this, _, _, cx| {
                                                this.toggle_addon(id, cx);
                                            })),
                                    )
                            },
                        )),
                    ),
            )
            .into_any_element();

        Self::render_filter_popup_shell(
            background_color,
            FilterPopupShellSpec {
                popup_id: "popup-filter-addons",
                open: self.addons_popup_open,
                anchor_bounds,
                min_w: 380.0,
                max_w: 460.0,
                body_w: 390.0,
                search_id: "addons-filter-search",
                search_input: &self.addons_filter_input,
                select_all_id: "addons-select-all",
                clear_id: "addons-clear",
                has_selected,
                on_dismiss: Box::new(move |_, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.addons_popup_open = false;
                        cx.notify();
                    });
                }),
                on_select_all: Box::new(cx.listener(|this, _, _, cx| this.select_all_addons(cx))),
                on_clear: Box::new(cx.listener(|this, _, _, cx| this.clear_addons(cx))),
            },
            body,
            cx,
        )
    }

    fn render_filter_bar(
        &self,
        bg_card: Rgba,
        foreground_color: Rgba,
        groups_tracker: AnyElement,
        addons_tracker: AnyElement,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let groups_active = self.is_groups_filter_active();
        let addons_active = self.is_addons_filter_active();
        let view_groups = cx.entity().downgrade();
        let view_addons = cx.entity().downgrade();

        let items_count = self.list_model.items.len();

        h_flex()
            .bg(bg_card)
            .rounded(CONTROL_CORNER_RADIUS)
            .h(spx(50.0))
            .px(spx(10.0))
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_color(foreground_color)
                    .text_role(TextRole::Caption)
                    .child(t!("tuning-search.shown", items_count = items_count.to_spaced_string()))
                    .flex_1()
            )
            .child(
                div()
                    .text_role(TextRole::Caption)
                    .child(t!("tuning-search.filters"))
            )
            .child(Self::render_filter(
                "btn-filter-groups",
                t!("tuning-search.filter.groups"),
                groups_active,
                groups_tracker,
                move |_, _, cx| {
                    let _ = view_groups.update(cx, |this, cx| {
                        this.groups_popup_open = !this.groups_popup_open;
                        if this.groups_popup_open {
                            this.addons_popup_open = false;
                        }
                        cx.notify();
                    });
                },
            ))
            .child(Self::render_filter(
                "btn-filter-addons",
                t!("tuning-search.filter.addons"),
                addons_active,
                addons_tracker,
                move |_, _, cx| {
                    let _ = view_addons.update(cx, |this, cx| {
                        this.addons_popup_open = !this.addons_popup_open;
                        if this.addons_popup_open {
                            this.groups_popup_open = false;
                        }
                        cx.notify();
                    });
                },
            ))
    }

    fn render_search_bar(
        &self,
        bg_card: Rgba,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        h_flex()
            .bg(bg_card)
            .rounded(CONTROL_CORNER_RADIUS)
            .h(spx(50.0))
            .px(spx(10.0))
            .items_center()
            .gap_2()
            .child(search_text_box("tuning-search-input", &self.search_input, cx).flex_1())
    }

    fn render_results_panel(
        &self,
        bg_card: Rgba,
        text_secondary: Rgba,
        text_muted: Rgba,
        cx: &Context<Self>,
    ) -> Div {
        let view = cx.entity().downgrade();
        let danger_color = cx.global::<AppTheme>().colors.danger_color();

        div()
            .bg(bg_card)
            .rounded(CONTROL_CORNER_RADIUS)
            .p(spx(4.0))
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(if self.is_loading {
                v_flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap(spx(10.0))
                    .child(
                        PleasantProgressRing::new("search-progress-ring")
                            .indeterminate(true)
                            .size(spx(36.0)),
                    )
                    .child(
                        div()
                            .text_role(TextRole::Subtitle)
                            .text_color(text_secondary)
                            .child(t!("tuning-search.processing")),
                    )
                    .into_any_element()
            } else if let Some(ref err) = self.load_error {
                v_flex()
                    .id("search-results-error")
                    .size_full()
                    .items_center()
                    .justify_center()
                    .px(spx(24.0))
                    .gap(spx(8.0))
                    .child(
                        PleasantIcon::ALERT_CIRCLE
                            .view()
                            .size(spx(20.0))
                            .text_color(danger_color),
                    )
                    .child(
                        div()
                            .text_size(spx(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(danger_color)
                            .text_center()
                            .child(err.title.clone()),
                    )
                    .child(
                        div()
                            .max_w(spx(540.0))
                            .text_size(spx(11.0))
                            .text_color(text_secondary)
                            .text_center()
                            .child(err.details.clone()),
                    )
                    .child(
                        PleasantButton::new("btn-retry-search")
                            .small()
                            .label(t!("tuning-search.retry"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.retry_load(cx);
                            })),
                    )
                    .into_any_element()
            } else {
                let items = self.list_model.items.clone();
                let rows = self.list_model.rows.clone();
                let row_to_item = self.list_model.row_to_item.clone();
                let group_starts = self.list_model.group_starts.clone();

                PleasantListBox::new(("search-results-list", self.results_generation))
                    .size_full()
                    .rounded(CONTROL_CORNER_RADIUS)
                    .item_height(spx(48.0))
                    .entrance_animation(false)
                    .reposition_animation(false)
                    .sticky_headers(true)
                    .sticky_header_bg(bg_card)
                    .empty_text(t!("tuning-search.empty"))
                    .selected_index(self.selected_index)
                    .items_grouped_fn(row_to_item, group_starts, move |row_index, _window, _cx| {
                        match rows.get(row_index) {
                            Some(SearchRowKind::Header { group_name, count }) => h_flex()
                                .w_full()
                                .justify_between()
                                .items_center()
                                .child(div().child(group_name.clone()))
                                .child(div().text_size(spx(11.0)).child(count.to_spaced_string()))
                                .into_any_element(),
                            Some(SearchRowKind::Item(item_idx)) => items
                                .get(*item_idx)
                                .map(|item| {
                                    render_result_row(item, text_secondary, text_muted)
                                        .into_any_element()
                                })
                                .unwrap_or_else(|| div().into_any_element()),
                            None => div().into_any_element(),
                        }
                    })
                    .on_change(move |index, _window, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.selected_index = Some(index);
                            cx.notify();
                        });
                    })
                    .into_any_element()
            })
    }

    fn render_action_bar(&self, bg_card: Rgba, cx: &Context<Self>) -> impl IntoElement {
        let has_selection = self.selected_entry().is_some();

        h_flex()
            .bg(bg_card)
            .rounded(CONTROL_CORNER_RADIUS)
            .h(spx(50.0))
            .px(spx(10.0))
            .items_center()
            .justify_between()
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        PleasantButton::new("btn-open-xml")
                            .label(t!("tuning-search.actions.open-xml"))
                            .disabled(!has_selection)
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(entry) = this.selected_entry() {
                                    open_tuning_xml(entry, window, cx);
                                }
                            })),
                    )
                    .child(
                        PleasantButton::new("btn-export-xml")
                            .label(t!("tuning-search.actions.export-xml"))
                            .disabled(!has_selection)
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(entry) = this.selected_entry() {
                                    export_tuning_xml(entry, window, cx);
                                }
                            })),
                    ),
            )
            .child(
                PleasantButton::new("btn-graph")
                    .accent()
                    .label(t!("tuning-search.actions.open-graph"))
                    .icon(AppIcons::GRAPH_HUB)
                    .disabled(!has_selection)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(entry) = this.selected_entry() {
                            cx.emit(SearchEvent::OpenGraph(entry.instance));
                        }
                    })),
            )
    }
}

struct FilterPopupShellSpec<'a> {
    popup_id: &'static str,
    open: bool,
    anchor_bounds: Option<Bounds<Pixels>>,
    min_w: f32,
    max_w: f32,
    body_w: f32,
    search_id: &'static str,
    search_input: &'a Entity<InputState>,
    select_all_id: &'static str,
    clear_id: &'static str,
    has_selected: bool,
    on_dismiss: Box<dyn Fn(&mut Window, &mut App) + 'static>,
    on_select_all: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
    on_clear: Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
}

fn render_result_row(
    item: &SearchResultItem,
    text_secondary: Rgba,
    text_muted: Rgba,
) -> Div {
    let subtitle = if item.entry.class_name.is_empty() {
        item.expansion_name.clone()
    } else {
        format!("{}  •  {}", item.expansion_name, item.entry.class_name)
    };
    let instance_dec = item.entry.instance.to_string();

    v_flex()
        .w_full()
        .min_w_0()
        .gap(spx(2.0))
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .justify_between()
                .gap(spx(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(spx(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .child(item.entry.name.clone()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(spx(11.0))
                        .text_color(text_muted)
                        .child(instance_dec),
                ),
        )
        .child(
            div()
                .w_full()
                .min_w_0()
                .text_size(spx(11.0))
                .text_color(text_secondary)
                .truncate()
                .child(subtitle),
        )
}

impl Render for SearchPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (bg_card, text_secondary, text_muted) = {
            let colors = &cx.global::<AppTheme>().colors;
            (
                colors.background_color_2(),
                colors.text_color_2(),
                colors.text_color_3(),
            )
        };

        let (groups_anchor, groups_tracker) =
            use_anchor_bounds("anchor-filter-groups", window, cx);
        let (addons_anchor, addons_tracker) =
            use_anchor_bounds("anchor-filter-addons", window, cx);

        let rem_size = window.rem_size();
        let any_popup_open = self.groups_popup_open || self.addons_popup_open;

        v_flex()
            .gap_1()
            .size_full()
            .child(self.render_header(cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .gap_2()
                    .child(self.render_search_bar(bg_card, cx))
                    .child(self.render_filter_bar(bg_card, text_muted, groups_tracker, addons_tracker, cx))
                    .child(
                        v_flex()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .gap_2()
                            .child(self.render_results_panel(bg_card, text_secondary, text_muted, cx))
                            .child(self.render_action_bar(bg_card, cx))
                            .when(any_popup_open, |this| {
                                // Block hover/click interception on underlying list items and action buttons while a filter popup is open.
                                this.child(
                                    overlay_fill()
                                        .id("search-popup-shield")
                                        .occlude(),
                                )
                            }),
                    ),
            )
            .child(self.render_groups_popup(groups_anchor, cx))
            .child(self.render_addons_popup(addons_anchor, rem_size, cx))
    }
}

#[cfg(test)]
mod tests {
    use engine::database::XmlNameEntry;
    use super::{is_database_locked_error, PreparedSearchData, SearchRowKind};

    fn entry(instance: u64, name: &str, instance_type: &str) -> XmlNameEntry {
        XmlNameEntry {
            instance,
            name: name.to_string(),
            class_name: String::new(),
            instance_type: instance_type.to_string(),
            relative_package_path: "Data/Simulation/SimulationFullBuild0.package".to_string(),
        }
    }

    #[test]
    fn prepared_search_data_counts_all_items_per_group() {
        let mut hits = Vec::new();
        for i in 0..3500 {
            hits.push(entry(i, "interaction_test", "interaction"));
        }
        hits.push(entry(9000, "buff_test", "buff"));
        hits.push(entry(9001, "module_test", ""));

        let prepared = PreparedSearchData::from_hits(hits, "Module");
        assert_eq!(prepared.items.len(), 3502);
        assert_eq!(prepared.group_starts.len(), 3);

        let interaction_count = prepared.rows.iter().find_map(|row| match row {
            SearchRowKind::Header { group_name, count } if group_name.as_ref() == "interaction" => {
                Some(*count)
            }
            _ => None,
        });
        assert_eq!(interaction_count, Some(3500));

        let module_count = prepared.rows.iter().find_map(|row| match row {
            SearchRowKind::Header { group_name, count } if group_name.as_ref() == "Module" => {
                Some(*count)
            }
            _ => None,
        });
        assert_eq!(module_count, Some(1));
    }

    #[test]
    fn detects_database_in_use_lock_errors() {
        assert!(is_database_locked_error(
            "DuckDB Database error: IO Error: Cannot open file \"db.duckdb\": The process cannot access the file because it is being used by another process."
        ));
        assert!(is_database_locked_error(
            "DuckDB Database error: IO Error: Conflicting lock is held in C:\\db.duckdb"
        ));
        assert!(!is_database_locked_error(
            "DuckDB Database error: Table with name xml_names does not exist!"
        ));
    }
}