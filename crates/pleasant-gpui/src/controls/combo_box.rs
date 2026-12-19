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
use crate::constants::NORMAL_TRANSITION;
use crate::controls::list_box::{ItemRenderer, PleasantListBox};
use crate::controls::list_item::ListItemPreset;
use crate::controls::popup::{PleasantPopup, use_anchor_bounds};
use crate::controls::scroll_bar::{VirtualScrollAlign, VirtualScrollHandle};
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::icons::PleasantIcon;
use crate::{impl_disableable, impl_styled};
use crate::theme::AppTheme;
use crate::utils::callbacks::ValueHandler;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::{use_pointer_state, StatefulInteractiveExt};
use crate::utils::items::{item_renderer, mapped_renderers, text_renderers};
use crate::utils::layout::{center, h_stack};
use crate::utils::rem_scale::{spx, window_rem_scale};
use crate::utils::style::PleasantStyledExt;
use crate::utils::transition::{use_transition, PleasantEasing};

const ITEM_HEIGHT: f32 = 34.0;
const DEFAULT_MAX_DROP_DOWN_WIDTH: Pixels = px(500.0);
const MAX_MEASURE_ITEMS: usize = 64;
const ITEM_HORIZONTAL_CHROME: f32 = 36.0;
const SCROLLBAR_RESERVE: f32 = 5.0;

#[derive(Default)]
struct ComboBoxState {
    is_open: bool,
    selected_index: Option<usize>,
    measured_content_width: Option<Pixels>,
    scroll_handle: VirtualScrollHandle,
}

/// Selectable drop-down control supporting string items or custom item renderers.
#[derive(IntoElement)]
pub struct PleasantComboBox {
    id: ElementId,
    items: Vec<ItemRenderer>,
    selected_index: Option<usize>,
    placeholder: Option<SharedString>,
    max_drop_down_height: Pixels,
    disabled: bool,
    error: bool,
    max_drop_down_width: Pixels,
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
            max_drop_down_height: px(500.0),
            disabled: false,
            error: false,
            max_drop_down_width: DEFAULT_MAX_DROP_DOWN_WIDTH,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    /// Populates the list from string-convertible labels.
    pub fn items(mut self, items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.items = text_renderers(items);
        self
    }

    /// Appends a single custom-rendered item row.
    pub fn item<E: IntoElement>(
        mut self,
        render: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.items.push(item_renderer(render));
        self
    }

