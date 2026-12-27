//! Drop-down selection control backed by a virtualized [`PleasantPopup`] list.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::combo_box::PleasantComboBox;
//!
//! let combo = PleasantComboBox::new("preset")
//!     .placeholder("Choose a preset")
//!     .items(["Light", "Dark", "System"])
//!     .selected_index(Some(2))
//!     .on_change(|idx, _window, _cx| {
//!         let _ = idx;
//!     });
//! # let _ = combo;
//! ```

use std::rc::Rc;

use gpui::*;
use gpui::prelude::FluentBuilder;
use gpui_base::input::InputState;
use crate::constants::{CONTROL_CORNER_RADIUS, NORMAL_TRANSITION};
use crate::controls::list_box::{ItemRenderer, PleasantListBox};
use crate::controls::list_item::ListItemPreset;
use crate::controls::popup::{
    use_popup_state, PleasantPopup, PopupAnchorExt, PopupEntityExt, PopupState,
};
use crate::controls::scroll_bar::{VirtualScrollAlign, VirtualScrollHandle};
use crate::controls::text_box::PleasantTextBox;
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::icons::PleasantIcon;
use crate::{impl_disableable, impl_styled};
use crate::state_layer::ControlState;
use crate::theme::AppTheme;
use crate::typography::{TextRole, TypographyExt};
use crate::utils::callbacks::ValueHandler;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, PointerState, StatefulInteractiveExt};
use crate::utils::items::{item_renderer, mapped_renderers, text_renderers};
use crate::utils::layout::{center, h_stack, v_stack};
use crate::utils::rem_scale::{spx, window_rem_scale};
use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_transition, PleasantEasing};

const ITEM_HEIGHT: f32 = 34.0;
const DEFAULT_MAX_DROP_DOWN_WIDTH: Rems = spx(500.0);
const MAX_MEASURE_ITEMS: usize = 64;
const ITEM_HORIZONTAL_CHROME: f32 = 36.0;
const SCROLLBAR_RESERVE: f32 = 5.0;
const SEARCH_POPUP_PADDING: f32 = 6.0;
const SEARCH_BOX_HEIGHT: f32 = 32.0;
const SEARCH_BOX_GAP: f32 = 6.0;

type FilterPredicate = Rc<dyn Fn(&str, &str) -> bool + 'static>;

#[derive(Clone)]
struct ComboBoxItem {
    render: ItemRenderer,
    search_text: Option<SharedString>,
}

#[derive(Default)]
struct ComboBoxState {
    selected_index: Option<usize>,
    measured_content_width: Option<Pixels>,
    scroll_handle: VirtualScrollHandle,
    search_input: Option<Entity<InputState>>,
    _search_sub: Option<Subscription>,
    last_query: SharedString,
}

/// Selectable drop-down control supporting string items or custom item renderers.
#[derive(IntoElement)]
pub struct PleasantComboBox {
    id: ElementId,
    items: Vec<ComboBoxItem>,
    selected_index: Option<usize>,
    placeholder: Option<SharedString>,
    searchable: bool,
    search_placeholder: Option<SharedString>,
    filter_by: Option<FilterPredicate>,
    max_drop_down_height: AbsoluteLength,
    disabled: bool,
    error: bool,
    max_drop_down_width: AbsoluteLength,
    on_change: Option<ValueHandler<usize>>,
    style: StyleRefinement,
}

impl PleasantComboBox {
    /// Creates an empty [`PleasantComboBox`] with the given `id`.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            selected_index: None,
            placeholder: None,
            searchable: false,
            search_placeholder: None,
            filter_by: None,
            max_drop_down_height: spx(500.0).into(),
            disabled: false,
            error: false,
            max_drop_down_width: DEFAULT_MAX_DROP_DOWN_WIDTH.into(),
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    /// Populates the list from string-convertible labels.
    pub fn items(mut self, items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        let labels: Vec<SharedString> = items.into_iter().map(Into::into).collect();
        let renderers = text_renderers(labels.iter().cloned());
        self.items = labels
            .into_iter()
            .zip(renderers)
            .map(|(label, render)| ComboBoxItem {
                render,
                search_text: Some(label),
            })
            .collect();
        self
    }

    /// Appends a single custom-rendered item row.
    pub fn item<E: IntoElement>(
        mut self,
        render: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.items.push(ComboBoxItem {
            render: item_renderer(render),
            search_text: None,
        });
        self
    }

