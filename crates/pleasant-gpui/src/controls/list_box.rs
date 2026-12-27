//! Virtualized, smoothly scrollable selectable list control ([`PleasantListBox`]).
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::list_box::PleasantListBox;
//!
//! let list = PleasantListBox::new("items-list")
//!     .items(["First", "Second", "Third"])
//!     .selected_index(Some(0))
//!     .on_change(|index, _window, _cx| {
//!         let _ = index;
//!     });
//! # let _ = list;
//! ```

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};
use crate::constants::DISABLED_OPACITY;
use crate::controls::list_item::{ListItemPreset, PleasantListItem};
use crate::controls::scroll_bar::{
    vertical_scrollbar_overlay, ScrollableHandle, VirtualScrollHandle,
};
use crate::effects::scroll_physics::{
    attach_drag_handlers, register_drag_listeners, step_scroll_physics, HasScrollPhysics,
    PleasantScrollPhysics, PleasantScrollPhysicsConfig,
};
use crate::theme::AppTheme;
use crate::typography::{TextRole, TypographyExt};
use crate::utils::callbacks::ElementRenderer;
use crate::utils::elements::ElementIdExt;
use crate::utils::layout::center;
use crate::utils::rem_scale::{spx, RemScale};
use crate::utils::style::{CornerRadiusExt, ResolvedCorners};
use crate::utils::transition::PleasantEasing;
use crate::{impl_disableable, impl_styled};
use gpui_base::Disableable;
use gpui::prelude::FluentBuilder;
use gpui::*;

const DEFAULT_ITEM_HEIGHT: f32 = 40.0;
const DEFAULT_SCROLL_STEP: f64 = 20.0;
const SCROLL_EPSILON: f64 = 2.0;
const METRICS_EPSILON: f32 = 0.5;
const SLOT_POOL_SIZE: usize = 128;

const ENTRANCE_DURATION: Duration = Duration::from_millis(220);
const ENTRANCE_STAGGER: Duration = Duration::from_millis(18);
const ENTRANCE_MAX_STAGGER: Duration = Duration::from_millis(160);
const ENTRANCE_OFFSET_Y: f32 = 12.0;
const ENTRANCE_START_SCALE: f32 = 0.96;

const REPOSITION_DURATION: Duration = Duration::from_millis(240);

pub type ItemRenderer = ElementRenderer;
pub type IndexedItemRenderer = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;
type ChangeHandler = Box<dyn Fn(usize, &mut Window, &mut App) + 'static>;
type ItemClickHandler = Box<dyn Fn(usize, &mut Window, &mut App) + 'static>;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct RowKey(u64);

fn hash_key<K: Hash>(tag: u8, key: &K) -> RowKey {
    let mut hasher = DefaultHasher::new();
    tag.hash(&mut hasher);
    key.hash(&mut hasher);
    RowKey(hasher.finish())
}

enum RowEntry {
    GroupHeader {
        key: RowKey,
        render: ItemRenderer,
    },
    Item {
        key: RowKey,
        item_index: usize,
        render: ItemRenderer,
    },
}

struct GroupedRows {
    rows: Vec<RowEntry>,
    group_starts: Vec<usize>,
}

struct GroupedFnRows {
    row_to_item: Rc<Vec<Option<usize>>>,
    group_starts: Rc<Vec<usize>>,
    render: IndexedItemRenderer,
}

enum ItemSource {
    Labels(Vec<SharedString>),
    Renderers(Vec<ItemRenderer>),
    Indexed {
        count: usize,
        render: IndexedItemRenderer,
    },
    Keyed {
        keys: Vec<RowKey>,
        render: IndexedItemRenderer,
    },
    Grouped(GroupedRows),
    GroupedFn(GroupedFnRows),
}

impl ItemSource {
    fn row_count(&self) -> usize {
        match self {
            Self::Labels(v) => v.len(),
            Self::Renderers(v) => v.len(),
            Self::Indexed { count, .. } => *count,
            Self::Keyed { keys, .. } => keys.len(),
            Self::Grouped(g) => g.rows.len(),
            Self::GroupedFn(g) => g.row_to_item.len(),
        }
    }

    fn is_empty(&self) -> bool {
        self.row_count() == 0
    }

    fn is_grouped(&self) -> bool {
        matches!(self, Self::Grouped(_) | Self::GroupedFn(_))
    }

    fn group_starts(&self) -> &[usize] {
        match self {
            Self::Grouped(g) => &g.group_starts,
            Self::GroupedFn(g) => &g.group_starts,
            _ => &[],
        }
    }

