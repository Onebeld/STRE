use std::rc::Rc;

use crate::controls::list_item::{ListItemPreset, PleasantListItem};
use crate::controls::scroll_bar::{PleasantScrollBar, ScrollableHandle, VirtualScrollHandle};
use crate::effects::scroll_physics::{PleasantScrollPhysics, PleasantScrollPhysicsConfig};
use crate::theme::AppTheme;
use crate::utils::elements::ElementIdExt;
use gpui_kit::component::Disableable;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

const DEFAULT_ITEM_HEIGHT: f32 = 40.0;
const DEFAULT_SCROLL_STEP: f64 = 20.0;
const SCROLL_EPSILON: f64 = 2.0;
const METRICS_EPSILON: f32 = 0.5;
const SLOT_POOL_SIZE: usize = 128;

pub type ItemRenderer = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
pub type IndexedItemRenderer = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;
type ChangeHandler = Box<dyn Fn(usize, &mut Window, &mut App) + 'static>;
type ItemClickHandler = Box<dyn Fn(usize, &mut Window, &mut App) + 'static>;

enum ItemSource {
    Labels(Vec<SharedString>),
    Renderers(Vec<ItemRenderer>),
    Indexed {
        count: usize,
        render: IndexedItemRenderer,
    },
}

impl ItemSource {
    fn len(&self) -> usize {
        match self {
            Self::Labels(v) => v.len(),
            Self::Renderers(v) => v.len(),
            Self::Indexed { count, .. } => *count,
        }
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn render(&self, index: usize, window: &mut Window, cx: &mut App) -> AnyElement {
        match self {
            Self::Labels(v) => div().truncate().child(v[index].clone()).into_any_element(),
            Self::Renderers(v) => v[index](window, cx),
            Self::Indexed { render, .. } => render(index, window, cx),
        }
    }
}

#[derive(Clone, Copy)]
struct LayoutMetrics {
    viewport: Size<Pixels>,
    item_count: usize,
    item_height_bits: u64,
}

impl LayoutMetrics {
    fn approx_eq(&self, other: &Self, eps: f32) -> bool {
        self.item_count == other.item_count
            && self.item_height_bits == other.item_height_bits
            && (f32::from(self.viewport.width) - f32::from(other.viewport.width)).abs() <= eps
            && (f32::from(self.viewport.height) - f32::from(other.viewport.height)).abs() <= eps
    }
}

#[derive(Default)]
struct ListBoxState {
    handle: VirtualScrollHandle,
    physics: PleasantScrollPhysics,
    selected_index: Option<usize>,
    last_layout: Option<LayoutMetrics>,
}

#[derive(IntoElement)]
pub struct PleasantListBox {
    id: ElementId,
    items: ItemSource,
    selected_index: Option<usize>,
    item_height: Pixels,
    preset: ListItemPreset,
    external_handle: Option<VirtualScrollHandle>,
    animated_scroll: bool,
    drag_scroll_enabled: bool,
    inertia_enabled: bool,
    scroll_step: f64,
    allow_auto_hide: bool,
    empty_text: SharedString,
    disabled: bool,
    on_change: Option<ChangeHandler>,
    on_item_click: Option<ItemClickHandler>,
    style: StyleRefinement,
}

impl PleasantListBox {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: ItemSource::Labels(Vec::new()),
            selected_index: None,
            item_height: px(DEFAULT_ITEM_HEIGHT),
            preset: ListItemPreset::ListBox,
            external_handle: None,
            animated_scroll: true,
            drag_scroll_enabled: true,
            inertia_enabled: true,
            scroll_step: DEFAULT_SCROLL_STEP,
            allow_auto_hide: true,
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

    pub fn item_renderers(mut self, items: Vec<ItemRenderer>) -> Self {
        self.items = ItemSource::Renderers(items);
        self
    }

    pub fn selected_index(mut self, index: Option<usize>) -> Self {
        self.selected_index = index;
        self
    }