    /// Appends a single custom-rendered item row with an explicit search key.
    pub fn searchable_item<E: IntoElement>(
        mut self,
        search_text: impl Into<SharedString>,
        render: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.items.push(ComboBoxItem {
            render: item_renderer(render),
            search_text: Some(search_text.into()),
        });
        self
    }

    /// Populates the list by mapping typed values `T` through a custom row renderer.
    pub fn items_with<T: 'static, E: IntoElement>(
        mut self,
        items: impl IntoIterator<Item = T>,
        render: impl Fn(&T, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.items = mapped_renderers(items, render)
            .into_iter()
            .map(|render| ComboBoxItem {
                render,
                search_text: None,
            })
            .collect();
        self
    }

    /// Populates the list by mapping typed values `T` through a search key extractor and custom row renderer.
    pub fn searchable_items_with<T: 'static, E: IntoElement>(
        mut self,
        items: impl IntoIterator<Item = T>,
        search_key: impl Fn(&T) -> SharedString,
        render: impl Fn(&T, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        let items: Vec<T> = items.into_iter().collect();
        let keys: Vec<SharedString> = items.iter().map(&search_key).collect();
        let renderers = mapped_renderers(items, render);
        self.items = keys
            .into_iter()
            .zip(renderers)
            .map(|(key, render)| ComboBoxItem {
                render,
                search_text: Some(key),
            })
            .collect();
        self
    }

    /// Enables or disables the search input inside the drop-down popup.
    pub fn searchable(mut self, enabled: bool) -> Self {
        self.searchable = enabled;
        self
    }

    /// Sets placeholder text for the search input when [`Self::searchable`] is enabled.
    pub fn search_placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.search_placeholder = Some(text.into());
        self
    }

    /// Overrides the default case-insensitive substring matcher with a custom `(item_text, query)` predicate.
    pub fn filter_by(mut self, predicate: impl Fn(&str, &str) -> bool + 'static) -> Self {
        self.filter_by = Some(Rc::new(predicate));
        self
    }

    /// Sets the selected item index, or `None` for placeholder state.
    pub fn selected_index(mut self, index: Option<usize>) -> Self {
        self.selected_index = index;
        self
    }

    /// Sets placeholder text displayed when no item is selected.
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// Caps the drop-down popup height.
    pub fn max_drop_down_height(mut self, height: impl Into<AbsoluteLength>) -> Self {
        self.max_drop_down_height = height.into();
        self
    }

    /// Caps the drop-down popup width.
    pub fn max_drop_down_width(mut self, width: impl Into<AbsoluteLength>) -> Self {
        self.max_drop_down_width = width.into();
        self
    }

    /// Highlights the trigger border with the theme error color.
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    /// Registers a callback invoked with the newly selected item index.
    pub fn on_change(
        mut self,
        handler: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }
}

fn filter_combo_indices(
    items: &[ComboBoxItem],
    query: &str,
    filter_by: Option<&FilterPredicate>,
) -> Vec<usize> {
    let query_trimmed = query.trim();
    if query_trimmed.is_empty() {
        return (0..items.len()).collect();
    }

    let query_lower = query_trimmed.to_lowercase();
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| match item.search_text.as_deref() {
            Some(text) => match filter_by {
                Some(pred) => pred(text, query_trimmed),
                None => text.to_lowercase().contains(&query_lower),
            },
            None => false,
        })
        .map(|(idx, _)| idx)
        .collect()
}

fn close_popup(
    state: &Entity<ComboBoxState>,
    popup_state: &Entity<PopupState>,
    search_input: &Option<Entity<InputState>>,
    window: &mut Window,
    cx: &mut App,
) {
    popup_state.close(cx);
    state.update(cx, |s, cx| {
        if !s.last_query.is_empty() {
            s.last_query = SharedString::default();
            cx.notify();
        }
    });
    if let Some(input) = search_input {
        input.update(cx, |i, cx| i.set_value("", window, cx));
    }
}

impl_disableable!(PleasantComboBox);
impl_styled!(PleasantComboBox);

