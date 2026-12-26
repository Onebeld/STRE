use std::collections::HashSet;
use std::time::Duration;
use engine::database::{
    addon_display_name, extract_addon_code, AddonEntry, InstanceTypeEntry, ResourceDatabase,
    TuningSearchFilter, XmlNameEntry,
};
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::input::InputState;
use gpui_base::{Disableable, StyledExt, h_flex, v_flex};
use pleasant_gpui::constants::CONTROL_CORNER_RADIUS;
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::check_box::PleasantCheckBox;
use pleasant_gpui::controls::list_box::PleasantListBox;
use pleasant_gpui::controls::popup::{PleasantPopup, PopupAlign, PopupPlacement, use_anchor_bounds};
use pleasant_gpui::controls::progress_ring::PleasantProgressRing;
use pleasant_gpui::controls::scroll_viewer::PleasantScrollViewer;
use pleasant_gpui::controls::text_box::PleasantTextBox;
use pleasant_gpui::controls::toggle_button::PleasantToggleButton;
use pleasant_gpui::controls::tool_tip::TooltipExt;
use pleasant_gpui::icons::PleasantIcon;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::rem_scale::spx;
use pleasant_gpui::utils::style::{CornerRadiusExt, ResolvedCorners};
use rust_i18n::t;
use crate::common::define_path::get_database_path;
use crate::common::xml_actions::{export_tuning_xml, open_tuning_xml};
use crate::vectors::AppIcons;

const SEARCH_DEBOUNCE_MS: u64 = 500;
const DEFAULT_SEARCH_LIMIT: usize = 2000;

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

pub struct SearchPage {
    search_input: Entity<InputState>,
    last_query: String,
    _search_input_sub: Subscription,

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

    results: Vec<SearchResultItem>,
    selected_index: Option<usize>,
    is_loading: bool,
    search_generation: u64,
    results_generation: u64,
    search_task: Option<Task<()>>,
}

impl EventEmitter<SearchEvent> for SearchPage {}