    pub fn item_height(mut self, height: Pixels) -> Self {
        self.item_height = height;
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

impl Disableable for PleasantListBox {
    fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl Styled for PleasantListBox {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for PleasantListBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<AppTheme>();
        let text_secondary: Hsla = theme.colors.text_color_2().into();
        let item_height_f64 = (f32::from(self.item_height) as f64).max(1.0);

        if self.items.is_empty() {
            if let Some(ref handle) = self.external_handle {
                let (w, h) = handle.viewport_size_f64();
                handle.update_metrics(size(px(w as f32), px(h as f32)), 0, item_height_f64);
            }
            let mut empty = div()
                .id(self.id)
                .w_full()
                .py(px(15.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0))
                .text_color(text_secondary)
                .child(self.empty_text);
            empty.style().refine(&self.style);
            return empty.into_any_element();
        }

        let state = window.use_keyed_state(self.id.with_suffix("lb-state"), cx, |_, _| {
            ListBoxState::default()
        });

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

        let item_count = self.items.len();
        if let Some(vp) = known_viewport {
            handle.update_metrics(vp, item_count, item_height_f64);
        }

        let physics_cfg = PleasantScrollPhysicsConfig {
            can_scroll_x: false,
            can_scroll_y: !self.disabled,
            animated_scroll: self.animated_scroll && !self.disabled,
            inertia_enabled: self.inertia_enabled && !self.disabled,
            scroll_step: self.scroll_step,
        };

        if state.read(cx).physics.needs_step(&handle, physics_cfg) {
            let needs_next = state.update(cx, |s, _| s.physics.step(&handle, physics_cfg));
            if needs_next {
                window.request_animation_frame();
            }
        }

        let effective_selected = self.selected_index.or(internal_selected);
        let (_, vp_h) = handle.viewport_size_f64();
        let effective_vp_h = if vp_h > 0.5 { vp_h } else { 400.0 };

        let scroll_y = handle.scroll_y();
        let first_index = ((scroll_y / item_height_f64).floor().max(0.0) as usize).min(item_count);
        let sub_offset = -(scroll_y - (first_index as f64 * item_height_f64));
        let visible_count =
            ((effective_vp_h / item_height_f64).ceil() as usize + 2).min(SLOT_POOL_SIZE);
        let end_index = (first_index + visible_count).min(item_count);

        let on_change = self.on_change.map(Rc::new);
        let on_item_click = self.on_item_click.map(Rc::new);

        let mut visible_rows = div()
            .absolute()
            .top(px(sub_offset as f32))
            .left_0()
            .right_0()
            .flex()
            .flex_col();

        for index in first_index..end_index {
            let is_selected = effective_selected == Some(index);
            let content = self.items.render(index, window, cx);
            let item_id = self.id.with_index(index % SLOT_POOL_SIZE);

            let click_state = state.clone();
            let item_on_change = on_change.clone();
            let item_on_click = on_item_click.clone();

            let item = match self.preset {
                ListItemPreset::ListBox => PleasantListItem::list_box(item_id),
                ListItemPreset::HorizontalListBox => PleasantListItem::horizontal_list_box(item_id),
                ListItemPreset::ComboBox => PleasantListItem::combo_box(item_id),
            }
                .h(self.item_height)
                .w_full()
                .selected(is_selected)
                .disabled(self.disabled)
                .child(content)
                .on_select(move |window, cx| {
                    if click_state.read(cx).physics.should_suppress_click() {
                        return;
                    }
                    if !is_selected {
                        click_state.update(cx, |s, cx| {
                            s.selected_index = Some(index);
                            cx.notify();
                        });
                        if let Some(ref cb) = item_on_change {
                            cb(index, window, cx);
                        }
                    }
                    if let Some(ref cb) = item_on_click {
                        cb(index, window, cx);
                    }
                });

            visible_rows = visible_rows.child(item);
        }

        let prepaint_state = state.clone();
        let sync_handle = handle.clone();
        let drag_state = state.clone();
        let drag_handle = handle.clone();
        let drag_enabled = self.drag_scroll_enabled && !self.disabled;

        let post_layout_observer = canvas(
            move |bounds, _window, cx| {
                let metrics = LayoutMetrics {
                    viewport: bounds.size,
                    item_count,
                    item_height_bits: item_height_f64.to_bits(),
                };
                let changed = prepaint_state
                    .read(cx)
                    .last_layout
                    .map(|prev| !prev.approx_eq(&metrics, METRICS_EPSILON))
                    .unwrap_or(true);
                if changed {
                    sync_handle.update_metrics(bounds.size, item_count, item_height_f64);
                    prepaint_state.update(cx, |s, cx| {
                        s.last_layout = Some(metrics);
                        cx.notify();
                    });
                }
            },
            move |_bounds, _, window, cx| {
                if !drag_enabled || !drag_state.read(cx).physics.is_pointer_down() {
                    return;
                }

                let move_state = drag_state.clone();
                let move_handle = drag_handle.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    if event.pressed_button != Some(MouseButton::Left) {
                        move_state.update(cx, |s, cx| {
                            if s.physics.cancel() {
                                cx.notify();
                            }
                        });
                        return;
                    }
                    move_state.update(cx, |s, cx| {
                        if s.physics.update_drag(event.position, &move_handle, physics_cfg) {
                            cx.notify();
                        }
                    });
                });

                let up_state = drag_state.clone();
                window.on_mouse_event(move |_event: &MouseUpEvent, phase, _window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    up_state.update(cx, |s, cx| {
                        if s.physics.end_drag(physics_cfg.inertia_enabled) {
                            cx.notify();
                        }
                    });
                });
            },
        )
            .absolute()
            .inset_0()
            .size_full();

        let has_vertical = handle.max_scroll_y() > SCROLL_EPSILON;

        let mut root = div()
            .id(self.id.clone())
            .relative()
            .overflow_hidden()
            .when(self.disabled, |this| this.opacity(0.5))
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
                let down_state = state.clone();
                let down_handle = handle.clone();
                let up_state = state.clone();

                this.on_mouse_down(MouseButton::Left, move |event, _window, cx| {
                    down_state.update(cx, |s, cx| {
                        s.physics.begin_drag(event.position, &down_handle);
                        cx.notify();
                    });
                })
                    .on_mouse_up(MouseButton::Left, move |_event, _window, cx| {
                        up_state.update(cx, |s, cx| {
                            if s.physics.end_drag(physics_cfg.inertia_enabled) {
                                cx.notify();
                            }
                        });
                    })
            })
            .child(visible_rows)
            .child(post_layout_observer)
            .when(has_vertical, |this| {
                this.child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .bottom_0()
                        .child(
                            PleasantScrollBar::vertical(
                                self.id.with_suffix("v-bar"),
                                handle.clone(),
                            )
                                .allow_auto_hide(self.allow_auto_hide)
                                .line_step(px(self.scroll_step as f32))
                                .disabled(self.disabled),
                        ),
                )
            });

        root.style().refine(&self.style);
        root.into_any()
    }
}