impl RenderOnce for PleasantComboBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = ComboPalette::resolve(cx);
        let state = window.use_keyed_state(self.id.with_suffix("state"), cx, |_, _| {
            ComboBoxState::default()
        });

        let search_input = ensure_search_input(
            self.searchable,
            self.search_placeholder.as_ref(),
            &state,
            window,
            cx,
        );

        let query = search_input
            .as_ref()
            .map(|input| {
                let changed = input.read(cx).value() != state.read(cx).last_query.as_ref();
                let value = input.read(cx).value().clone();
                if changed {
                    state.update(cx, |s, _| {
                        s.last_query = value.clone();
                        s.scroll_handle.scroll_to_item(0, VirtualScrollAlign::Start);
                    });
                }
                value
            })
            .unwrap_or_default();

        let (pointer_state, pointer) =
            use_pointer_state(self.id.with_suffix("ptr"), self.disabled, window, cx);
        let popup_state = use_popup_state(self.id.with_suffix("popup-state"), window, cx);

        if self.disabled {
            popup_state.close(cx);
        }

        let is_open = !self.disabled && popup_state.is_open(cx);
        let (internal_selected, measured_content_width, scroll_handle) = {
            let s = state.read(cx);
            (
                s.selected_index,
                s.measured_content_width,
                s.scroll_handle.clone(),
            )
        };

        let width_probe = render_width_probe(
            is_open,
            measured_content_width,
            &self.items,
            self.searchable,
            &state,
        );

        let effective_selected = self.selected_index.or(internal_selected);
        let trigger = render_combo_trigger(
            ComboTriggerConfig {
                id: &self.id,
                disabled: self.disabled,
                error: self.error,
                is_open,
                effective_selected,
                placeholder: self.placeholder,
                style: &self.style,
                palette,
                pointer,
                pointer_state,
                items: &self.items,
                state: state.clone(),
                popup: popup_state.clone(),
                search_input: search_input.clone(),
            },
            window,
            cx,
        );

        let filtered_indices: Vec<usize> = if self.searchable {
            filter_combo_indices(&self.items, &query, self.filter_by.as_ref())
        } else {
            (0..self.items.len()).collect()
        };
        let filtered_renderers: Vec<ItemRenderer> = filtered_indices
            .iter()
            .map(|&idx| self.items[idx].render.clone())
            .collect();
        let filtered_count = filtered_renderers.len();
        let filtered_selected = effective_selected
            .and_then(|orig| filtered_indices.iter().position(|&idx| idx == orig));

        let scale = window_rem_scale(window);
        let scaled_item_h = ITEM_HEIGHT * scale;
        let search_chrome_h = if self.searchable {
            (SEARCH_POPUP_PADDING * 2.0 + SEARCH_BOX_HEIGHT + SEARCH_BOX_GAP) * scale
        } else {
            0.0
        };
        let preferred_height = if filtered_count == 0 {
            px(56.0 * scale + search_chrome_h)
        } else {
            px(filtered_count as f32 * scaled_item_h + 8.0 * scale + search_chrome_h)
        };

        let anchor_w = popup_state
            .anchor_bounds(cx)
            .map(|b| b.size.width)
            .unwrap_or_else(|| px(64.0 * scale));
        let max_popup_w = self
            .max_drop_down_width
            .to_pixels(window.rem_size())
            .max(anchor_w);

        let dismiss_state = state.clone();
        let dismiss_popup = popup_state.clone();
        let content_popup = popup_state.clone();
        let dismiss_search = search_input.clone();
        let on_change: Option<crate::utils::callbacks::SharedValueHandler<usize>> =
            self.on_change.map(Rc::from);

        let list_id = self.id.with_suffix("list");
        let search_id = self.id.with_suffix("search");
        let searchable = self.searchable;

        let popup = PleasantPopup::with_state(self.id.with_suffix("popup"), &popup_state)
            .open(is_open)
            .max_width(max_popup_w)
            .max_height(self.max_drop_down_height)
            .preferred_height(preferred_height)
            .on_dismiss(move |window, cx| {
                close_popup(&dismiss_state, &dismiss_popup, &dismiss_search, window, cx);
            })
            .content_with_height(move |available_height, window, _cx| {
                render_dropdown_content(
                    DropdownContentConfig {
                        list_id,
                        search_id,
                        searchable,
                        anchor_w,
                        max_popup_w,
                        available_height,
                        measured_content_width,
                        filtered_count,
                        filtered_selected,
                        filtered_indices,
                        filtered_renderers,
                        scroll_handle,
                        search_input,
                        width_probe,
                        palette,
                        state,
                        popup: content_popup,
                        on_change,
                    },
                    window,
                )
            });

        div().child(trigger.popup_anchor(&popup_state)).child(popup)
    }
}

