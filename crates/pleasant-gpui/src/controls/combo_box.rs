use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::motion::{transition, Easing, Transition};
use gpui_kit::component::{Disableable};
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder;
use crate::controls::list_box::{ItemRenderer, PleasantListBox};
use crate::controls::list_item::{ListItemPreset};
use crate::controls::popup::{track_bounds, PleasantPopup};
use crate::controls::scroll_bar::{VirtualScrollAlign, VirtualScrollHandle};
use crate::effects::ripple::{RippleConfig, RippleExt};
use crate::icons::PleasantIcon;
use crate::system_accent::SystemAccent;
use crate::theme::AppTheme;
use crate::utils::color::lerp_color;
use crate::utils::elements::ElementIdExt;

const HOVER_DURATION: Duration = Duration::from_millis(100);
const ITEM_HEIGHT: f32 = 34.0;

type ChangeHandler = Box<dyn Fn(usize, &mut Window, &mut App) + 'static>;

#[derive(Default)]
struct ComboBoxState {
    is_open: bool,
    is_hovered: bool,
    selected_index: Option<usize>,
    trigger_bounds: Option<Bounds<Pixels>>,
    scroll_handle: VirtualScrollHandle,
}

#[derive(IntoElement)]
pub struct PleasantComboBox {
    id: ElementId,
    items: Vec<ItemRenderer>,
    selected_index: Option<usize>,
    placeholder: Option<SharedString>,
    max_drop_down_height: Pixels,
    disabled: bool,
    error: bool,
    on_change: Option<ChangeHandler>,
    style: StyleRefinement,
}

impl PleasantComboBox {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            selected_index: None,
            placeholder: None,
            max_drop_down_height: px(500.0),
            disabled: false,
            error: false,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn items(mut self, items: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.items = items
            .into_iter()
            .map(|text| {
                let label: SharedString = text.into();
                let renderer: ItemRenderer = Rc::new(move |_, _| {
                    div().truncate().child(label.clone()).into_any_element()
                });
                renderer
            })
            .collect();
        self
    }

    pub fn item<E: IntoElement>(
        mut self,
        render: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.items
            .push(Rc::new(move |window, cx| render(window, cx).into_any_element()));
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
        let render = Rc::new(render);
        self.items = items
            .into_iter()
            .map(|item| {
                let render = render.clone();
                let renderer: ItemRenderer =
                    Rc::new(move |window, cx| render(&item, window, cx).into_any_element());
                renderer
            })
            .collect();
        self
    }

    pub fn selected_index(mut self, index: Option<usize>) -> Self {
        self.selected_index = index;
        self
    }

    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    pub fn max_drop_down_height(mut self, height: Pixels) -> Self {
        self.max_drop_down_height = height;
        self
    }

    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }
}

impl Disableable for PleasantComboBox {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Styled for PleasantComboBox {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for PleasantComboBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<AppTheme>();
        let bg_normal: Hsla = theme.colors.control_color_1().into();
        let bg_hover: Hsla = theme.colors.control_color_2().into();
        let ripple_color: Hsla = theme.colors.control_color_3().into();
        let text_primary: Hsla = theme.colors.text_color_1().into();
        let text_secondary: Hsla = theme.colors.text_color_2().into();
        let placeholder_color = text_secondary.opacity(0.65);
        let error_border: Hsla = rgb(0xc42b1c).into();
        let accent_pill: Hsla = cx.global::<SystemAccent>().color.into();

        let state = window.use_keyed_state((self.id.clone(), "combobox-state"), cx, |_, _| {
            ComboBoxState::default()
        });

        let (is_open, is_hovered, internal_selected, trigger_bounds) = {
            let s = state.read(cx);
            (
                !self.disabled && s.is_open,
                !self.disabled && (s.is_hovered || s.is_open),
                s.selected_index,
                s.trigger_bounds,
            )
        };

        let effective_selected = self.selected_index.or(internal_selected);

        let hover_progress = transition(
            (self.id.clone(), "combobox-hover"),
            if is_hovered { 1.0_f32 } else { 0.0_f32 },
            Transition::new(HOVER_DURATION).easing(Easing::EaseInOut),
            window,
            cx,
        );
        let trigger_bg = lerp_color(bg_normal, bg_hover, hover_progress);