    fn row_key(&self, row_index: usize) -> RowKey {
        match self {
            Self::Labels(_) | Self::Renderers(_) | Self::Indexed { .. } | Self::GroupedFn(_) => {
                hash_key(0, &row_index)
            }
            Self::Keyed { keys, .. } => keys[row_index],
            Self::Grouped(g) => match &g.rows[row_index] {
                RowEntry::GroupHeader { key, .. } | RowEntry::Item { key, .. } => *key,
            },
        }
    }

    fn item_index_at(&self, row_index: usize) -> Option<usize> {
        match self {
            Self::Grouped(g) => match &g.rows[row_index] {
                RowEntry::GroupHeader { .. } => None,
                RowEntry::Item { item_index, .. } => Some(*item_index),
            },
            Self::GroupedFn(g) => g.row_to_item[row_index],
            _ => Some(row_index),
        }
    }

    fn render_row(&self, row_index: usize, window: &mut Window, cx: &mut App) -> AnyElement {
        match self {
            Self::Labels(v) => div().truncate().child(v[row_index].clone()).into_any_element(),
            Self::Renderers(v) => v[row_index](window, cx),
            Self::Indexed { render, .. } | Self::Keyed { render, .. } => {
                render(row_index, window, cx)
            }
            Self::Grouped(g) => match &g.rows[row_index] {
                RowEntry::GroupHeader { render, .. } | RowEntry::Item { render, .. } => {
                    render(window, cx)
                }
            },
            Self::GroupedFn(g) => (g.render)(row_index, window, cx),
        }
    }

    fn structure_fingerprint(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        let count = self.row_count();
        count.hash(&mut hasher);
        match self {
            Self::Labels(_) | Self::Renderers(_) | Self::Indexed { .. } => {
                0u8.hash(&mut hasher);
            }
            Self::Keyed { keys, .. } => {
                1u8.hash(&mut hasher);
                for k in keys {
                    k.hash(&mut hasher);
                }
            }
            Self::Grouped(g) => {
                2u8.hash(&mut hasher);
                for row in &g.rows {
                    match row {
                        RowEntry::GroupHeader { key, .. } => {
                            0u8.hash(&mut hasher);
                            key.hash(&mut hasher);
                        }
                        RowEntry::Item { key, .. } => {
                            1u8.hash(&mut hasher);
                            key.hash(&mut hasher);
                        }
                    }
                }
            }
            Self::GroupedFn(g) => {
                3u8.hash(&mut hasher);
                g.group_starts.hash(&mut hasher);
            }
        }
        hasher.finish()
    }
}

#[derive(Clone, Copy)]
struct EntranceAnim {
    started_at: Instant,
    delay: Duration,
}

#[derive(Clone, Copy)]
struct RepositionAnim {
    start_offset_y: f32,
    started_at: Instant,
}

impl RepositionAnim {
    fn current_offset(&self, now: Instant) -> Option<f32> {
        let elapsed = now.saturating_duration_since(self.started_at);
        if elapsed >= REPOSITION_DURATION {
            return None;
        }
        let t = elapsed.as_secs_f32() / REPOSITION_DURATION.as_secs_f32();
        Some(self.start_offset_y * (1.0 - PleasantEasing::EaseOutCubic.apply(t)))
    }
}

#[derive(Clone, Copy)]
struct LayoutMetrics {
    viewport: Size<Pixels>,
    row_count: usize,
    item_height_bits: u64,
}

impl LayoutMetrics {
    fn approx_eq(&self, other: &Self, eps: f32) -> bool {
        self.row_count == other.row_count
            && self.item_height_bits == other.item_height_bits
            && (f32::from(self.viewport.width) - f32::from(other.viewport.width)).abs() <= eps
            && (f32::from(self.viewport.height) - f32::from(other.viewport.height)).abs() <= eps
    }
}

struct SyncAnimConfig {
    item_height: f32,
    visible: Range<usize>,
    entrance: bool,
    reposition: bool,
}

#[derive(Default)]
struct ListBoxState {
    handle: VirtualScrollHandle,
    physics: PleasantScrollPhysics,
    selected_index: Option<usize>,
    last_layout: Option<LayoutMetrics>,
    last_fingerprint: Option<u64>,
    last_row_positions: HashMap<RowKey, usize>,
    entrance_anims: HashMap<RowKey, EntranceAnim>,
    reposition_anims: HashMap<RowKey, RepositionAnim>,
}

impl HasScrollPhysics for ListBoxState {
    fn physics(&self) -> &PleasantScrollPhysics {
        &self.physics
    }

    fn physics_mut(&mut self) -> &mut PleasantScrollPhysics {
        &mut self.physics
    }
}