    /// Populates the list by mapping typed values `T` through a custom row renderer.
    pub fn items_with<T: 'static, E: IntoElement>(
        mut self,
        items: impl IntoIterator<Item = T>,
        render: impl Fn(&T, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.items = mapped_renderers(items, render);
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

    /// Caps the drop-down popup height (in base `1.0x` pixels, scaled automatically).
    pub fn max_drop_down_height(mut self, height: Pixels) -> Self {
        self.max_drop_down_height = height;
        self
    }

    /// Caps the drop-down popup width (in base `1.0x` pixels, scaled automatically).
    pub fn max_drop_down_width(mut self, width: Pixels) -> Self {
        self.max_drop_down_width = width;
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

impl_disableable!(PleasantComboBox);
impl_styled!(PleasantComboBox);

impl RenderOnce for PleasantComboBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<AppTheme>();
        let bg_normal: Hsla = theme.colors.control_color_1().into();
        let bg_hover: Hsla = theme.colors.control_color_2().into();
        let ripple_color: Hsla = theme.colors.control_color_3().into();
        let text_primary: Hsla = theme.colors.text_color_1().into();
        let text_secondary: Hsla = theme.colors.text_color_2().into();
        let placeholder_color = text_secondary.opacity(0.65);
        let error_border: Hsla = theme.colors.critical_color().into();

        let state = window.use_keyed_state(self.id.with_suffix("state"), cx, |_, _| {
            ComboBoxState::default()
        });

        let (pointer_state, pointer) =
            use_pointer_state(self.id.with_suffix("ptr"), self.disabled, window, cx);
        let (trigger_bounds, bounds_tracker) =
            use_anchor_bounds(self.id.with_suffix("bounds"), window, cx);

        let (is_open, internal_selected, measured_content_width, scroll_handle) = {
            let s = state.read(cx);
            (
                !self.disabled && s.is_open,
                s.selected_index,
                s.measured_content_width,
                s.scroll_handle.clone(),
            )
        };

        let width_probe = if is_open && measured_content_width.is_none() && !self.items.is_empty() {
            let sample: Vec<ItemRenderer> = self.items.iter().take(MAX_MEASURE_ITEMS).cloned().collect();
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

                        let measured = px(max_w + ITEM_HORIZONTAL_CHROME * scale);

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
                    .size_0(),
            )
        } else {
            None
        };

        let effective_selected = self.selected_index.or(internal_selected);
        let is_hot = !self.disabled && (pointer.is_hot() || is_open);

        let trigger_bg = use_transition(
            self.id.with_suffix("hover"),
            if is_hot { bg_hover } else { bg_normal },
            (NORMAL_TRANSITION, PleasantEasing::EaseInOut),
            window,
            cx,
        );

        let selected_element = effective_selected
            .and_then(|idx| self.items.get(idx))
            .map(|render_item| render_item(window, cx));

        let toggle_state = state.clone();

        let mut trigger = h_stack()
            .id(self.id.with_suffix("trigger"))
            .relative()
            .justify_between()
            .min_w(spx(64.0))
            .min_h(spx(32.0))
            .pl(spx(12.0))
            .rounded(spx(f32::MAX))
            .bg(trigger_bg)
            .when(self.error, |this| this.border_1().border_color(error_border))
            .disabled_style(self.disabled)
            .child(bounds_tracker)
            .child(
                h_stack()
                    .flex_1()
                    .text_size(spx(14.0))
                    .map(|this| match selected_element {
                        Some(el) => this.text_color(text_primary).child(el),
                        None => this
                            .text_color(placeholder_color)
                            .truncate()
                            .child(self.placeholder.unwrap_or_default()),
                    }),
            )
            .child(
                center()
                    .ml(spx(12.0))
                    .mr(spx(10.0))
                    .child(
                        PleasantIcon::CHEVRON_DOWN
                            .view()
                            .size(spx(20.0))
                            .text_color(text_secondary),
                    ),
            )
            .when(!self.disabled, |this| {
                this.cursor_pointer()
                    .track_pointer(&pointer_state)
                    .on_click(move |_, _window, cx| {
                        toggle_state.update(cx, |s, cx| {
                            s.is_open = !s.is_open;
                            if s.is_open {
                                s.measured_content_width = None;
                                if let Some(idx) = effective_selected {
                                    s.scroll_handle.scroll_to_item(idx, VirtualScrollAlign::Center);
                                }
                            }
                            cx.notify();
                        });
                    })
                    .with_ripple(
                        self.id.with_suffix("ripple"),
                        RippleConfig::new(ripple_color).pill(),
                        window,
                        cx,
                    )
            });

        trigger.style().refine(&self.style);

        let dismiss_state = state.clone();
        let list_state = state.clone();
        let close_state = state;
        let on_change = self.on_change.map(Rc::new);
        let item_count = self.items.len();
        let items = self.items;
        let list_id = self.id.with_suffix("list");

        let scale = window_rem_scale(window);
        let scaled_item_h = ITEM_HEIGHT * scale;
        let preferred_height = if item_count == 0 {
            px(56.0 * scale)
        } else {
            px(item_count as f32 * scaled_item_h + 8.0 * scale)
        };

        let anchor_w = trigger_bounds
            .map(|b| b.size.width)
            .unwrap_or_else(|| px(64.0 * scale));
        let max_popup_w = (self.max_drop_down_width * scale).max(anchor_w);
        let border_w = px(2.0);

        let popup = PleasantPopup::new(self.id.with_suffix("popup"))
            .open(is_open)
            .anchor_bounds(trigger_bounds)
            .max_width(max_popup_w)
            .max_height(self.max_drop_down_height * scale)
            .preferred_height(preferred_height)
            .on_dismiss(move |_window, cx| {
                dismiss_state.update(cx, |s, cx| {
                    if s.is_open {
                        s.is_open = false;
                        cx.notify();
                    }
                });
            })
            .content_with_height(move |available_height, window, _cx| {
                if item_count == 0 {
                    center()
                        .w_full()
                        .my(spx(15.0))
                        .text_size(spx(13.0))
                        .text_color(text_secondary)
                        .child("No elements")
                        .into_any_element()
                } else {
                    let scale = window_rem_scale(window);
                    let scaled_item_h = ITEM_HEIGHT * scale;
                    let total_list_h = px(item_count as f32 * scaled_item_h);
                    let max_list_h =
                        (available_height - px(8.0 * scale)).max(px(scaled_item_h));
                    let list_height = total_list_h.min(max_list_h);
                    let has_scrollbar = total_list_h > max_list_h + px(1.0);

                    let extra_sb = if has_scrollbar {
                        px(SCROLLBAR_RESERVE * scale)
                    } else {
                        px(0.0)
                    };

                    let target_popup_w = measured_content_width
                        .map(|w| w + extra_sb + border_w)
                        .unwrap_or(anchor_w)
                        .clamp(anchor_w, max_popup_w);
                    let list_width = (target_popup_w - border_w).max(px(0.0));

                    div()
                        .relative()
                        .py(spx(4.0))
                        .when_some(width_probe, |this, probe| this.child(probe))
                        .child(
                            PleasantListBox::new(list_id)
                                .preset(ListItemPreset::ComboBox)
                                .item_height(px(scaled_item_h))
                                .w(list_width)
                                .h(list_height)
                                .track_scroll(scroll_handle)
                                .selected_index(effective_selected)
                                .item_renderers(items)
                                .on_change(move |index, window, cx| {
                                    list_state.update(cx, |s, cx| {
                                        s.selected_index = Some(index);
                                        cx.notify();
                                    });
                                    if let Some(ref cb) = on_change {
                                        cb(index, window, cx);
                                    }
                                })
                                .on_item_click(move |_index, _window, cx| {
                                    close_state.update(cx, |s, cx| {
                                        s.is_open = false;
                                        cx.notify();
                                    });
                                }),
                        )
                        .into_any_element()
                }
            });

        div().child(trigger).child(popup)
    }
}