        let selected_element = effective_selected
            .and_then(|idx| self.items.get(idx))
            .map(|render_item| render_item(window, cx));

        let measure_state = state.clone();
        let bounds_tracker = track_bounds(move |bounds, _window, cx| {
            if measure_state.read(cx).trigger_bounds != Some(bounds) {
                measure_state.update(cx, |s, _| s.trigger_bounds = Some(bounds));
            }
        });

        let hover_state = state.clone();
        let toggle_state = state.clone();

        let mut trigger = div()
            .id((self.id.clone(), "trigger"))
            .relative()
            .flex()
            .items_center()
            .justify_between()
            .min_w(px(64.0))
            .min_h(px(32.0))
            .pl(px(12.0))
            .rounded(px(f32::MAX))
            .bg(trigger_bg)
            .when(self.error, |this| this.border_1().border_color(error_border))
            .when(self.disabled, |this| {
                this.opacity(0.5).cursor_not_allowed()
            })
            .child(bounds_tracker)
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(14.0))
                    .map(|this| match selected_element {
                        Some(el) => this.text_color(text_primary).child(el),
                        None => this
                            .text_color(placeholder_color)
                            .truncate()
                            .child(self.placeholder.unwrap_or_default()),
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .ml(px(12.0))
                    .mr(px(10.0))
                    .child(
                        PleasantIcon::CHEVRON_DOWN.into_icon()
                            .size(px(20.0))
                            .text_color(text_secondary),
                    ),
            )
            .when(!self.disabled, |this| {
                this.cursor_pointer()
                    .on_hover(move |&hovered, window, cx| {
                        hover_state.update(cx, |s, cx| {
                            if s.is_hovered != hovered {
                                s.is_hovered = hovered;
                                cx.notify();
                            }
                        });
                        window.refresh();
                    })
                    .on_click(move |_, window, cx| {
                        toggle_state.update(cx, |s, cx| {
                            s.is_open = !s.is_open;

                            if s.is_open {
                                if let Some(idx) = effective_selected {
                                    s.scroll_handle.scroll_to_item(idx, VirtualScrollAlign::Center);
                                }
                            }

                            cx.notify();
                        });
                        window.refresh();
                    })
                    .with_ripple(
                        (self.id.clone(), "ripple"),
                        RippleConfig::new(ripple_color).pill(),
                        window,
                        cx,
                    )
            });

        trigger.style().refine(&self.style);

        let dismiss_state = state.clone();
        let on_change = self.on_change.map(Rc::new);
        let item_count = self.items.len();
        let items = self.items;
        let scroll_handle = state.read(cx).scroll_handle.clone();
        let list_id = self.id.clone();
        let list_state = state.clone();
        let close_state = list_state.clone();

        let preferred_height = if item_count == 0 {
            px(56.0)
        } else {
            px(item_count as f32 * ITEM_HEIGHT + 8.0)
        };

        let popup = PleasantPopup::new((self.id.clone(), "popup"))
            .open(is_open)
            .anchor_bounds(trigger_bounds)
            .max_height(self.max_drop_down_height)
            .preferred_height(preferred_height)
            .on_dismiss(move |_window, cx| {
                dismiss_state.update(cx, |s, cx| {
                    if s.is_open {
                        s.is_open = false;
                        cx.notify();
                    }
                });
            })
            .content_with_height(move |available_height, _window, _cx| {
                if item_count == 0 {
                    div()
                        .w_full()
                        .my(px(15.0))
                        .flex()
                        .justify_center()
                        .text_size(px(13.0))
                        .text_color(text_secondary)
                        .child("No elements")
                        .into_any_element()
                } else {
                    let list_height = px(item_count as f32 * ITEM_HEIGHT)
                        .min((available_height - px(8.0)).max(px(ITEM_HEIGHT)));

                    div()
                        .py(px(4.0))
                        .child(
                            PleasantListBox::new(list_id.with_suffix("list"))
                                .preset(ListItemPreset::ComboBox)
                                .item_height(px(ITEM_HEIGHT))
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
                        ).into_any_element()
                }
            });

        div().child(trigger).child(popup)
    }
}