impl ListBoxState {
    fn sync_animations(&mut self, source: &ItemSource, cfg: SyncAnimConfig, now: Instant) {
        let fingerprint = source.structure_fingerprint();
        if self.last_fingerprint == Some(fingerprint) {
            return;
        }
        self.last_fingerprint = Some(fingerprint);

        let row_count = source.row_count();
        let mut current_keys = HashSet::with_capacity(row_count);
        let mut new_positions = HashMap::with_capacity(row_count);
        let mut visible_new_order: usize = 0;

        for row_idx in 0..row_count {
            let key = source.row_key(row_idx);
            current_keys.insert(key);
            new_positions.insert(key, row_idx);

            if let Some(&old_row) = self.last_row_positions.get(&key) {
                if cfg.reposition && old_row != row_idx {
                    let existing_offset = self
                        .reposition_anims
                        .get(&key)
                        .and_then(|anim| anim.current_offset(now))
                        .unwrap_or(0.0);
                    let delta_y = (old_row as f32 - row_idx as f32) * cfg.item_height;
                    let total_offset = existing_offset + delta_y;
                    if total_offset.abs() > 0.5 {
                        self.reposition_anims.insert(
                            key,
                            RepositionAnim {
                                start_offset_y: total_offset,
                                started_at: now,
                            },
                        );
                    }
                }
            } else if cfg.entrance && cfg.visible.contains(&row_idx) {
                let delay = ENTRANCE_STAGGER
                    .saturating_mul(visible_new_order as u32)
                    .min(ENTRANCE_MAX_STAGGER);
                visible_new_order += 1;
                self.entrance_anims.insert(
                    key,
                    EntranceAnim {
                        started_at: now,
                        delay,
                    },
                );
            }
        }

        self.last_row_positions = new_positions;
        self.entrance_anims.retain(|k, _| current_keys.contains(k));
        self.reposition_anims.retain(|k, _| current_keys.contains(k));
    }

    fn sample_row_animation(
        &mut self,
        key: RowKey,
        now: Instant,
    ) -> (f32, f32, f32, bool) {
        let mut opacity = 1.0_f32;
        let mut scale = 1.0_f32;
        let mut offset_y = 0.0_f32;
        let mut active = false;

        if let Some(&anim) = self.entrance_anims.get(&key) {
            let elapsed = now.saturating_duration_since(anim.started_at);
            if elapsed < anim.delay {
                opacity = 0.0;
                scale = ENTRANCE_START_SCALE;
                offset_y += ENTRANCE_OFFSET_Y;
                active = true;
            } else {
                let anim_elapsed = elapsed - anim.delay;
                if anim_elapsed >= ENTRANCE_DURATION {
                    self.entrance_anims.remove(&key);
                } else {
                    let t = anim_elapsed.as_secs_f32() / ENTRANCE_DURATION.as_secs_f32();
                    let eased = PleasantEasing::EaseOutCubic.apply(t);
                    opacity = eased;
                    scale = ENTRANCE_START_SCALE + (1.0 - ENTRANCE_START_SCALE) * eased;
                    offset_y += ENTRANCE_OFFSET_Y * (1.0 - eased);
                    active = true;
                }
            }
        }

        if let Some(&anim) = self.reposition_anims.get(&key) {
            if let Some(reposition_y) = anim.current_offset(now) {
                offset_y += reposition_y;
                active = true;
            } else {
                self.reposition_anims.remove(&key);
            }
        }

        (opacity, scale, offset_y, active)
    }
}

/// Virtualized vertical list view with keyboard/pointer selection and inertial scrolling.
#[derive(IntoElement)]
pub struct PleasantListBox {
    id: ElementId,
    items: ItemSource,
    selected_index: Option<Option<usize>>,
    item_height: AbsoluteLength,
    preset: ListItemPreset,
    external_handle: Option<VirtualScrollHandle>,
    animated_scroll: bool,
    drag_scroll_enabled: bool,
    inertia_enabled: bool,
    scroll_step: f64,
    allow_auto_hide: bool,
    sticky_headers: bool,
    sticky_header_bg: Option<Hsla>,
    entrance_animation: bool,
    reposition_animation: bool,
    empty_text: SharedString,
    disabled: bool,
    on_change: Option<ChangeHandler>,
    on_item_click: Option<ItemClickHandler>,
    style: StyleRefinement,
}

