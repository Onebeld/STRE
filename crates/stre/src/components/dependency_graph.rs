use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use std::time::Instant;
use engine::database::{
    ResolvedResourceDependency, ResourceDependenciesBundle, XmlNameEntry,
};
use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_base::input::InputState;
use gpui_base::{h_flex, v_flex};
use pleasant_gpui::constants::CONTROL_CORNER_RADIUS;
use pleasant_gpui::controls::button::PleasantButton;
use pleasant_gpui::controls::context_menu::PleasantContextMenu;
use pleasant_gpui::controls::list_box::PleasantListBox;
use pleasant_gpui::controls::menu::PleasantMenuItem;
use pleasant_gpui::controls::numeric_up_down::PleasantNumericUpDown;
use pleasant_gpui::controls::popup::{use_anchor_bounds, PleasantPopup, PopupAlign, PopupPlacement};
use pleasant_gpui::controls::text_box::PleasantTextBox;
use pleasant_gpui::controls::toggle_button::PleasantToggleButton;
use pleasant_gpui::icons::PleasantIcon;
use pleasant_gpui::system_accent::SystemAccent;
use pleasant_gpui::theme::AppTheme;
use pleasant_gpui::utils::interactive::InteractiveExt;
use pleasant_gpui::utils::rem_scale::{spx, window_rem_scale};
use rust_i18n::t;
use crate::common::xml_actions::{export_tuning_xml, open_tuning_xml};
use crate::vectors::AppIcons;

const MIN_ZOOM: f32 = 0.15;
const MAX_ZOOM: f32 = 3.0;
const ZOOM_WHEEL_STEP: f32 = 1.12;
const HIDE_TEXT_ZOOM_THRESHOLD: f32 = 0.36;
const HIDE_TEXT_ANIM_DELTA: f32 = 0.008;

const CENTER_W: f32 = 250.0;
const CENTER_H: f32 = 96.0;
const CATEGORY_W: f32 = 210.0;
const CATEGORY_H: f32 = 54.0;
const CATEGORY_PITCH_X: f32 = 236.0;
const CATEGORY_Y_OFFSET: f32 = 168.0;

const CHILD_W: f32 = 210.0;
const CHILD_H: f32 = 66.0;
const CHILD_PITCH_X: f32 = 232.0;
const CHILD_Y_OFFSET: f32 = 308.0;
const MAX_VISIBLE_CHILDREN: usize = 5;

const GRID_BASE_STEP: f32 = 32.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependencyDirection {
    Incoming,
    Outgoing,
}

#[derive(Debug, Clone)]
pub struct GraphNodeInfo {
    pub instance: u64,
    pub name: String,
    pub instance_type: String,
    pub class_name: String,
    pub relative_package_path: String,
    pub is_known: bool,
    name_lower: String,
    type_lower: String,
    id_str: String,
}

impl GraphNodeInfo {
    pub fn from_center(instance: u64, entry: Option<XmlNameEntry>, unknown_label: &str) -> Self {
        match entry {
            Some(e) => {
                let instance_type = if e.instance_type.is_empty() {
                    unknown_label.to_string()
                } else {
                    e.instance_type
                };
                let name_lower = e.name.to_lowercase();
                let type_lower = instance_type.to_lowercase();
                Self {
                    instance: e.instance,
                    name: e.name,
                    instance_type,
                    class_name: e.class_name,
                    relative_package_path: e.relative_package_path,
                    is_known: true,
                    name_lower,
                    type_lower,
                    id_str: e.instance.to_string(),
                }
            }
            None => {
                let name = instance.to_string();
                let instance_type = unknown_label.to_string();
                let name_lower = name.to_lowercase();
                let type_lower = instance_type.to_lowercase();
                Self {
                    instance,
                    name,
                    instance_type,
                    class_name: String::new(),
                    relative_package_path: String::new(),
                    is_known: false,
                    name_lower,
                    type_lower,
                    id_str: instance.to_string(),
                }
            }
        }
    }

    pub fn from_resolved(
        neighbor_instance: u64,
        dep: ResolvedResourceDependency,
        unknown_label: &str,
    ) -> Self {
        let is_known = dep.target_name.is_some()
            && dep
                .target_package_path
                .as_deref()
                .is_some_and(|p| !p.is_empty());

        let name = dep
            .target_name
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| neighbor_instance.to_string());

        let instance_type = dep
            .target_instance_type
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| unknown_label.to_string());

        let name_lower = name.to_lowercase();
        let type_lower = instance_type.to_lowercase();

        Self {
            instance: neighbor_instance,
            name,
            instance_type,
            class_name: dep.target_class.unwrap_or_default(),
            relative_package_path: dep.target_package_path.unwrap_or_default(),
            is_known,
            name_lower,
            type_lower,
            id_str: neighbor_instance.to_string(),
        }
    }

    pub fn to_xml_name_entry(&self) -> Option<XmlNameEntry> {
        self.is_known.then(|| XmlNameEntry {
            instance: self.instance,
            name: self.name.clone(),
            class_name: self.class_name.clone(),
            instance_type: self.instance_type.clone(),
            relative_package_path: self.relative_package_path.clone(),
        })
    }

    fn matches_query(&self, terms: &[String]) -> bool {
        if terms.is_empty() {
            return false;
        }
        terms.iter().all(|term| {
            self.name_lower.contains(term)
                || self.type_lower.contains(term)
                || self.id_str.contains(term)
        })
    }
}

#[derive(Debug, Clone)]
pub struct CategoryGroup {
    pub direction: DependencyDirection,
    pub type_name: String,
    pub items: Vec<GraphNodeInfo>,
}

#[derive(Debug, Clone)]
pub struct GraphData {
    pub center: GraphNodeInfo,
    pub incoming_groups: Vec<CategoryGroup>,
    pub outgoing_groups: Vec<CategoryGroup>,
}

impl GraphData {
    pub fn from_bundle(bundle: ResourceDependenciesBundle, unknown_label: &str) -> Self {
        let center = GraphNodeInfo::from_center(bundle.instance, bundle.resource, unknown_label);

        let incoming_groups = group_dependencies(
            DependencyDirection::Incoming,
            bundle.instance,
            bundle.incoming_resources,
            true,
            unknown_label,
        );
        let outgoing_groups = group_dependencies(
            DependencyDirection::Outgoing,
            bundle.instance,
            bundle.outgoing_resources,
            false,
            unknown_label,
        );

        Self {
            center,
            incoming_groups,
            outgoing_groups,
        }
    }
}