impl SearchPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t!("tuning-search.search-placeholder").to_string())
        });
        let _search_input_sub = cx.observe(&search_input, |this, input, cx| {
            let current = input.read(cx).value().to_string();
            if current == this.last_query {
                return;
            }
            this.last_query = current;
            this.schedule_search(cx);
        });

        let filter_placeholder = t!("tuning-search.filter.search-placeholder").to_string();

        let groups_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(filter_placeholder.clone()));
        let _groups_filter_sub = cx.observe(&groups_filter_input, |this, input, cx| {
            let current = input.read(cx).value().to_string();
            if current != this.groups_filter_query {
                this.groups_filter_query = current;
                cx.notify();
            }
        });

        let addons_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(filter_placeholder));
        let _addons_filter_sub = cx.observe(&addons_filter_input, |this, input, cx| {
            let current = input.read(cx).value().to_string();
            if current != this.addons_filter_query {
                this.addons_filter_query = current;
                cx.notify();
            }
        });

        let mut page = Self {
            search_input,
            last_query: String::new(),
            _search_input_sub,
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
            results: Vec::new(),
            selected_index: None,
            is_loading: true,
            search_generation: 0,
            results_generation: 0,
            search_task: None,
        };

        page.load_initial_data(cx);
        page
    }

    fn map_search_results(hits: Vec<XmlNameEntry>, module_label: &str) -> Vec<SearchResultItem> {
        hits.into_iter()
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
            .collect()
    }

    fn load_initial_data(&mut self, cx: &mut Context<Self>) {
        self.is_loading = true;
        self.search_generation += 1;
        let generation = self.search_generation;
        let module_label = t!("tuning-search.module-group").to_string();

        let task = cx.spawn(async move |this, cx| {
            let initial = cx
                .background_executor()
                .spawn(async move {
                    let Some(db_path) = get_database_path() else {
                        return Err("Database path could not be resolved".to_string());
                    };
                    let db = ResourceDatabase::open(&db_path).map_err(|e| e.to_string())?;
                    let types = db.get_instance_types().map_err(|e| e.to_string())?;
                    let addons = db.get_addons().map_err(|e| e.to_string())?;
                    let hits = db
                        .search_tuning_resources(&TuningSearchFilter {
                            query: String::new(),
                            instance_type_ids: None,
                            addon_ids: None,
                            limit: DEFAULT_SEARCH_LIMIT,
                        })
                        .map_err(|e| e.to_string())?;
                    let items = Self::map_search_results(hits, &module_label);
                    Ok((types, addons, items))
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                match initial {
                    Ok((types, addons, items)) => {
                        view.available_types = types;
                        view.available_addons = addons;
                        if view.search_generation == generation {
                            view.is_loading = false;
                            view.results = items;
                            view.results_generation += 1;
                            view.selected_index = None;
                        }
                    }
                    Err(err) => {
                        if view.search_generation == generation {
                            view.is_loading = false;
                        }
                        log::error!("Failed to load initial tuning search data: {}", err);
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
            limit: DEFAULT_SEARCH_LIMIT,
        }
    }

    fn schedule_search(&mut self, cx: &mut Context<Self>) {
        self.search_generation += 1;
        let generation = self.search_generation;
        let module_label = t!("tuning-search.module-group").to_string();

        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(SEARCH_DEBOUNCE_MS))
                .await;

            let filter = this
                .update(cx, |view, cx| {
                    if view.search_generation != generation {
                        return None;
                    }
                    view.is_loading = true;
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
                    let Some(db_path) = get_database_path() else {
                        return Err("Database path could not be resolved".to_string());
                    };
                    let db = ResourceDatabase::open(&db_path).map_err(|e| e.to_string())?;
                    let hits = db
                        .search_tuning_resources(&filter)
                        .map_err(|e| e.to_string())?;
                    Ok(Self::map_search_results(hits, &module_label))
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                if view.search_generation != generation {
                    return;
                }
                view.is_loading = false;
                match search_result {
                    Ok(items) => {
                        view.results = items;
                        view.results_generation += 1;
                        view.selected_index = None;
                    }
                    Err(err) => {
                        log::error!("Tuning search failed: {}", err);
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
            .and_then(|idx| self.results.get(idx))
            .map(|item| item.entry.clone())
    }

    fn toggle_type(&mut self, type_id: u8, cx: &mut Context<Self>) {
        if !self.selected_type_ids.remove(&type_id) {
            self.selected_type_ids.insert(type_id);
        }
        cx.notify();
        self.schedule_search(cx);
    }

    fn select_all_types(&mut self, cx: &mut Context<Self>) {
        self.selected_type_ids = self
            .available_types
            .iter()
            .map(|t| t.instance_type_id)
            .collect();
        cx.notify();
        self.schedule_search(cx);
    }

    fn clear_types(&mut self, cx: &mut Context<Self>) {
        if self.selected_type_ids.is_empty() {
            return;
        }
        self.selected_type_ids.clear();
        cx.notify();
        self.schedule_search(cx);
    }

    fn toggle_addon(&mut self, addon_id: u32, cx: &mut Context<Self>) {
        if !self.selected_addon_ids.remove(&addon_id) {
            self.selected_addon_ids.insert(addon_id);
        }
        cx.notify();
        self.schedule_search(cx);
    }

    fn select_all_addons(&mut self, cx: &mut Context<Self>) {
        self.selected_addon_ids = self
            .available_addons
            .iter()
            .map(|a| a.addon_id)
            .collect();
        cx.notify();
        self.schedule_search(cx);
    }

    fn clear_addons(&mut self, cx: &mut Context<Self>) {
        if self.selected_addon_ids.is_empty() {
            return;
        }
        self.selected_addon_ids.clear();
        cx.notify();
        self.schedule_search(cx);
    }

    fn render_header(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .font_semibold()
            .text_2xl()
            .mb_2()
            .child(
                PleasantButton::new("go-back")
                    .icon(AppIcons::ARROW_LEFT)
                    .size(spx(32.0))
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.emit(SearchEvent::GoBack);
                    }))
                    .with_tooltip("go_back_tooltip", t!("pleasant_gpui.common.back"), false),
            )
            .child(PleasantIcon::SEARCH.view().size(spx(24.0)))
            .child(t!("tuning-search.title"))
    }

    fn render_groups_popup(
        &self,
        anchor_bounds: Option<Bounds<Pixels>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let border_color = theme.colors.control_border_color();
        let text_secondary = theme.colors.text_color_2();

        let query = self.groups_filter_query.trim().to_lowercase();
        let types: Vec<InstanceTypeEntry> = self
            .available_types
            .iter()
            .filter(|t| query.is_empty() || t.name.to_lowercase().contains(&query))
            .cloned()
            .collect();
        let selected_ids = self.selected_type_ids.clone();
        let has_selected = !selected_ids.is_empty();
        let view = cx.entity().downgrade();

        PleasantPopup::new("popup-filter-groups")
            .open(self.groups_popup_open)
            .anchor_bounds(anchor_bounds)
            .placement(PopupPlacement::Bottom)
            .align(PopupAlign::End)
            .match_anchor_width(false)
            .min_w(spx(280.0))
            .max_width(spx(360.0))
            .on_dismiss(move |_, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.groups_popup_open = false;
                    cx.notify();
                });
            })
            .child(
                v_flex()
                    .w(spx(280.0))
                    .p(spx(8.0))
                    .gap(spx(8.0))
                    .child(
                        PleasantTextBox::new("groups-filter-search", &self.groups_filter_input)
                            .clearable(true)
                            .w_full()
                            .inner_left(
                                PleasantIcon::SEARCH
                                    .view()
                                    .size(spx(14.0))
                                    .ml(spx(8.0))
                                    .text_color(text_secondary),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap(spx(6.0))
                            .pb(spx(6.0))
                            .border_b_1()
                            .border_color(border_color)
                            .child(
                                PleasantButton::new("groups-select-all")
                                    .xsmall()
                                    .flex_1()
                                    .label(t!("tuning-search.filter.select-all"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.select_all_types(cx);
                                    })),
                            )
                            .when(has_selected, |row| {
                                row.child(
                                    PleasantButton::new("groups-clear")
                                        .xsmall()
                                        .flex_1()
                                        .label(t!("tuning-search.filter.clear"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.clear_types(cx);
                                        })),
                                )
                            }),
                    )
                    .child(
                        PleasantScrollViewer::new("scroll-filter-groups")
                            .w_full()
                            .h(spx(260.0))
                            .child(
                                v_flex().w_full().gap(spx(2.0)).children(
                                    types.into_iter().map(|entry| {
                                        let id = entry.instance_type_id;
                                        let checked = selected_ids.contains(&id);
                                        PleasantCheckBox::new(("group-chk", id as usize))
                                            .w_full()
                                            .checked(Some(checked))
                                            .label(entry.name)
                                            .on_change(cx.listener(move |this, _, _, cx| {
                                                this.toggle_type(id, cx);
                                            }))
                                    }),
                                ),
                            ),
                    ),
            )
    }

    fn render_addons_popup(
        &self,
        anchor_bounds: Option<Bounds<Pixels>>,
        rem_size: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let border_color = theme.colors.control_border_color();
        let header_bg = theme.colors.background_color_2();
        let text_secondary = theme.colors.text_color_2();
        let table_corners = ResolvedCorners::uniform(CONTROL_CORNER_RADIUS).inset(px(1.0), rem_size);

        let query = self.addons_filter_query.trim().to_lowercase();
        let addons: Vec<AddonEntry> = self
            .available_addons
            .iter()
            .filter(|a| {
                query.is_empty()
                    || a.name.to_lowercase().contains(&query)
                    || a.code.to_lowercase().contains(&query)
            })
            .cloned()
            .collect();
        let selected_ids = self.selected_addon_ids.clone();
        let has_selected = !selected_ids.is_empty();
        let addons_len = addons.len();
        let view = cx.entity().downgrade();

        PleasantPopup::new("popup-filter-addons")
            .open(self.addons_popup_open)
            .anchor_bounds(anchor_bounds)
            .placement(PopupPlacement::Bottom)
            .align(PopupAlign::End)
            .match_anchor_width(false)
            .min_w(spx(380.0))
            .max_width(spx(460.0))
            .on_dismiss(move |_, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.addons_popup_open = false;
                    cx.notify();
                });
            })
            .child(
                v_flex()
                    .w(spx(390.0))
                    .p(spx(8.0))
                    .gap(spx(8.0))
                    .child(
                        PleasantTextBox::new("addons-filter-search", &self.addons_filter_input)
                            .clearable(true)
                            .w_full()
                            .inner_left(
                                PleasantIcon::SEARCH
                                    .view()
                                    .size(spx(14.0))
                                    .ml(spx(8.0))
                                    .text_color(text_secondary),
                            ),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap(spx(6.0))
                            .child(
                                PleasantButton::new("addons-select-all")
                                    .xsmall()
                                    .flex_1()
                                    .label(t!("tuning-search.filter.select-all"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.select_all_addons(cx);
                                    })),
                            )
                            .when(has_selected, |row| {
                                row.child(
                                    PleasantButton::new("addons-clear")
                                        .xsmall()
                                        .flex_1()
                                        .label(t!("tuning-search.filter.clear"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.clear_addons(cx);
                                        })),
                                )
                            }),
                    )
                    .child(
                        v_flex()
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
                                        v_flex().w_full().children(
                                            addons.into_iter().enumerate().map(|(idx, addon)| {
                                                let id = addon.addon_id;
                                                let checked = selected_ids.contains(&id);
                                                let is_last = idx + 1 == addons_len;

                                                div()
                                                    .w_full()
                                                    .px(spx(8.0))
                                                    .py(spx(2.0))
                                                    .when(!is_last, |row| {
                                                        row.border_b_1().border_color(border_color)
                                                    })
                                                    .child(
                                                        PleasantCheckBox::new((
                                                            "addon-chk",
                                                            id as usize,
                                                        ))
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
                                                                        .child(addon.code),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .flex_1()
                                                                        .min_w_0()
                                                                        .text_size(spx(13.0))
                                                                        .truncate()
                                                                        .child(addon.name),
                                                                ),
                                                        )
                                                        .on_change(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.toggle_addon(id, cx);
                                                            },
                                                        )),
                                                    )
                                            }),
                                        ),
                                    ),
                            ),
                    ),
            )
    }
}