impl PleasantListBox {
    /// Creates an empty [`PleasantListBox`] with `40px` default item height.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: ItemSource::Labels(Vec::new()),
            selected_index: None,
            item_height: spx(DEFAULT_ITEM_HEIGHT).into(),
            preset: ListItemPreset::ListBox,
            external_handle: None,
            animated_scroll: true,
            drag_scroll_enabled: true,
            inertia_enabled: true,
            scroll_step: DEFAULT_SCROLL_STEP,
            allow_auto_hide: true,
            sticky_headers: true,
            sticky_header_bg: None,
            entrance_animation: true,
            reposition_animation: true,
            empty_text: SharedString::from("No elements"),
            disabled: false,
            on_change: None,
            on_item_click: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn items_fn<E: IntoElement>(
        mut self,
        count: usize,
        render: impl Fn(usize, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.items = ItemSource::Indexed {
            count,
            render: Rc::new(move |index, window, cx| render(index, window, cx).into_any_element()),
        };
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.items = ItemSource::Labels(items.into_iter().map(Into::into).collect());
        self
    }

    pub fn item<E: IntoElement>(
        mut self,
        render: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        let renderer: ItemRenderer =
            Rc::new(move |window, cx| render(window, cx).into_any_element());
        match &mut self.items {
            ItemSource::Renderers(vec) => vec.push(renderer),
            _ => self.items = ItemSource::Renderers(vec![renderer]),
        }
        self
    }

    pub fn items_with<T, E>(
        mut self,
        items: impl IntoIterator<Item = T>,
        render: impl Fn(&T, &mut Window, &mut App) -> E + 'static,
    ) -> Self
    where
        T: 'static,
        E: IntoElement,
    {
        let items: Vec<T> = items.into_iter().collect();
        let count = items.len();
        self.items = ItemSource::Indexed {
            count,
            render: Rc::new(move |index, window, cx| {
                render(&items[index], window, cx).into_any_element()
            }),
        };
        self
    }
    
    pub fn items_keyed<T, K, E>(
        mut self,
        items: impl IntoIterator<Item = T>,
        key_fn: impl Fn(&T) -> K,
        render: impl Fn(&T, &mut Window, &mut App) -> E + 'static,
    ) -> Self
    where
        T: 'static,
        K: Hash,
        E: IntoElement,
    {
        let items: Vec<T> = items.into_iter().collect();
        let keys: Vec<RowKey> = items.iter().map(|item| hash_key(1, &key_fn(item))).collect();
        self.items = ItemSource::Keyed {
            keys,
            render: Rc::new(move |index, window, cx| {
                render(&items[index], window, cx).into_any_element()
            }),
        };
        self
    }

    pub fn items_grouped<T, K, G, EH, EI>(
        self,
        items: impl IntoIterator<Item = T>,
        item_key: impl Fn(&T) -> K,
        group_key: impl Fn(&T) -> G,
        render_header: impl Fn(&G, usize, &mut Window, &mut App) -> EH + 'static,
        render_item: impl Fn(&T, &mut Window, &mut App) -> EI + 'static,
    ) -> Self
    where
        T: 'static,
        K: Hash,
        G: Hash + Eq + 'static,
        EH: IntoElement,
        EI: IntoElement,
    {
        self.build_grouped(items, item_key, group_key, None::<fn(&G, &G) -> Ordering>, render_header, render_item)
    }

    pub fn items_grouped_sorted<T, K, G, EH, EI>(
        self,
        items: impl IntoIterator<Item = T>,
        item_key: impl Fn(&T) -> K,
        group_key: impl Fn(&T) -> G,
        render_header: impl Fn(&G, usize, &mut Window, &mut App) -> EH + 'static,
        render_item: impl Fn(&T, &mut Window, &mut App) -> EI + 'static,
    ) -> Self
    where
        T: 'static,
        K: Hash,
        G: Hash + Eq + Ord + 'static,
        EH: IntoElement,
        EI: IntoElement,
    {
        self.build_grouped(items, item_key, group_key, Some(Ord::cmp), render_header, render_item)
    }

    /// Supplies pre-grouped rows rendered lazily on demand without cloning items per frame.
    /// `row_to_item[row]` is `None` for group headers and `Some(item_index)` for selectable items.
    pub fn items_grouped_fn<E: IntoElement>(
        mut self,
        row_to_item: Rc<Vec<Option<usize>>>,
        group_starts: Rc<Vec<usize>>,
        render: impl Fn(usize, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.items = ItemSource::GroupedFn(GroupedFnRows {
            row_to_item,
            group_starts,
            render: Rc::new(move |row_index, window, cx| render(row_index, window, cx).into_any_element()),
        });
        self
    }

    pub fn items_grouped_by<T, K, G, EH, EI>(
        self,
        items: impl IntoIterator<Item = T>,
        item_key: impl Fn(&T) -> K,
        group_key: impl Fn(&T) -> G,
        sort_groups: impl Fn(&G, &G) -> Ordering,
        render_header: impl Fn(&G, usize, &mut Window, &mut App) -> EH + 'static,
        render_item: impl Fn(&T, &mut Window, &mut App) -> EI + 'static,
    ) -> Self
    where
        T: 'static,
        K: Hash,
        G: Hash + Eq + 'static,
        EH: IntoElement,
        EI: IntoElement,
    {
        self.build_grouped(items, item_key, group_key, Some(sort_groups), render_header, render_item)
    }

    fn build_grouped<T, K, G, FSort, EH, EI>(
        mut self,
        items: impl IntoIterator<Item = T>,
        item_key: impl Fn(&T) -> K,
        group_key: impl Fn(&T) -> G,
        sort_groups: Option<FSort>,
        render_header: impl Fn(&G, usize, &mut Window, &mut App) -> EH + 'static,
        render_item: impl Fn(&T, &mut Window, &mut App) -> EI + 'static,
    ) -> Self
    where
        T: 'static,
        K: Hash,
        G: Hash + Eq + 'static,
        FSort: Fn(&G, &G) -> Ordering,
        EH: IntoElement,
        EI: IntoElement,
    {
        struct Bucket<G, T> {
            group: Rc<G>,
            entries: Vec<(usize, RowKey, T)>,
        }

        let mut group_map: HashMap<Rc<G>, usize> = HashMap::new();
        let mut buckets: Vec<Bucket<G, T>> = Vec::new();

        for (source_index, item) in items.into_iter().enumerate() {
            let g = Rc::new(group_key(&item));
            let i_hash = hash_key(1, &item_key(&item));

            if let Some(&bucket_idx) = group_map.get(&g) {
                buckets[bucket_idx].entries.push((source_index, i_hash, item));
            } else {
                let bucket_idx = buckets.len();
                group_map.insert(Rc::clone(&g), bucket_idx);
                buckets.push(Bucket {
                    group: g,
                    entries: vec![(source_index, i_hash, item)],
                });
            }
        }

        if let Some(cmp) = sort_groups {
            buckets.sort_by(|a, b| cmp(&a.group, &b.group));
        }

        let render_header = Rc::new(render_header);
        let render_item = Rc::new(render_item);

        let mut rows = Vec::new();
        let mut group_starts = Vec::with_capacity(buckets.len());

        for bucket in buckets {
            let group_count = bucket.entries.len();
            let g_key = hash_key(2, bucket.group.as_ref());
            let group_rc = bucket.group;
            let header_fn = render_header.clone();

            group_starts.push(rows.len());
            rows.push(RowEntry::GroupHeader {
                key: g_key,
                render: Rc::new(move |window, cx| {
                    header_fn(&group_rc, group_count, window, cx).into_any_element()
                }),
            });

            for (source_index, i_key, item) in bucket.entries {
                let item_rc = Rc::new(item);
                let item_fn = render_item.clone();
                rows.push(RowEntry::Item {
                    key: i_key,
                    item_index: source_index,
                    render: Rc::new(move |window, cx| {
                        item_fn(&item_rc, window, cx).into_any_element()
                    }),
                });
            }
        }

        self.items = ItemSource::Grouped(GroupedRows { rows, group_starts });
        self
    }

    pub fn item_renderers(mut self, items: Vec<ItemRenderer>) -> Self {
        self.items = ItemSource::Renderers(items);
        self
    }

    pub fn selected_index(mut self, index: Option<usize>) -> Self {
        self.selected_index = Some(index);
        self
    }

    pub fn item_height(mut self, height: impl Into<AbsoluteLength>) -> Self {
        self.item_height = height.into();
        self
    }

    pub fn preset(mut self, preset: ListItemPreset) -> Self {
        self.preset = preset;
        self
    }

    pub fn track_scroll(mut self, handle: VirtualScrollHandle) -> Self {
        self.external_handle = Some(handle);
        self
    }

    pub fn animated_scroll(mut self, enabled: bool) -> Self {
        self.animated_scroll = enabled;
        self
    }

    pub fn drag_scroll(mut self, enabled: bool) -> Self {
        self.drag_scroll_enabled = enabled;
        self
    }

    pub fn inertia_enabled(mut self, enabled: bool) -> Self {
        self.inertia_enabled = enabled;
        self
    }

    pub fn scroll_step(mut self, step: f64) -> Self {
        self.scroll_step = step;
        self
    }

    pub fn allow_auto_hide(mut self, allow: bool) -> Self {
        self.allow_auto_hide = allow;
        self
    }

    pub fn sticky_headers(mut self, enabled: bool) -> Self {
        self.sticky_headers = enabled;
        self
    }

    pub fn sticky_header_bg(mut self, bg: impl Into<Hsla>) -> Self {
        self.sticky_header_bg = Some(bg.into());
        self
    }

    pub fn entrance_animation(mut self, enabled: bool) -> Self {
        self.entrance_animation = enabled;
        self
    }

    pub fn reposition_animation(mut self, enabled: bool) -> Self {
        self.reposition_animation = enabled;
        self
    }

    pub fn empty_text(mut self, text: impl Into<SharedString>) -> Self {
        self.empty_text = text.into();
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }

    pub fn on_item_click(
        mut self,
        handler: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_item_click = Some(Box::new(handler));
        self
    }
}

impl_disableable!(PleasantListBox);
impl_styled!(PleasantListBox);

impl RenderOnce for PleasantListBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<AppTheme>();
        let text_secondary: Hsla = theme.colors.text_color_2().into();
        let default_sticky_bg: Hsla = theme.colors.background_color_1().into();
        let item_height_f32 = f32::from(self.item_height.to_pixels(window.rem_size())).max(1.0);
        let item_height_f64 = item_height_f32 as f64;

        let state = window.use_keyed_state(self.id.with_suffix("lb-state"), cx, |_, _| {
            ListBoxState::default()
        });

        if self.items.is_empty() {
            return render_empty_list_box(
                self.id,
                self.empty_text,
                text_secondary,
                item_height_f64,
                &self.style,
                &state,
                self.external_handle.as_ref(),
                cx,
            );
        }

        let (handle, internal_selected, known_viewport) = {
            let s = state.read(cx);
            (
                self.external_handle.unwrap_or_else(|| s.handle.clone()),
                s.selected_index,
                s.last_layout.map(|m| m.viewport),
            )
        };

        if self.disabled && state.read(cx).physics.is_pointer_down() {
            state.update(cx, |s, _| {
                s.physics.cancel();
            });
        }

        let row_count = self.items.row_count();
        if let Some(vp) = known_viewport {
            handle.update_metrics(vp, row_count, item_height_f64);
        }

        let physics_cfg = PleasantScrollPhysicsConfig {
            can_scroll_x: false,
            can_scroll_y: !self.disabled,
            animated_scroll: self.animated_scroll && !self.disabled,
            inertia_enabled: self.inertia_enabled && !self.disabled,
            scroll_step: self.scroll_step,
        };

        step_scroll_physics(&state, &handle, physics_cfg, window, cx);

        let controlled = self.selected_index.is_some();
        let effective_selected = self.selected_index.unwrap_or(internal_selected);
        let (_, vp_h) = handle.viewport_size_f64();
        let effective_vp_h = if vp_h > 0.5 { vp_h } else { 400.0 };

        let scroll_y = handle.scroll_y();
        let first_row = ((scroll_y / item_height_f64).floor().max(0.0) as usize).min(row_count);
        let visible_count =
            ((effective_vp_h / item_height_f64).ceil() as usize + 2).min(SLOT_POOL_SIZE);
        let end_row = (first_row + visible_count).min(row_count);

        let now = Instant::now();
        let animations_enabled = self.entrance_animation || self.reposition_animation;

        if animations_enabled {
            state.update(cx, |s, _| {
                s.sync_animations(
                    &self.items,
                    SyncAnimConfig {
                        item_height: item_height_f32,
                        visible: first_row..end_row,
                        entrance: self.entrance_animation,
                        reposition: self.reposition_animation,
                    },
                    now,
                );
            });
        }

        let sticky_info = if self.sticky_headers && self.items.is_grouped() {
            compute_sticky_header(
                self.items.group_starts(),
                first_row,
                scroll_y,
                item_height_f32,
                item_height_f64,
            )
        } else {
            None
        };

        let on_change: Option<crate::utils::callbacks::SharedValueHandler<usize>> =
            self.on_change.map(Rc::from);
        let on_item_click: Option<crate::utils::callbacks::SharedValueHandler<usize>> =
            self.on_item_click.map(Rc::from);

        let mut visible_rows = div().absolute().inset_0();
        let mut any_anim_active = false;
        let row_ctx = RowSlotContext {
            id: &self.id,
            preset: self.preset,
            item_height: self.item_height,
            item_height_f64,
            scroll_y,
            text_secondary,
            disabled: self.disabled,
            controlled,
            effective_selected,
            animations_enabled,
            sticky_row: sticky_info.map(|(r, _)| r),
            now,
            state: &state,
            items: &self.items,
            on_change: &on_change,
            on_item_click: &on_item_click,
        };

        for row_index in first_row..end_row {
            let (slot, anim_active) = render_row_slot(&row_ctx, row_index, window, cx);
            any_anim_active |= anim_active;
            visible_rows = visible_rows.child(slot);
        }

        if any_anim_active {
            window.request_animation_frame();
        }

        let parent_corners = ResolvedCorners::from_style(&self.style, spx(0.0));
        let sticky_overlay = sticky_info.map(|(header_row, sticky_top)| {
            let header_content = self.items.render_row(header_row, window, cx);
            let bg = self.sticky_header_bg.unwrap_or(default_sticky_bg);
            render_group_header(header_content, self.item_height, text_secondary)
                .absolute()
                .top(spx(sticky_top))
                .left_0()
                .right_0()
                .bg(bg)
                .adapt_corners(parent_corners.top_only())
        });

        let post_layout_observer = render_layout_observer(
            &state,
            &handle,
            row_count,
            item_height_f64,
            physics_cfg,
            self.drag_scroll_enabled && !self.disabled,
        );

        let has_vertical = handle.max_scroll_y() > SCROLL_EPSILON;
        let drag_enabled = self.drag_scroll_enabled && !self.disabled;

        let mut root = div()
            .id(self.id.clone())
            .relative()
            .overflow_hidden()
            .when(self.disabled, |this| this.opacity(DISABLED_OPACITY))
            .when(!self.disabled, |this| {
                let wheel_state = state.clone();
                let wheel_handle = handle.clone();
                this.on_scroll(move |event, _window, cx| {
                    let changed = wheel_state.update(cx, |s, cx| {
                        if s.physics.apply_scroll_delta(event.delta, &wheel_handle, physics_cfg) {
                            cx.notify();
                            true
                        } else {
                            false
                        }
                    });
                    if changed {
                        cx.stop_propagation();
                    }
                })
            })
            .when(drag_enabled, |this| {
                attach_drag_handlers(this, &state, &handle, physics_cfg.inertia_enabled)
            })
            .child(visible_rows)
            .when_some(sticky_overlay, |this, header| this.child(header))
            .child(post_layout_observer)
            .when(has_vertical, |this| {
                this.child(vertical_scrollbar_overlay(
                    self.id.with_suffix("v-bar"),
                    handle.clone(),
                    false,
                    self.allow_auto_hide,
                    Some(spx(self.scroll_step as f32).into()),
                    self.disabled,
                ))
            });

        root.style().refine(&self.style);
        root.into_any()
    }
}