fn group_dependencies(
    direction: DependencyDirection,
    center_instance: u64,
    deps: Vec<ResolvedResourceDependency>,
    is_incoming: bool,
    unknown_label: &str,
) -> Vec<CategoryGroup> {
    let mut seen = HashSet::new();
    let mut buckets: BTreeMap<String, Vec<GraphNodeInfo>> = BTreeMap::new();

    for dep in deps {
        let neighbor_id = if is_incoming {
            dep.source_instance
        } else {
            dep.target_instance
        };
        if neighbor_id == center_instance || !seen.insert(neighbor_id) {
            continue;
        }
        let info = GraphNodeInfo::from_resolved(neighbor_id, dep, unknown_label);
        buckets
            .entry(info.instance_type.clone())
            .or_default()
            .push(info);
    }

    let mut groups: Vec<CategoryGroup> = buckets
        .into_iter()
        .map(|(type_name, mut items)| {
            items.sort_by(|a, b| {
                a.name
                    .to_lowercase()
                    .cmp(&b.name.to_lowercase())
                    .then_with(|| a.instance.cmp(&b.instance))
            });
            CategoryGroup {
                direction,
                type_name,
                items,
            }
        })
        .collect();

    groups.sort_by(|a, b| a.type_name.to_lowercase().cmp(&b.type_name.to_lowercase()));
    groups
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExpandedCategory {
    direction: DependencyDirection,
    type_name: String,
}

#[derive(Clone, Copy)]
struct WorldRect {
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
}

impl WorldRect {
    fn intersects(&self, min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> bool {
        let half_w = self.w * 0.5;
        let half_h = self.h * 0.5;
        (self.cx + half_w) >= min_x
            && (self.cx - half_w) <= max_x
            && (self.cy + half_h) >= min_y
            && (self.cy - half_h) <= max_y
    }

    fn bounds_tuple(&self) -> (f32, f32, f32, f32) {
        let hw = self.w * 0.5;
        let hh = self.h * 0.5;
        (self.cx - hw, self.cy - hh, self.cx + hw, self.cy + hh)
    }
}

#[derive(Clone, Copy)]
struct EdgeSegment {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    highlighted: bool,
}

#[derive(Clone)]
struct DragPanState {
    start_screen: Point<Pixels>,
    start_pan_x: f32,
    start_pan_y: f32,
    did_drag: bool,
}

pub enum DependencyGraphEvent {
    NavigateToResource(u64),
}

pub struct DependencyGraph {
    data: Option<GraphData>,
    expanded: Option<ExpandedCategory>,

    pan_x: f32,
    pan_y: f32,
    target_pan_x: f32,
    target_pan_y: f32,
    zoom: f32,
    target_zoom: f32,
    last_anim_instant: Instant,
    pulse_start: Instant,

    viewport_bounds: Option<Bounds<Pixels>>,
    drag_pan: Option<DragPanState>,
    suppress_next_click: bool,

    search_popup_open: bool,
    search_input: Entity<InputState>,
    search_query: String,
    _search_sub: Subscription,

    menu_open: bool,
    menu_position: Option<Point<Pixels>>,

    hidden_popup_open: bool,
    hidden_popup_anchor: Option<Bounds<Pixels>>,
    hidden_items: Vec<GraphNodeInfo>,
    filtered_hidden_items: Rc<Vec<GraphNodeInfo>>,
    hidden_list_generation: u64,
    hidden_filter_input: Entity<InputState>,
    hidden_filter_query: String,
    _hidden_filter_sub: Subscription,

    node_menu_open: bool,
    node_menu_pos: Option<Point<Pixels>>,
    node_menu_target: Option<GraphNodeInfo>,
}

impl EventEmitter<DependencyGraphEvent> for DependencyGraph {}

impl DependencyGraph {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t!("graph.search.placeholder").to_string())
        });
        let _search_sub = cx.observe(&search_input, |this, input, cx| {
            let next = input.read(cx).value().trim().to_string();
            if next != this.search_query {
                this.search_query = next;
                this.focus_on_search_matches();
                cx.notify();
            }
        });

        let hidden_filter_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t!("graph.hidden-nodes.placeholder").to_string())
        });
        let _hidden_filter_sub = cx.observe(&hidden_filter_input, |this, input, cx| {
            let next = input.read(cx).value().trim().to_string();
            if next != this.hidden_filter_query {
                this.hidden_filter_query = next;
                this.rebuild_filtered_hidden_items();
                cx.notify();
            }
        });

        let now = Instant::now();
        Self {
            data: None,
            expanded: None,
            pan_x: 0.0,
            pan_y: 0.0,
            target_pan_x: 0.0,
            target_pan_y: 0.0,
            zoom: 1.0,
            target_zoom: 1.0,
            last_anim_instant: now,
            pulse_start: now,
            viewport_bounds: None,
            drag_pan: None,
            suppress_next_click: false,
            search_popup_open: false,
            search_input,
            search_query: String::new(),
            _search_sub,
            menu_open: false,
            menu_position: None,
            hidden_popup_open: false,
            hidden_popup_anchor: None,
            hidden_items: Vec::new(),
            filtered_hidden_items: Rc::new(Vec::new()),
            hidden_list_generation: 0,
            hidden_filter_input,
            hidden_filter_query: String::new(),
            _hidden_filter_sub,
            node_menu_open: false,
            node_menu_pos: None,
            node_menu_target: None,
        }
    }

    pub fn set_data(&mut self, data: GraphData, cx: &mut Context<Self>) {
        self.data = Some(data);
        self.expanded = None;
        self.hidden_popup_open = false;
        self.hidden_items.clear();
        self.filtered_hidden_items = Rc::new(Vec::new());
        self.hidden_list_generation = self.hidden_list_generation.wrapping_add(1);
        self.node_menu_open = false;
        self.target_pan_x = 0.0;
        self.target_pan_y = 0.0;
        self.target_zoom = 1.0;

        if !self.search_query.is_empty() {
            self.focus_on_search_matches();
        }
        cx.notify();
    }

    pub fn reset_zoom(&mut self, cx: &mut Context<Self>) {
        self.target_zoom = 1.0;
        cx.notify();
    }

    pub fn center_view(&mut self, cx: &mut Context<Self>) {
        self.target_pan_x = 0.0;
        self.target_pan_y = 0.0;
        cx.notify();
    }

    pub fn collapse_all(&mut self, cx: &mut Context<Self>) {
        self.expanded = None;
        self.hidden_popup_open = false;
        cx.notify();
    }

    fn search_terms(&self) -> Vec<String> {
        self.search_query
            .split_whitespace()
            .map(|t| t.to_lowercase())
            .filter(|t| !t.is_empty())
            .collect()
    }

    fn category_rect(direction: DependencyDirection, idx: usize, total: usize) -> WorldRect {
        let cx = (idx as f32 - (total as f32 - 1.0) * 0.5) * CATEGORY_PITCH_X;
        let cy = match direction {
            DependencyDirection::Incoming => -CATEGORY_Y_OFFSET,
            DependencyDirection::Outgoing => CATEGORY_Y_OFFSET,
        };
        WorldRect {
            cx,
            cy,
            w: CATEGORY_W,
            h: CATEGORY_H,
        }
    }

    fn expanded_child_rect(
        direction: DependencyDirection,
        cat_cx: f32,
        slot_idx: usize,
        slot_count: usize,
    ) -> WorldRect {
        let cx = cat_cx + (slot_idx as f32 - (slot_count as f32 - 1.0) * 0.5) * CHILD_PITCH_X;
        let cy = match direction {
            DependencyDirection::Incoming => -CHILD_Y_OFFSET,
            DependencyDirection::Outgoing => CHILD_Y_OFFSET,
        };
        WorldRect {
            cx,
            cy,
            w: CHILD_W,
            h: CHILD_H,
        }
    }

    fn focus_on_search_matches(&mut self) {
        let terms = self.search_terms();
        if terms.is_empty() {
            return;
        }
        let Some(ref data) = self.data else {
            return;
        };

        let mut bbox: Option<(f32, f32, f32, f32)> = None;

        let mut include_rect = |rect: WorldRect| {
            let (l, t, r, b) = rect.bounds_tuple();
            bbox = Some(match bbox {
                Some((min_x, min_y, max_x, max_y)) => {
                    (min_x.min(l), min_y.min(t), max_x.max(r), max_y.max(b))
                }
                None => (l, t, r, b),
            });
        };

        for group in data.incoming_groups.iter().chain(data.outgoing_groups.iter()) {
            let groups_slice = match group.direction {
                DependencyDirection::Incoming => &data.incoming_groups,
                DependencyDirection::Outgoing => &data.outgoing_groups,
            };
            let Some(cat_idx) = groups_slice
                .iter()
                .position(|g| g.type_name == group.type_name)
            else {
                continue;
            };
            let cat_rect = Self::category_rect(group.direction, cat_idx, groups_slice.len());
            let is_expanded = self.expanded.as_ref().is_some_and(|e| {
                e.direction == group.direction && e.type_name == group.type_name
            });

            if is_expanded {
                let visible_count = group.items.len().min(MAX_VISIBLE_CHILDREN);
                let has_overflow = group.items.len() > MAX_VISIBLE_CHILDREN;
                let slot_count = visible_count + usize::from(has_overflow);

                for (slot, item) in group.items.iter().take(visible_count).enumerate() {
                    if item.matches_query(&terms) {
                        include_rect(Self::expanded_child_rect(
                            group.direction,
                            cat_rect.cx,
                            slot,
                            slot_count,
                        ));
                    }
                }
                if has_overflow
                    && group.items[MAX_VISIBLE_CHILDREN..]
                        .iter()
                        .any(|item| item.matches_query(&terms))
                {
                    include_rect(Self::expanded_child_rect(
                        group.direction,
                        cat_rect.cx,
                        visible_count,
                        slot_count,
                    ));
                }
                let type_lower = group.type_name.to_lowercase();
                if terms.iter().all(|t| type_lower.contains(t)) {
                    include_rect(cat_rect);
                }
            } else {
                let type_lower = group.type_name.to_lowercase();
                let cat_matches = terms.iter().all(|t| type_lower.contains(t))
                    || group.items.iter().any(|item| item.matches_query(&terms));
                if cat_matches {
                    include_rect(cat_rect);
                }
            }
        }

        drop(include_rect);
        if bbox.is_none() && data.center.matches_query(&terms) {
            bbox = Some(
                WorldRect {
                    cx: 0.0,
                    cy: 0.0,
                    w: CENTER_W,
                    h: CENTER_H,
                }
                .bounds_tuple(),
            );
        }

        let Some((min_x, min_y, max_x, max_y)) = bbox else {
            return;
        };

        self.target_pan_x = (min_x + max_x) * 0.5;
        self.target_pan_y = (min_y + max_y) * 0.5;

        if let Some(vp) = self.viewport_bounds {
            let vw = f32::from(vp.size.width).max(200.0);
            let vh = f32::from(vp.size.height).max(200.0);
            let box_w = (max_x - min_x).max(160.0) + 140.0;
            let box_h = (max_y - min_y).max(100.0) + 140.0;
            let fit_x = vw / box_w;
            let fit_y = vh / box_h;
            self.target_zoom = fit_x.min(fit_y).clamp(0.25, 1.35);
        }
    }

    fn toggle_category(&mut self, direction: DependencyDirection, type_name: String, cx: &mut Context<Self>) {
        let next = ExpandedCategory {
            direction,
            type_name,
        };
        if self.expanded.as_ref() == Some(&next) {
            self.expanded = None;
        } else {
            self.expanded = Some(next);
        }
        self.hidden_popup_open = false;
        cx.notify();
    }

    fn rebuild_filtered_hidden_items(&mut self) {
        let filter_terms: Vec<String> = self
            .hidden_filter_query
            .split_whitespace()
            .map(|t| t.to_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        let filtered: Vec<GraphNodeInfo> = self
            .hidden_items
            .iter()
            .filter(|item| filter_terms.is_empty() || item.matches_query(&filter_terms))
            .cloned()
            .collect();
        self.filtered_hidden_items = Rc::new(filtered);
        self.hidden_list_generation = self.hidden_list_generation.wrapping_add(1);
    }

    fn open_hidden_nodes(
        &mut self,
        items: Vec<GraphNodeInfo>,
        anchor: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.hidden_items = items;
        self.hidden_popup_anchor = Some(anchor);
        self.hidden_popup_open = true;
        self.hidden_filter_query.clear();
        self.rebuild_filtered_hidden_items();
        self.hidden_filter_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }

    fn open_node_context_menu(
        &mut self,
        node: GraphNodeInfo,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.node_menu_target = Some(node);
        self.node_menu_pos = Some(position);
        self.node_menu_open = true;
        self.menu_open = false;
        cx.notify();
    }

    fn consume_drag_suppression(&mut self) -> bool {
        let suppressed = self.suppress_next_click;
        self.suppress_next_click = false;
        suppressed
    }

    fn step_animations(&mut self, window: &mut Window) -> (bool, bool, f32) {
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.last_anim_instant)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_anim_instant = now;

        let alpha = 1.0 - (-15.0 * dt).exp();
        let zoom_diff = (self.zoom - self.target_zoom).abs();
        let pan_x_diff = (self.pan_x - self.target_pan_x).abs();
        let pan_y_diff = (self.pan_y - self.target_pan_y).abs();

        let camera_animating = zoom_diff > 0.0008 || pan_x_diff > 0.25 || pan_y_diff > 0.25;
        if camera_animating {
            self.zoom += (self.target_zoom - self.zoom) * alpha;
            self.pan_x += (self.target_pan_x - self.pan_x) * alpha;
            self.pan_y += (self.target_pan_y - self.pan_y) * alpha;

            if (self.zoom - self.target_zoom).abs() <= 0.0008 {
                self.zoom = self.target_zoom;
            }
            if (self.pan_x - self.target_pan_x).abs() <= 0.25 {
                self.pan_x = self.target_pan_x;
            }
            if (self.pan_y - self.target_pan_y).abs() <= 0.25 {
                self.pan_y = self.target_pan_y;
            }
        }

        let is_zooming =
            (self.zoom - self.target_zoom).abs() > HIDE_TEXT_ANIM_DELTA
                || self.zoom < HIDE_TEXT_ZOOM_THRESHOLD;

        let pulse_t = now.saturating_duration_since(self.pulse_start).as_secs_f32();
        let pulse = 0.5 + 0.5 * (pulse_t * 5.0).sin();

        if camera_animating {
            window.request_animation_frame();
        }

        (camera_animating, is_zooming, pulse)
    }

    fn world_to_screen(
        &self,
        wx: f32,
        wy: f32,
        vp_center_x: f32,
        vp_center_y: f32,
        scale: f32,
    ) -> (f32, f32) {
        let sx = vp_center_x + (wx - self.pan_x) * scale;
        let sy = vp_center_y + (wy - self.pan_y) * scale;
        (sx, sy)
    }

    fn render_toolbar(
        &self,
        search_tracker: AnyElement,
        menu_tracker: AnyElement,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let bg_card = theme.colors.background_color_2();
        let text_secondary = theme.colors.text_color_2();
        let zoom_pct = f64::from((self.zoom * 100.0).round());

        let (node_name, node_type, node_instance) = match &self.data {
            Some(d) => (
                d.center.name.clone(),
                d.center.instance_type.clone(),
                d.center.instance.to_string(),
            ),
            None => (
                SharedString::from("").to_string(),
                SharedString::from("").to_string(),
                String::new(),
            ),
        };

        let on_search_toggle = cx.listener(|this, _: &(), window, cx| {
            this.search_popup_open = !this.search_popup_open;
            if this.search_popup_open {
                this.search_input.focus_handle(cx).focus(window, cx);
            }
            cx.notify();
        });

        h_flex()
            .bg(bg_card)
            .rounded(CONTROL_CORNER_RADIUS)
            .h(spx(52.0))
            .px(spx(10.0))
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(spx(10.0))
                    .child(
                        PleasantNumericUpDown::new("graph-zoom-nud")
                            .w(spx(124.0))
                            .icon(PleasantIcon::SEARCH)
                            .format_string("{}%")
                            .minimum((MIN_ZOOM * 100.0) as f64)
                            .maximum((MAX_ZOOM * 100.0) as f64)
                            .increment(10.0)
                            .decimals(Some(0))
                            .value(Some(zoom_pct))
                            .on_change({
                                let view = cx.entity().downgrade();
                                move |val, _window, cx| {
                                    if let Some(pct) = val {
                                        let _ = view.update(cx, |this, cx| {
                                            this.target_zoom = ((pct as f32) / 100.0)
                                                .clamp(MIN_ZOOM, MAX_ZOOM);
                                            cx.notify();
                                        });
                                    }
                                }
                            }),
                    )
                    .when(!node_instance.is_empty(), |row| {
                        row.child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap(spx(8.0))
                                .child(
                                    AppIcons::GRAPH_HUB
                                        .view()
                                        .size(spx(16.0))
                                        .text_color(text_secondary),
                                )
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(spx(13.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .truncate()
                                                .child(node_name),
                                        )
                                        .child(
                                            div()
                                                .text_size(spx(11.0))
                                                .text_color(text_secondary)
                                                .truncate()
                                                .child(format!(
                                                    "{}  |  {}",
                                                    t!("graph.type-label", type_name = node_type),
                                                    t!(
                                                        "graph.instance-label",
                                                        instance = node_instance
                                                    )
                                                )),
                                        ),
                                ),
                        )
                    }),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(spx(6.0))
                    .child(
                        div()
                            .relative()
                            .child(search_tracker)
                            .child(
                                PleasantToggleButton::new("btn-graph-search")
                                    .checked(self.search_popup_open)
                                    .icon(PleasantIcon::SEARCH)
                                    .label(t!("graph.search.button"))
                                    .on_change(move |_, window, cx| {
                                        on_search_toggle(&(), window, cx);
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .child(menu_tracker)
                            .child(
                                PleasantButton::new("btn-graph-menu")
                                    .icon(AppIcons::MENU)
                                    .label(t!("graph.menu.button"))
                                    .on_click(cx.listener(|this, ev: &ClickEvent, _window, cx| {
                                        this.menu_position = Some(ev.position());
                                        this.menu_open = !this.menu_open;
                                        this.node_menu_open = false;
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
    }

    fn render_search_popup(
        &self,
        search_anchor: Option<Bounds<Pixels>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let text_secondary = theme.colors.text_color_2();
        let view_dismiss = cx.entity().downgrade();

        PleasantPopup::new("graph-search-popup")
            .open(self.search_popup_open)
            .anchor_bounds(search_anchor)
            .placement(PopupPlacement::Bottom)
            .align(PopupAlign::End)
            .match_anchor_width(false)
            .min_w(spx(270.0))
            .max_width(spx(300.0))
            .on_dismiss(move |_, cx| {
                let _ = view_dismiss.update(cx, |this, cx| {
                    this.search_popup_open = false;
                    cx.notify();
                });
            })
            .child(
                v_flex()
                    .w(spx(270.0))
                    .p(spx(12.0))
                    .gap(spx(8.0))
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(spx(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(t!("graph.search.title")),
                            )
                            .child(
                                PleasantButton::new("btn-close-graph-search")
                                    .app_bar()
                                    .xsmall()
                                    .icon(PleasantIcon::CLOSE)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.search_popup_open = false;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        PleasantTextBox::new("graph-search-input", &self.search_input)
                            .clearable(true)
                            .w_full()
                            .inner_left(
                                PleasantIcon::SEARCH
                                    .view()
                                    .size(spx(14.0))
                                    .ml(spx(8.0))
                                    .text_color(text_secondary),
                            ),
                    ),
            )
    }

    fn render_hidden_nodes_popup(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let bg_card = theme.colors.background_color_2();
        let border = theme.colors.control_border_color();
        let text_secondary = theme.colors.text_color_2();
        let warning_color = theme.colors.caution_color();

        let main_terms = self.search_terms();
        let filtered = self.filtered_hidden_items.clone();
        let filtered_len = filtered.len();
        let items_for_click = filtered.clone();
        let view_dismiss = cx.entity().downgrade();
        let view_click = cx.entity().downgrade();
        let view_ctx = cx.entity().downgrade();

        PleasantPopup::new("graph-hidden-nodes-popup")
            .open(self.hidden_popup_open)
            .anchor_bounds(self.hidden_popup_anchor)
            .placement(PopupPlacement::Auto)
            .align(PopupAlign::Center)
            .match_anchor_width(false)
            .min_w(spx(320.0))
            .max_width(spx(380.0))
            .on_dismiss(move |_, cx| {
                let _ = view_dismiss.update(cx, |this, cx| {
                    this.hidden_popup_open = false;
                    cx.notify();
                });
            })
            .child(
                v_flex()
                    .w(spx(340.0))
                    .p(spx(12.0))
                    .gap(spx(8.0))
                    .child(
                        div()
                            .text_size(spx(15.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t!("graph.hidden-nodes.title")),
                    )
                    .child(
                        PleasantTextBox::new("hidden-nodes-search", &self.hidden_filter_input)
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
                        PleasantListBox::new(("hidden-nodes-list", self.hidden_list_generation))
                            .w_full()
                            .h(spx(270.0))
                            .item_height(spx(54.0))
                            .entrance_animation(false)
                            .reposition_animation(false)
                            .empty_text(t!("graph.hidden-nodes.empty"))
                            .items_fn(filtered_len, move |idx, _, _| {
                                let Some(item) = filtered.get(idx) else {
                                    return div().into_any_element();
                                };
                                let is_warn =
                                    !main_terms.is_empty() && item.matches_query(&main_terms);
                                let item_for_menu = item.clone();
                                let view_ctx = view_ctx.clone();
                                let border_col = if is_warn { warning_color } else { border };

                                v_flex()
                                    .w_full()
                                    .px(spx(8.0))
                                    .py(spx(4.0))
                                    .rounded(CONTROL_CORNER_RADIUS)
                                    .when(is_warn, |d| {
                                        d.bg(bg_card).border_1().border_color(border_col)
                                    })
                                    .on_mouse_down(MouseButton::Right, move |ev, _, cx| {
                                        cx.stop_propagation();
                                        let _ = view_ctx.update(cx, |this, cx| {
                                            this.open_node_context_menu(
                                                item_for_menu.clone(),
                                                ev.position,
                                                cx,
                                            );
                                        });
                                    })
                                    .child(
                                        div()
                                            .text_size(spx(13.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .truncate()
                                            .child(item.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(spx(11.0))
                                            .text_color(text_secondary)
                                            .truncate()
                                            .child(format!(
                                                "{}  |  {}",
                                                t!(
                                                    "graph.type-label",
                                                    type_name = item.instance_type
                                                ),
                                                t!("graph.instance-label", instance = item.instance)
                                            )),
                                    )
                                    .into_any_element()
                            })
                            .on_item_click(move |idx, _, cx| {
                                if let Some(item) = items_for_click.get(idx) {
                                    let instance = item.instance;
                                    let _ = view_click.update(cx, |this, cx| {
                                        this.hidden_popup_open = false;
                                        cx.emit(DependencyGraphEvent::NavigateToResource(instance));
                                    });
                                }
                            }),
                    ),
            )
    }

    fn render_menu_context(&self, menu_anchor: Option<Bounds<Pixels>>, cx: &mut Context<Self>) -> impl IntoElement {
        let view_reset = cx.entity().downgrade();
        let view_center = cx.entity().downgrade();
        let view_collapse = cx.entity().downgrade();
        let view_dismiss = cx.entity().downgrade();

        let pos = menu_anchor
            .map(|b| point(b.left(), b.bottom() + px(4.0)))
            .or(self.menu_position);

        PleasantContextMenu::new("graph-toolbar-menu")
            .open(self.menu_open)
            .position(pos)
            .on_dismiss(move |_, cx| {
                let _ = view_dismiss.update(cx, |this, cx| {
                    this.menu_open = false;
                    cx.notify();
                });
            })
            .item(
                PleasantMenuItem::item(t!("graph.menu.reset-zoom")).on_click(move |_, cx| {
                    let _ = view_reset.update(cx, |this, cx| {
                        this.menu_open = false;
                        this.reset_zoom(cx);
                    });
                }),
            )
            .item(
                PleasantMenuItem::item(t!("graph.menu.center-view")).on_click(move |_, cx| {
                    let _ = view_center.update(cx, |this, cx| {
                        this.menu_open = false;
                        this.center_view(cx);
                    });
                }),
            )
            .item(
                PleasantMenuItem::item(t!("graph.menu.collapse-all"))
                    .disabled(self.expanded.is_none())
                    .on_click(move |_, cx| {
                        let _ = view_collapse.update(cx, |this, cx| {
                            this.menu_open = false;
                            this.collapse_all(cx);
                        });
                    }),
            )
    }

    fn render_node_context_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let target = self.node_menu_target.clone();
        let xml_entry = target.as_ref().and_then(GraphNodeInfo::to_xml_name_entry);
        let can_extract = xml_entry.is_some();

        let entry_open = xml_entry.clone();
        let entry_export = xml_entry;
        let view_dismiss = cx.entity().downgrade();
        let view_open = cx.entity().downgrade();
        let view_export = cx.entity().downgrade();

        PleasantContextMenu::new("graph-node-context-menu")
            .open(self.node_menu_open)
            .position(self.node_menu_pos)
            .on_dismiss(move |_, cx| {
                let _ = view_dismiss.update(cx, |this, cx| {
                    this.node_menu_open = false;
                    cx.notify();
                });
            })
            .item(
                PleasantMenuItem::item(t!("tuning-search.actions.open-xml"))
                    .disabled(true)
                    .on_click(move |window, cx| {
                        let _ = view_open.update(cx, |this, cx| {
                            this.node_menu_open = false;
                            cx.notify();
                        });
                        if let Some(ref entry) = entry_open {
                            open_tuning_xml(entry.clone(), window, cx);
                        }
                    }),
            )
            .item(
                PleasantMenuItem::item(t!("tuning-search.actions.export-xml"))
                    .disabled(!can_extract)
                    .on_click(move |window, cx| {
                        let _ = view_export.update(cx, |this, cx| {
                            this.node_menu_open = false;
                            cx.notify();
                        });
                        if let Some(ref entry) = entry_export {
                            export_tuning_xml(entry.clone(), window, cx);
                        }
                    }),
            )
    }
}

impl Render for DependencyGraph {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (_animating, hide_text, pulse) = self.step_animations(window);
        let rem_scale = window_rem_scale(window);
        let scale = self.zoom * rem_scale;

        let theme = cx.global::<AppTheme>().clone();
        let accent = *cx.global::<SystemAccent>();
        let canvas_bg = theme.colors.background_color_1();
        let node_bg = theme.colors.control_color_1();
        let node_hover_bg = theme.colors.control_color_2();
        let node_border = theme.colors.control_border_color();
        let text_primary = theme.colors.text_color_1();
        let text_secondary = theme.colors.text_color_2();
        let warning_color = theme.colors.caution_color();
        let edge_color = hsla(0.0, 0.0, 0.55, if theme.is_dark { 0.45 } else { 0.55 });
        let dot_color = hsla(0.0, 0.0, 0.55, if theme.is_dark { 0.16 } else { 0.22 });

        let (search_anchor, search_tracker) = use_anchor_bounds("anchor-graph-search", window, cx);
        let (menu_anchor, menu_tracker) = use_anchor_bounds("anchor-graph-menu", window, cx);

        let search_terms = self.search_terms();
        let pulse_scale = 1.0 + 0.045 * pulse;
        let has_any_search_match = !search_terms.is_empty()
            && self.data.as_ref().is_some_and(|data| {
                data.center.matches_query(&search_terms)
                    || data
                        .incoming_groups
                        .iter()
                        .chain(data.outgoing_groups.iter())
                        .any(|g| {
                            let type_lower = g.type_name.to_lowercase();
                            search_terms.iter().all(|t| type_lower.contains(t))
                                || g.items.iter().any(|item| item.matches_query(&search_terms))
                        })
            });
        if has_any_search_match {
            window.request_animation_frame();
        }

        let mut visible_nodes: Vec<AnyElement> = Vec::new();
        let mut edges: Vec<EdgeSegment> = Vec::new();

        if let (Some(vp), Some(data)) = (self.viewport_bounds, self.data.as_ref()) {
            let vp_left = f32::from(vp.left());
            let vp_top = f32::from(vp.top());
            let vw = f32::from(vp.size.width);
            let vh = f32::from(vp.size.height);
            let vp_cx = vw * 0.5;
            let vp_cy = vh * 0.5;

            let half_w = (vw * 0.5) / scale + 60.0;
            let half_h = (vh * 0.5) / scale + 60.0;
            let vis_min_x = self.pan_x - half_w;
            let vis_max_x = self.pan_x + half_w;
            let vis_min_y = self.pan_y - half_h;
            let vis_max_y = self.pan_y + half_h;

            let center_rect = WorldRect {
                cx: 0.0,
                cy: 0.0,
                w: CENTER_W,
                h: CENTER_H,
            };

            if center_rect.intersects(vis_min_x, vis_min_y, vis_max_x, vis_max_y) {
                let (sx, sy) = self.world_to_screen(0.0, 0.0, vp_cx, vp_cy, scale);
                let center_matches = data.center.matches_query(&search_terms);
                let node_scale = if center_matches { pulse_scale } else { 1.0 };
                let sw = CENTER_W * scale * node_scale;
                let sh = CENTER_H * scale * node_scale;
                let center_info = data.center.clone();
                let border_col = if center_matches {
                    warning_color
                } else {
                    accent.color
                };

                visible_nodes.push(
                    div()
                        .id("graph-node-center")
                        .absolute()
                        .left(px(sx - sw * 0.5))
                        .top(px(sy - sh * 0.5))
                        .w(px(sw))
                        .h(px(sh))
                        .px(px((12.0 * scale).max(4.0)))
                        .rounded(px((8.0 * scale).clamp(2.0, 12.0)))
                        .bg(node_bg)
                        .border_2()
                        .border_color(border_col)
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.open_node_context_menu(center_info.clone(), ev.position, cx);
                            }),
                        )
                        .when(!hide_text, |this| {
                            this.child(
                                div()
                                    .w_full()
                                    .text_center()
                                    .text_size(px((13.0 * scale).clamp(6.0, 22.0)))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(text_primary)
                                    .truncate()
                                    .child(data.center.name.clone()),
                            )
                        })
                        .into_any_element(),
                );
            }

            let all_groups: Vec<(&CategoryGroup, usize, usize)> = data
                .incoming_groups
                .iter()
                .enumerate()
                .map(|(i, g)| (g, i, data.incoming_groups.len()))
                .chain(
                    data.outgoing_groups
                        .iter()
                        .enumerate()
                        .map(|(i, g)| (g, i, data.outgoing_groups.len())),
                )
                .collect();

            for (group, cat_idx, total_in_dir) in all_groups {
                let cat_rect = Self::category_rect(group.direction, cat_idx, total_in_dir);
                let is_expanded = self.expanded.as_ref().is_some_and(|e| {
                    e.direction == group.direction && e.type_name == group.type_name
                });

                let (edge_y0, edge_y1) = match group.direction {
                    DependencyDirection::Incoming => {
                        (-CENTER_H * 0.5, cat_rect.cy + CATEGORY_H * 0.5)
                    }
                    DependencyDirection::Outgoing => {
                        (CENTER_H * 0.5, cat_rect.cy - CATEGORY_H * 0.5)
                    }
                };

                let e_min_x = 0.0_f32.min(cat_rect.cx);
                let e_max_x = 0.0_f32.max(cat_rect.cx);
                let e_min_y = edge_y0.min(edge_y1);
                let e_max_y = edge_y0.max(edge_y1);
                if e_max_x >= vis_min_x
                    && e_min_x <= vis_max_x
                    && e_max_y >= vis_min_y
                    && e_min_y <= vis_max_y
                {
                    edges.push(EdgeSegment {
                        x0: 0.0,
                        y0: edge_y0,
                        x1: cat_rect.cx,
                        y1: edge_y1,
                        highlighted: is_expanded,
                    });
                }

                let type_matches = !search_terms.is_empty()
                    && search_terms
                        .iter()
                        .all(|t| group.type_name.to_lowercase().contains(t));
                let any_item_matches = !search_terms.is_empty()
                    && group.items.iter().any(|item| item.matches_query(&search_terms));
                let cat_highlighted = if is_expanded {
                    type_matches
                } else {
                    type_matches || any_item_matches
                };

                if cat_rect.intersects(vis_min_x, vis_min_y, vis_max_x, vis_max_y) {
                    let (sx, sy) =
                        self.world_to_screen(cat_rect.cx, cat_rect.cy, vp_cx, vp_cy, scale);
                    let node_scale = if cat_highlighted { pulse_scale } else { 1.0 };
                    let sw = CATEGORY_W * scale * node_scale;
                    let sh = CATEGORY_H * scale * node_scale;
                    let dir = group.direction;
                    let type_name = group.type_name.clone();
                    let label = format!("{} ({})", group.type_name, group.items.len());

                    let (bg, fg, border_col, border_w) = if is_expanded {
                        (
                            accent.light_2,
                            accent.light_2_foreground,
                            if cat_highlighted {
                                warning_color
                            } else {
                                accent.color
                            },
                            if cat_highlighted { 2.0 } else { 1.0 },
                        )
                    } else if cat_highlighted {
                        (node_bg, text_primary, warning_color, 2.0)
                    } else {
                        (node_bg, text_primary, node_border, 1.0)
                    };

                    let chevron_rot = match (dir, is_expanded) {
                        (DependencyDirection::Incoming, true)
                        | (DependencyDirection::Outgoing, false) => 0.0_f32,
                        (DependencyDirection::Incoming, false)
                        | (DependencyDirection::Outgoing, true) => 180.0_f32,
                    };

                    visible_nodes.push(
                        div()
                            .id((
                                if dir == DependencyDirection::Incoming {
                                    "graph-cat-in"
                                } else {
                                    "graph-cat-out"
                                },
                                cat_idx,
                            ))
                            .absolute()
                            .left(px(sx - sw * 0.5))
                            .top(px(sy - sh * 0.5))
                            .w(px(sw))
                            .h(px(sh))
                            .px(px((10.0 * scale).max(4.0)))
                            .rounded(px((8.0 * scale).clamp(2.0, 12.0)))
                            .bg(bg)
                            .when(border_w > 1.5, |d| d.border_2())
                            .when(border_w <= 1.5, |d| d.border_1())
                            .border_color(border_col)
                            .cursor_pointer()
                            .when(!is_expanded, |d| d.hover(|s| s.bg(node_hover_bg)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px((6.0 * scale).max(2.0)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if this.consume_drag_suppression() {
                                    return;
                                }
                                this.toggle_category(dir, type_name.clone(), cx);
                            }))
                            .when(!hide_text, |this| {
                                this.child(
                                    div()
                                        .text_size(px((12.0 * scale).clamp(6.0, 20.0)))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .truncate()
                                        .child(label),
                                )
                                .child(
                                    PleasantIcon::CHEVRON_DOWN
                                        .view()
                                        .size(px((12.0 * scale).clamp(6.0, 18.0)))
                                        .rotate_deg(chevron_rot)
                                        .text_color(fg),
                                )
                            })
                            .into_any_element(),
                    );
                }

                if is_expanded {
                    let visible_count = group.items.len().min(MAX_VISIBLE_CHILDREN);
                    let has_overflow = group.items.len() > MAX_VISIBLE_CHILDREN;
                    let slot_count = visible_count + usize::from(has_overflow);

                    let cat_anchor_y = match group.direction {
                        DependencyDirection::Incoming => cat_rect.cy - CATEGORY_H * 0.5,
                        DependencyDirection::Outgoing => cat_rect.cy + CATEGORY_H * 0.5,
                    };

                    for (slot, item) in group.items.iter().take(visible_count).enumerate() {
                        let child_rect = Self::expanded_child_rect(
                            group.direction,
                            cat_rect.cx,
                            slot,
                            slot_count,
                        );
                        let child_anchor_y = match group.direction {
                            DependencyDirection::Incoming => child_rect.cy + CHILD_H * 0.5,
                            DependencyDirection::Outgoing => child_rect.cy - CHILD_H * 0.5,
                        };

                        let e_min_x = cat_rect.cx.min(child_rect.cx);
                        let e_max_x = cat_rect.cx.max(child_rect.cx);
                        let e_min_y = cat_anchor_y.min(child_anchor_y);
                        let e_max_y = cat_anchor_y.max(child_anchor_y);
                        if e_max_x >= vis_min_x
                            && e_min_x <= vis_max_x
                            && e_max_y >= vis_min_y
                            && e_min_y <= vis_max_y
                        {
                            edges.push(EdgeSegment {
                                x0: cat_rect.cx,
                                y0: cat_anchor_y,
                                x1: child_rect.cx,
                                y1: child_anchor_y,
                                highlighted: false,
                            });
                        }

                        if child_rect.intersects(vis_min_x, vis_min_y, vis_max_x, vis_max_y) {
                            let (sx, sy) = self.world_to_screen(
                                child_rect.cx,
                                child_rect.cy,
                                vp_cx,
                                vp_cy,
                                scale,
                            );
                            let child_matches = item.matches_query(&search_terms);
                            let node_scale = if child_matches { pulse_scale } else { 1.0 };
                            let sw = CHILD_W * scale * node_scale;
                            let sh = CHILD_H * scale * node_scale;
                            let instance = item.instance;
                            let item_for_ctx = item.clone();
                            let border_col = if child_matches {
                                warning_color
                            } else {
                                node_border
                            };

                            visible_nodes.push(
                                div()
                                    .id(("graph-child-node", slot))
                                    .absolute()
                                    .left(px(sx - sw * 0.5))
                                    .top(px(sy - sh * 0.5))
                                    .w(px(sw))
                                    .h(px(sh))
                                    .px(px((10.0 * scale).max(4.0)))
                                    .rounded(px((8.0 * scale).clamp(2.0, 12.0)))
                                    .bg(node_bg)
                                    .when(child_matches, |d| d.border_2())
                                    .when(!child_matches, |d| d.border_1())
                                    .border_color(border_col)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(node_hover_bg))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.consume_drag_suppression() {
                                            return;
                                        }
                                        cx.emit(DependencyGraphEvent::NavigateToResource(instance));
                                    }))
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                                            cx.stop_propagation();
                                            this.open_node_context_menu(
                                                item_for_ctx.clone(),
                                                ev.position,
                                                cx,
                                            );
                                        }),
                                    )
                                    .when(!hide_text, |this| {
                                        this.child(
                                            div()
                                                .w_full()
                                                .text_center()
                                                .text_size(px((12.0 * scale).clamp(6.0, 19.0)))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(text_primary)
                                                .truncate()
                                                .child(item.name.clone()),
                                        )
                                    })
                                    .into_any_element(),
                            );
                        }
                    }

                    if has_overflow {
                        let overflow_rect = Self::expanded_child_rect(
                            group.direction,
                            cat_rect.cx,
                            visible_count,
                            slot_count,
                        );
                        let overflow_anchor_y = match group.direction {
                            DependencyDirection::Incoming => overflow_rect.cy + CHILD_H * 0.5,
                            DependencyDirection::Outgoing => overflow_rect.cy - CHILD_H * 0.5,
                        };
                        edges.push(EdgeSegment {
                            x0: cat_rect.cx,
                            y0: cat_anchor_y,
                            x1: overflow_rect.cx,
                            y1: overflow_anchor_y,
                            highlighted: false,
                        });

                        if overflow_rect.intersects(vis_min_x, vis_min_y, vis_max_x, vis_max_y) {
                            let (sx, sy) = self.world_to_screen(
                                overflow_rect.cx,
                                overflow_rect.cy,
                                vp_cx,
                                vp_cy,
                                scale,
                            );
                            let remaining_items: Vec<GraphNodeInfo> =
                                group.items[MAX_VISIBLE_CHILDREN..].to_vec();
                            let overflow_matches = !search_terms.is_empty()
                                && remaining_items
                                    .iter()
                                    .any(|item| item.matches_query(&search_terms));
                            let node_scale = if overflow_matches { pulse_scale } else { 1.0 };
                            let sw = CHILD_W * scale * node_scale;
                            let sh = CHILD_H * scale * node_scale;
                            let remaining_count = remaining_items.len();
                            let border_col = if overflow_matches {
                                warning_color
                            } else {
                                node_border
                            };

                            let anchor_bounds = Bounds::new(
                                point(px(vp_left + sx - sw * 0.5), px(vp_top + sy - sh * 0.5)),
                                size(px(sw), px(sh)),
                            );

                            visible_nodes.push(
                                div()
                                    .id("graph-overflow-node")
                                    .absolute()
                                    .left(px(sx - sw * 0.5))
                                    .top(px(sy - sh * 0.5))
                                    .w(px(sw))
                                    .h(px(sh))
                                    .px(px((10.0 * scale).max(4.0)))
                                    .rounded(px((8.0 * scale).clamp(2.0, 12.0)))
                                    .bg(node_bg)
                                    .when(overflow_matches, |d| d.border_2())
                                    .when(!overflow_matches, |d| d.border_1())
                                    .border_color(border_col)
                                    .cursor_pointer()
                                    .hover(|s| s.bg(node_hover_bg))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if this.consume_drag_suppression() {
                                            return;
                                        }
                                        this.open_hidden_nodes(
                                            remaining_items.clone(),
                                            anchor_bounds,
                                            window,
                                            cx,
                                        );
                                    }))
                                    .when(!hide_text, |this| {
                                        this.child(
                                            div()
                                                .w_full()
                                                .text_center()
                                                .text_size(px((12.0 * scale).clamp(6.0, 19.0)))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(text_primary)
                                                .truncate()
                                                .child(t!("graph.more-items", count = remaining_count)),
                                        )
                                    })
                                    .into_any_element(),
                            );
                        }
                    }
                }
            }
        }

        let pan_x = self.pan_x;
        let pan_y = self.pan_y;
        let view_for_bounds = cx.entity().downgrade();
        let accent_edge: Hsla = accent.color.into();

        let background_canvas = canvas(
            move |bounds, _, cx| {
                let _ = view_for_bounds.update(cx, |this, cx| {
                    let changed = this.viewport_bounds != Some(bounds);
                    if changed {
                        this.viewport_bounds = Some(bounds);
                        if !this.search_query.is_empty() {
                            this.focus_on_search_matches();
                        }
                        cx.notify();
                    }
                });
            },
            move |bounds, _, window, _cx| {
                let vp_left = f32::from(bounds.left());
                let vp_top = f32::from(bounds.top());
                let vw = f32::from(bounds.size.width);
                let vh = f32::from(bounds.size.height);
                if vw <= 0.0 || vh <= 0.0 {
                    return;
                }
                let vp_cx = vp_left + vw * 0.5;
                let vp_cy = vp_top + vh * 0.5;

                // Dotted grid
                let mut grid_step = GRID_BASE_STEP;
                while grid_step * scale < 16.0 {
                    grid_step *= 2.0;
                }
                let half_w = (vw * 0.5) / scale;
                let half_h = (vh * 0.5) / scale;
                let start_gx = ((pan_x - half_w) / grid_step).floor() as i32;
                let end_gx = ((pan_x + half_w) / grid_step).ceil() as i32;
                let start_gy = ((pan_y - half_h) / grid_step).floor() as i32;
                let end_gy = ((pan_y + half_h) / grid_step).ceil() as i32;

                let dot_size = (2.0 * scale.sqrt()).clamp(1.2, 3.0);
                let dot_r = dot_size * 0.5;
                for gx in start_gx..=end_gx {
                    let sx = vp_cx + (gx as f32 * grid_step - pan_x) * scale;
                    for gy in start_gy..=end_gy {
                        let sy = vp_cy + (gy as f32 * grid_step - pan_y) * scale;
                        window.paint_quad(quad(
                            Bounds::new(
                                point(px(sx - dot_r), px(sy - dot_r)),
                                size(px(dot_size), px(dot_size)),
                            ),
                            Corners::all(px(dot_r)),
                            dot_color,
                            Edges::default(),
                            transparent_black(),
                            BorderStyle::Solid,
                        ));
                    }
                }

                // Curved Bezier edges
                let stroke_w = px((1.5 * scale).clamp(1.0, 2.5));
                for seg in &edges {
                    let sx0 = vp_cx + (seg.x0 - pan_x) * scale;
                    let sy0 = vp_cy + (seg.y0 - pan_y) * scale;
                    let sx1 = vp_cx + (seg.x1 - pan_x) * scale;
                    let sy1 = vp_cy + (seg.y1 - pan_y) * scale;
                    let mid_y = (sy0 + sy1) * 0.5;

                    let mut builder = PathBuilder::stroke(stroke_w);
                    builder.move_to(point(px(sx0), px(sy0)));
                    builder.cubic_bezier_to(
                        point(px(sx1), px(sy1)),
                        point(px(sx0), px(mid_y)),
                        point(px(sx1), px(mid_y)),
                    );
                    if let Ok(path) = builder.build() {
                        let col: Background = if seg.highlighted {
                            accent_edge.into()
                        } else {
                            edge_color.into()
                        };
                        window.paint_path(path, col);
                    }
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full();

        let coords_text = format!("X: {:.3}  Y: {:.3}", self.pan_x, self.pan_y);
        let any_popup_open =
            self.search_popup_open || self.menu_open || self.node_menu_open || self.hidden_popup_open;

        v_flex()
            .relative()
            .size_full()
            .gap_2()
            .child(self.render_toolbar(search_tracker, menu_tracker, cx))
            .child(
                div()
                    .id("graph-canvas-area")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .rounded(CONTROL_CORNER_RADIUS)
                    .bg(canvas_bg)
                    .border_1()
                    .border_color(node_border)
                    .overflow_hidden()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, ev: &MouseDownEvent, _, _| {
                            this.drag_pan = Some(DragPanState {
                                start_screen: ev.position,
                                start_pan_x: this.pan_x,
                                start_pan_y: this.pan_y,
                                did_drag: false,
                            });
                            this.suppress_next_click = false;
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                        let rem = window_rem_scale(window);
                        if let Some(ref mut drag) = this.drag_pan {
                            let dx = f32::from(ev.position.x - drag.start_screen.x);
                            let dy = f32::from(ev.position.y - drag.start_screen.y);
                            if !drag.did_drag && (dx * dx + dy * dy) > 16.0 {
                                drag.did_drag = true;
                            }
                            if drag.did_drag {
                                let eff_scale = this.zoom * rem;
                                this.pan_x = drag.start_pan_x - dx / eff_scale;
                                this.pan_y = drag.start_pan_y - dy / eff_scale;
                                this.target_pan_x = this.pan_x;
                                this.target_pan_y = this.pan_y;
                            }
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if let Some(drag) = this.drag_pan.take() {
                                this.suppress_next_click = drag.did_drag;
                                if drag.did_drag {
                                    let view = cx.entity().downgrade();
                                    cx.defer(move |cx| {
                                        let _ = view.update(cx, |this, _| {
                                            this.suppress_next_click = false;
                                        });
                                    });
                                }
                            }
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| {
                            this.drag_pan = None;
                            this.suppress_next_click = false;
                        }),
                    )
                    .on_scroll(cx.listener(|this, ev: &ScrollEvent, window, cx| {
                        cx.stop_propagation();
                        let delta_y = match ev.delta {
                            ScrollDelta::Lines(l) => l.y,
                            ScrollDelta::Pixels(p) => f32::from(p.y) / 24.0,
                        };
                        if delta_y.abs() < f32::EPSILON {
                            return;
                        }
                        let factor = if delta_y > 0.0 {
                            ZOOM_WHEEL_STEP
                        } else {
                            1.0 / ZOOM_WHEEL_STEP
                        };
                        let next_zoom = (this.target_zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);

                        if let Some(vp) = this.viewport_bounds {
                            let rem = window_rem_scale(window);
                            let vp_cx = f32::from(vp.left()) + f32::from(vp.size.width) * 0.5;
                            let vp_cy = f32::from(vp.top()) + f32::from(vp.size.height) * 0.5;
                            let cursor_dx = f32::from(ev.position.x) - vp_cx;
                            let cursor_dy = f32::from(ev.position.y) - vp_cy;

                            let old_scale = this.target_zoom * rem;
                            let new_scale = next_zoom * rem;
                            let world_x = this.target_pan_x + cursor_dx / old_scale;
                            let world_y = this.target_pan_y + cursor_dy / old_scale;

                            this.target_pan_x = world_x - cursor_dx / new_scale;
                            this.target_pan_y = world_y - cursor_dy / new_scale;
                        }

                        this.target_zoom = next_zoom;
                        cx.notify();
                    }))
                    .child(background_canvas)
                    .children(visible_nodes)
                    .child(
                        div()
                            .absolute()
                            .top(spx(10.0))
                            .left(spx(12.0))
                            .text_size(spx(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(text_secondary)
                            .child(t!("graph.incoming")),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom(spx(10.0))
                            .left(spx(12.0))
                            .text_size(spx(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(text_secondary)
                            .child(t!("graph.outgoing")),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom(spx(10.0))
                            .right(spx(12.0))
                            .text_size(spx(11.0))
                            .text_color(text_secondary)
                            .child(coords_text),
                    )
                    .when(any_popup_open, |this| {
                        this.child(
                            div()
                                .id("graph-popup-shield")
                                .absolute()
                                .inset_0()
                                .size_full()
                                .occlude()
                                .on_scroll(|_, _, cx| cx.stop_propagation())
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.search_popup_open = false;
                                        this.menu_open = false;
                                        this.node_menu_open = false;
                                        this.hidden_popup_open = false;
                                        cx.notify();
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.search_popup_open = false;
                                        this.menu_open = false;
                                        this.node_menu_open = false;
                                        this.hidden_popup_open = false;
                                        cx.notify();
                                    }),
                                ),
                        )
                    }),
            )
            .child(self.render_search_popup(search_anchor, cx))
            .child(self.render_menu_context(menu_anchor, cx))
            .child(self.render_hidden_nodes_popup(cx))
            .child(self.render_node_context_menu(cx))
    }
}