impl Render for SearchPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let bg_card = theme.colors.background_color_2();
        let text_secondary = theme.colors.text_color_2();
        let text_muted = theme.colors.text_color_3();

        let (groups_anchor, groups_tracker) =
            use_anchor_bounds("anchor-filter-groups", window, cx);
        let (addons_anchor, addons_tracker) =
            use_anchor_bounds("anchor-filter-addons", window, cx);

        let groups_active = self.is_groups_filter_active();
        let addons_active = self.is_addons_filter_active();
        let rem_size = window.rem_size();
        let any_popup_open = self.groups_popup_open || self.addons_popup_open;
        let has_selection = self.selected_entry().is_some();

        let on_result_change = cx.listener(|this, index: &usize, _window, cx| {
            this.selected_index = Some(*index);
            cx.notify();
        });

        let on_toggle_groups = cx.listener(|this, _: &(), _window, cx| {
            this.groups_popup_open = !this.groups_popup_open;
            if this.groups_popup_open {
                this.addons_popup_open = false;
            }
            cx.notify();
        });

        let on_toggle_addons = cx.listener(|this, _: &(), _window, cx| {
            this.addons_popup_open = !this.addons_popup_open;
            if this.addons_popup_open {
                this.groups_popup_open = false;
            }
            cx.notify();
        });

        v_flex()
            .gap_1()
            .size_full()
            .child(self.render_header(cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .gap_2()
                    .child(
                        h_flex()
                            .bg(bg_card)
                            .rounded(CONTROL_CORNER_RADIUS)
                            .h(spx(50.0))
                            .px(spx(10.0))
                            .items_center()
                            .gap_2()
                            .child(
                                PleasantTextBox::new("tuning-search-input", &self.search_input)
                                    .clearable(true)
                                    .flex_1()
                                    .inner_left(
                                        PleasantIcon::SEARCH
                                            .view()
                                            .size(spx(14.0))
                                            .ml(spx(8.0))
                                            .text_color(text_secondary),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .relative()
                                            .child(groups_tracker)
                                            .child(
                                                PleasantToggleButton::new("btn-filter-groups")
                                                    .checked(groups_active)
                                                    .label(t!("tuning-search.filter.groups"))
                                                    .on_change(move |_, window, cx| {
                                                        on_toggle_groups(&(), window, cx);
                                                    }),
                                            ),
                                    )
                                    .when(groups_active, |this| {
                                        this.child(
                                            PleasantButton::new("btn-clear-groups")
                                                .xsmall()
                                                .icon(PleasantIcon::CLOSE)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.clear_types(cx);
                                                }))
                                                .with_tooltip(
                                                    "clear-groups-tip",
                                                    t!("tuning-search.filter.clear"),
                                                    false,
                                                ),
                                        )
                                    }),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .relative()
                                            .child(addons_tracker)
                                            .child(
                                                PleasantToggleButton::new("btn-filter-addons")
                                                    .checked(addons_active)
                                                    .label(t!("tuning-search.filter.addons"))
                                                    .on_change(move |_, window, cx| {
                                                        on_toggle_addons(&(), window, cx);
                                                    }),
                                            ),
                                    )
                                    .when(addons_active, |this| {
                                        this.child(
                                            PleasantButton::new("btn-clear-addons")
                                                .xsmall()
                                                .icon(PleasantIcon::CLOSE)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.clear_addons(cx);
                                                }))
                                                .with_tooltip(
                                                    "clear-addons-tip",
                                                    t!("tuning-search.filter.clear"),
                                                    false,
                                                ),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        v_flex()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .gap_2()
                            .child(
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
                                                    .text_size(spx(13.0))
                                                    .text_color(text_secondary)
                                                    .child(t!("tuning-search.processing")),
                                            )
                                            .into_any_element()
                                    } else {
                                        PleasantListBox::new((
                                            "search-results-list",
                                            self.results_generation,
                                        ))
                                        .size_full()
                                        .rounded(CONTROL_CORNER_RADIUS)
                                        .item_height(spx(48.0))
                                        .sticky_headers(true)
                                        .sticky_header_bg(bg_card)
                                        .empty_text(t!("tuning-search.empty"))
                                        .selected_index(self.selected_index)
                                        .items_grouped_sorted(
                                            self.results.clone(),
                                            |item| item.entry.instance,
                                            |item| item.group_name.clone(),
                                            |group, count, _window, _cx| {
                                                h_flex()
                                                    .w_full()
                                                    .justify_between()
                                                    .items_center()
                                                    .child(div().child(group.clone()))
                                                    .child(
                                                        div()
                                                            .text_size(spx(11.0))
                                                            .child(format!("{count}")),
                                                    )
                                            },
                                            move |item, _window, _cx| {
                                                let subtitle = if item.entry.class_name.is_empty() {
                                                    item.expansion_name.clone()
                                                } else {
                                                    format!(
                                                        "{}  •  {}",
                                                        item.expansion_name, item.entry.class_name
                                                    )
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
                                            },
                                        )
                                        .on_change(move |index, window, cx| {
                                            on_result_change(&index, window, cx);
                                        })
                                        .into_any_element()
                                    }),
                            )
                            .child(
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
                                                    .disabled(true)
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
                                    ),
                            )
                            .when(any_popup_open, |this| {
                                // Block hover/click interception on underlying list items and action buttons while a filter popup is open.
                                this.child(
                                    div()
                                        .id("search-popup-shield")
                                        .absolute()
                                        .inset_0()
                                        .size_full()
                                        .occlude(),
                                )
                            }),
                    ),
            )
            .child(self.render_groups_popup(groups_anchor, cx))
            .child(self.render_addons_popup(addons_anchor, rem_size, cx))
    }
}