#[allow(clippy::too_many_arguments)]
fn render_empty_list_box(
    id: ElementId,
    empty_text: SharedString,
    text_secondary: Hsla,
    item_height_f64: f64,
    style: &StyleRefinement,
    state: &Entity<ListBoxState>,
    external_handle: Option<&VirtualScrollHandle>,
    cx: &mut App,
) -> AnyElement {
    state.update(cx, |s, _| {
        s.physics.cancel();
        s.last_layout = None;
        s.last_fingerprint = None;
        s.last_row_positions.clear();
        s.entrance_anims.clear();
        s.reposition_anims.clear();
    });
    if let Some(handle) = external_handle {
        let (w, h) = handle.viewport_size_f64();
        handle.update_metrics(size(px(w as f32), px(h as f32)), 0, item_height_f64);
    }
    let mut empty = center()
        .id(id)
        .w_full()
        .py(spx(15.0))
        .text_size(spx(13.0))
        .text_color(text_secondary)
        .child(empty_text);
    empty.style().refine(style);
    empty.into_any_element()
}

fn compute_sticky_header(
    starts: &[usize],
    first_row: usize,
    scroll_y: f64,
    item_height_f32: f32,
    item_height_f64: f64,
) -> Option<(usize, f32)> {
    if starts.is_empty() || scroll_y <= 0.5 {
        return None;
    }
    let group_pos = starts.partition_point(|&start| start <= first_row).saturating_sub(1);
    let header_row = starts[group_pos];
    if scroll_y <= header_row as f64 * item_height_f64 {
        return None;
    }
    let sticky_top = starts
        .get(group_pos + 1)
        .map(|&next_start| (next_start as f64 * item_height_f64 - scroll_y) as f32)
        .filter(|&next_screen_y| next_screen_y < item_height_f32)
        .map_or(0.0, |next_screen_y| next_screen_y - item_height_f32);
    Some((header_row, sticky_top))
}