#[derive(Clone, Copy)]
struct ComboPalette {
    bg_normal: Hsla,
    bg_hover: Hsla,
    ripple_color: Hsla,
    text_primary: Hsla,
    text_secondary: Hsla,
    bg_level2: Hsla,
    placeholder_color: Hsla,
    error_border: Hsla,
}

impl ComboPalette {
    fn resolve(cx: &App) -> Self {
        let colors = &cx.global::<AppTheme>().colors;
        let text_secondary: Hsla = colors.text_color_2().into();
        let bg_normal = colors.control_color();
        Self {
            bg_normal: bg_normal.into(),
            bg_hover: colors.apply_state(bg_normal, ControlState::Hover).into(),
            ripple_color: colors.state_overlay(bg_normal, ControlState::Pressed).into(),
            text_primary: colors.text_color_1().into(),
            text_secondary,
            bg_level2: colors.background_color_2().into(),
            placeholder_color: text_secondary.opacity(0.65),
            error_border: colors.critical_color().into(),
        }
    }
}

fn ensure_search_input(
    searchable: bool,
    search_placeholder: Option<&SharedString>,
    state: &Entity<ComboBoxState>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<InputState>> {
    if !searchable {
        return None;
    }
    if let Some(existing) = state.read(cx).search_input.clone() {
        return Some(existing);
    }

    let placeholder = search_placeholder
        .cloned()
        .unwrap_or_else(|| SharedString::new_static("Search..."));
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
    let observe_weak = state.downgrade();
    let sub = cx.observe(&input, move |_, cx| {
        let _ = observe_weak.update(cx, |_, cx| cx.notify());
    });
    state.update(cx, |s, _| {
        s.search_input = Some(input.clone());
        s._search_sub = Some(sub);
    });
    Some(input)
}

fn render_width_probe(
    is_open: bool,
    measured_content_width: Option<Pixels>,
    items: &[ComboBoxItem],
    searchable: bool,
    state: &Entity<ComboBoxState>,
) -> Option<AnyElement> {
    if !is_open || measured_content_width.is_some() || items.is_empty() {
        return None;
    }

    let sample: Vec<ItemRenderer> = items
        .iter()
        .take(MAX_MEASURE_ITEMS)
        .map(|item| item.render.clone())
        .collect();
    let measure_state = state.clone();

    Some(
        canvas(
            move |_bounds, window, cx| {
                let scale = window_rem_scale(window);
                let mut max_w = 0.0_f32;
                for render_item in &sample {
                    let mut el = render_item(window, cx);
                    let size = el.layout_as_root(
                        Size {
                            width: AvailableSpace::MaxContent,
                            height: AvailableSpace::Definite(px(ITEM_HEIGHT * scale)),
                        },
                        window,
                        cx,
                    );
                    max_w = max_w.max(f32::from(size.width));
                }

                let search_chrome = if searchable {
                    SEARCH_POPUP_PADDING * 2.0
                } else {
                    0.0
                };
                let measured = px(max_w + (ITEM_HORIZONTAL_CHROME + search_chrome) * scale);

                measure_state.update(cx, |s, cx| {
                    if s.measured_content_width != Some(measured) {
                        s.measured_content_width = Some(measured);
                        cx.notify();
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
        .into_any_element(),
    )
}

struct ComboTriggerConfig<'a> {
    id: &'a ElementId,
    disabled: bool,
    error: bool,
    is_open: bool,
    effective_selected: Option<usize>,
    placeholder: Option<SharedString>,
    style: &'a StyleRefinement,
    palette: ComboPalette,
    pointer: PointerState,
    pointer_state: Entity<PointerState>,
    items: &'a [ComboBoxItem],
    state: Entity<ComboBoxState>,
    popup: Entity<PopupState>,
    search_input: Option<Entity<InputState>>,
}

fn render_combo_trigger(
    cfg: ComboTriggerConfig<'_>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let is_hot = !cfg.disabled && (cfg.pointer.is_hot() || cfg.is_open);
    let trigger_bg = use_transition(
        cfg.id.with_suffix("hover"),
        if is_hot {
            cfg.palette.bg_hover
        } else {
            cfg.palette.bg_normal
        },
        (NORMAL_TRANSITION, PleasantEasing::EaseInOut),
        window,
        cx,
    );

    let selected_element = cfg
        .effective_selected
        .and_then(|idx| cfg.items.get(idx))
        .map(|item| (item.render)(window, cx));

    let toggle_state = cfg.state;
    let toggle_popup = cfg.popup;
    let toggle_search = cfg.search_input;
    let effective_selected = cfg.effective_selected;

    let mut trigger = h_stack()
        .id(cfg.id.with_suffix("trigger"))
        .relative()
        .justify_between()
        .min_w(spx(64.0))
        .min_h(spx(32.0))
        .pl(spx(12.0))
        .rounded(spx(f32::MAX))
        .bg(trigger_bg)
        .when(cfg.error, |this| {
            this.border_1().border_color(cfg.palette.error_border)
        })
        .disabled_style(cfg.disabled)
        .child(
            h_stack()
                .flex_1()
                .text_role(TextRole::Body)
                .map(|this| match selected_element {
                    Some(el) => this.text_color(cfg.palette.text_primary).child(el),
                    None => this
                        .text_color(cfg.palette.placeholder_color)
                        .truncate()
                        .child(cfg.placeholder.unwrap_or_default()),
                }),
        )
        .child(
            center().ml(spx(12.0)).mr(spx(10.0)).child(
                PleasantIcon::CHEVRON_DOWN
                    .view()
                    .size(spx(20.0))
                    .text_color(cfg.palette.text_secondary),
            ),
        )
        .when(!cfg.disabled, |this| {
            this.cursor_pointer()
                .track_pointer(&cfg.pointer_state)
                .on_click(move |_, window, cx| {
                    let opened = toggle_popup.toggle(cx);
                    toggle_state.update(cx, |s, cx| {
                        if opened {
                            s.measured_content_width = None;
                            if let Some(idx) = effective_selected {
                                s.scroll_handle.scroll_to_item(idx, VirtualScrollAlign::Center);
                            }
                        } else {
                            s.last_query = SharedString::default();
                        }
                        cx.notify();
                    });
                    if let Some(ref input) = toggle_search {
                        if opened {
                            input.focus_handle(cx).focus(window, cx);
                        } else {
                            input.update(cx, |i, cx| i.set_value("", window, cx));
                        }
                    }
                })
                .with_ripple(
                    cfg.id.with_suffix("ripple"),
                    RippleConfig::new(cfg.palette.ripple_color).pill(),
                    window,
                    cx,
                )
        });

    trigger.style().refine(cfg.style);
    trigger
}

struct DropdownContentConfig {
    list_id: ElementId,
    search_id: ElementId,
    searchable: bool,
    anchor_w: Pixels,
    max_popup_w: Pixels,
    available_height: Pixels,
    measured_content_width: Option<Pixels>,
    filtered_count: usize,
    filtered_selected: Option<usize>,
    filtered_indices: Vec<usize>,
    filtered_renderers: Vec<ItemRenderer>,
    scroll_handle: VirtualScrollHandle,
    search_input: Option<Entity<InputState>>,
    width_probe: Option<AnyElement>,
    palette: ComboPalette,
    state: Entity<ComboBoxState>,
    popup: Entity<PopupState>,
    on_change: Option<crate::utils::callbacks::SharedValueHandler<usize>>,
}

fn render_dropdown_content(cfg: DropdownContentConfig, window: &Window) -> AnyElement {
    let border_w = px(2.0);
    let scale = window_rem_scale(window);
    let scaled_item_h = ITEM_HEIGHT * scale;
    let search_chrome_v = if cfg.searchable {
        (SEARCH_POPUP_PADDING * 2.0 + SEARCH_BOX_HEIGHT + SEARCH_BOX_GAP) * scale
    } else {
        0.0
    };
    let search_chrome_h = if cfg.searchable {
        px(SEARCH_POPUP_PADDING * 2.0 * scale)
    } else {
        px(0.0)
    };

    let total_list_h = px(cfg.filtered_count as f32 * scaled_item_h);
    let max_list_h =
        (cfg.available_height - px(8.0 * scale + search_chrome_v)).max(px(scaled_item_h));
    let list_height = total_list_h.min(max_list_h);
    let has_scrollbar = cfg.filtered_count > 0 && total_list_h > max_list_h + px(1.0);

    let extra_sb = if has_scrollbar {
        px(SCROLLBAR_RESERVE * scale)
    } else {
        px(0.0)
    };

    let target_popup_w = cfg
        .measured_content_width
        .map(|w| w + extra_sb + border_w)
        .unwrap_or(cfg.anchor_w)
        .clamp(cfg.anchor_w, cfg.max_popup_w);
    let list_width = (target_popup_w - border_w - search_chrome_h).max(px(0.0));

    let list_area = if cfg.filtered_count == 0 {
        center()
            .w(list_width)
            .my(spx(15.0))
            .text_size(spx(13.0))
            .text_color(cfg.palette.text_secondary)
            .child("No elements")
            .into_any_element()
    } else {
        let list_state = cfg.state.clone();
        let close_state = cfg.state;
        let close_popup_entity = cfg.popup;
        let close_search = cfg.search_input.clone();
        let filtered_indices = cfg.filtered_indices;
        let on_change = cfg.on_change;

        PleasantListBox::new(cfg.list_id)
            .preset(ListItemPreset::ComboBox)
            .item_height(px(scaled_item_h))
            .w(list_width)
            .h(list_height)
            .track_scroll(cfg.scroll_handle)
            .selected_index(cfg.filtered_selected)
            .item_renderers(cfg.filtered_renderers)
            .on_change(move |filtered_idx, window, cx| {
                if let Some(&orig_idx) = filtered_indices.get(filtered_idx) {
                    list_state.update(cx, |s, cx| {
                        s.selected_index = Some(orig_idx);
                        cx.notify();
                    });
                    if let Some(ref cb) = on_change {
                        cb(orig_idx, window, cx);
                    }
                }
            })
            .on_item_click(move |_index, window, cx| {
                close_popup(&close_state, &close_popup_entity, &close_search, window, cx);
            })
            .into_any_element()
    };

    if let Some(search_state) = cfg.search_input {
        v_stack()
            .relative()
            .p(spx(SEARCH_POPUP_PADDING))
            .when_some(cfg.width_probe, |this, probe| this.child(probe))
            .child(
                PleasantTextBox::new(cfg.search_id, &search_state)
                    .clearable(true)
                    .w(list_width)
                    .mb(spx(SEARCH_BOX_GAP))
                    .inner_left(
                        center().pl(spx(10.0)).child(
                            PleasantIcon::SEARCH
                                .view()
                                .size(spx(14.0))
                                .text_color(cfg.palette.text_secondary),
                        ),
                    ),
            )
            .child(
                div()
                    .rounded(CONTROL_CORNER_RADIUS)
                    .bg(cfg.palette.bg_level2)
                    .py(spx(4.0))
                    .child(list_area),
            )
            .into_any_element()
    } else {
        div()
            .relative()
            .py(spx(4.0))
            .when_some(cfg.width_probe, |this, probe| this.child(probe))
            .child(list_area)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use gpui::div;
    use super::{filter_combo_indices, ComboBoxItem, FilterPredicate};
    use crate::utils::items::item_renderer;

    fn test_items() -> Vec<ComboBoxItem> {
        vec![
            ComboBoxItem {
                render: item_renderer(|_, _| div()),
                search_text: Some("Apple".into()),
            },
            ComboBoxItem {
                render: item_renderer(|_, _| div()),
                search_text: None,
            },
            ComboBoxItem {
                render: item_renderer(|_, _| div()),
                search_text: Some("Banana".into()),
            },
            ComboBoxItem {
                render: item_renderer(|_, _| div()),
                search_text: Some("Pineapple".into()),
            },
        ]
    }

    #[test]
    fn filter_empty_query_returns_all_indices() {
        let items = test_items();
        assert_eq!(filter_combo_indices(&items, "", None), vec![0, 1, 2, 3]);
        assert_eq!(filter_combo_indices(&items, "   ", None), vec![0, 1, 2, 3]);
    }

    #[test]
    fn filter_case_insensitive_preserves_original_indices() {
        let items = test_items();
        assert_eq!(filter_combo_indices(&items, "APPLE", None), vec![0, 3]);
        assert_eq!(filter_combo_indices(&items, "ban", None), vec![2]);
        assert_eq!(filter_combo_indices(&items, "xyz", None), Vec::<usize>::new());
    }

    #[test]
    fn filter_custom_predicate() {
        let items = test_items();
        let starts_with: FilterPredicate =
            Rc::new(|text, query| text.to_lowercase().starts_with(&query.to_lowercase()));
        assert_eq!(
            filter_combo_indices(&items, "app", Some(&starts_with)),
            vec![0]
        );
    }
}