struct RowSlotContext<'a> {
    id: &'a ElementId,
    preset: ListItemPreset,
    item_height: AbsoluteLength,
    item_height_f64: f64,
    scroll_y: f64,
    text_secondary: Hsla,
    disabled: bool,
    controlled: bool,
    effective_selected: Option<usize>,
    animations_enabled: bool,
    sticky_row: Option<usize>,
    now: Instant,
    state: &'a Entity<ListBoxState>,
    items: &'a ItemSource,
    on_change: &'a Option<crate::utils::callbacks::SharedValueHandler<usize>>,
    on_item_click: &'a Option<crate::utils::callbacks::SharedValueHandler<usize>>,
}

fn render_row_slot(
    ctx: &RowSlotContext<'_>,
    row_index: usize,
    window: &mut Window,
    cx: &mut App,
) -> (Div, bool) {
    let row_key = ctx.items.row_key(row_index);
    let (opacity, scale, anim_offset_y, is_active) = if ctx.animations_enabled {
        ctx.state.update(cx, |s, _| s.sample_row_animation(row_key, ctx.now))
    } else {
        (1.0, 1.0, 0.0, false)
    };

    let row_y = (row_index as f64 * ctx.item_height_f64 - ctx.scroll_y) as f32 + anim_offset_y;
    let is_covered_by_sticky = ctx.sticky_row == Some(row_index);

    let row_element: AnyElement = match ctx.items.item_index_at(row_index) {
        Some(item_index) => {
            let is_selected = ctx.effective_selected == Some(item_index);
            let content = ctx.items.render_row(row_index, window, cx);
            let item_id = ctx.id.with_index(row_key.0 as usize);

            let click_state = ctx.state.clone();
            let item_on_change = ctx.on_change.clone();
            let item_on_click = ctx.on_item_click.clone();
            let controlled = ctx.controlled;

            match ctx.preset {
                ListItemPreset::ListBox => PleasantListItem::list_box(item_id),
                ListItemPreset::HorizontalListBox => PleasantListItem::horizontal_list_box(item_id),
                ListItemPreset::ComboBox => PleasantListItem::combo_box(item_id),
            }
            .h(ctx.item_height)
            .w_full()
            .selected(is_selected)
            .disabled(ctx.disabled)
            .child(content)
            .on_select(move |window, cx| {
                if click_state.read(cx).physics.should_suppress_click() {
                    return;
                }
                if !is_selected {
                    if !controlled {
                        click_state.update(cx, |s, cx| {
                            s.selected_index = Some(item_index);
                            cx.notify();
                        });
                    }
                    if let Some(ref cb) = item_on_change {
                        cb(item_index, window, cx);
                    }
                }
                if let Some(ref cb) = item_on_click {
                    cb(item_index, window, cx);
                }
            })
            .into_any_element()
        }
        None => render_group_header(
            ctx.items.render_row(row_index, window, cx),
            ctx.item_height,
            ctx.text_secondary,
        )
        .when(is_covered_by_sticky, |this| this.opacity(0.0))
        .into_any_element(),
    };

    let slot = div()
        .absolute()
        .top(spx(row_y))
        .left_0()
        .right_0()
        .h(ctx.item_height)
        .flex()
        .items_center()
        .when(opacity < 0.999, |this| this.opacity(opacity))
        .child(RemScale::new(scale, row_element));

    (slot, is_active)
}

fn render_layout_observer(
    state: &Entity<ListBoxState>,
    handle: &VirtualScrollHandle,
    row_count: usize,
    item_height_f64: f64,
    physics_cfg: PleasantScrollPhysicsConfig,
    drag_enabled: bool,
) -> AnyElement {
    let prepaint_state = state.clone();
    let sync_handle = handle.clone();
    let drag_state = state.clone();
    let drag_handle = handle.clone();

    canvas(
        move |bounds, _window, cx| {
            let metrics = LayoutMetrics {
                viewport: bounds.size,
                row_count,
                item_height_bits: item_height_f64.to_bits(),
            };
            let changed = prepaint_state
                .read(cx)
                .last_layout
                .map(|prev| !prev.approx_eq(&metrics, METRICS_EPSILON))
                .unwrap_or(true);
            if changed {
                sync_handle.update_metrics(bounds.size, row_count, item_height_f64);
                prepaint_state.update(cx, |s, cx| {
                    s.last_layout = Some(metrics);
                    cx.notify();
                });
            }
        },
        move |_bounds, _, window, cx| {
            if drag_enabled {
                register_drag_listeners(&drag_state, &drag_handle, physics_cfg, window, cx);
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
    .into_any_element()
}

fn render_group_header(content: AnyElement, item_height: AbsoluteLength, text_secondary: Hsla) -> Div {
    div()
        .h(item_height)
        .w_full()
        .flex()
        .items_center()
        .px(spx(12.0))
        .text_role(TextRole::CaptionStrong)
        .text_color(text_secondary)
        .child(content)
}