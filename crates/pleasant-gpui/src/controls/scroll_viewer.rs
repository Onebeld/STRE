use crate::controls::scroll_bar::PleasantScrollBar;
use crate::effects::scroll_physics::{PleasantScrollPhysics, PleasantScrollPhysicsConfig};
use crate::utils::elements::ElementIdExt;
use gpui::prelude::FluentBuilder;
use gpui::*;
use crate::{impl_parent_element, impl_styled};
use crate::utils::rem_scale::spx;

const DEFAULT_SCROLL_STEP: f32 = 15.0;
const SCROLL_EPSILON: f32 = 2.0;
const METRICS_EPSILON: f32 = 0.5;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScrollBarVisibility {
    Disabled,
    #[default]
    Auto,
    Visible,
}

#[derive(Clone, Copy, PartialEq)]
struct ScrollMetrics {
    max_offset: Point<Pixels>,
    viewport: Size<Pixels>,
}

impl ScrollMetrics {
    fn approx_eq(&self, other: &Self, eps: f32) -> bool {
        (f32::from(self.max_offset.x) - f32::from(other.max_offset.x)).abs() <= eps
            && (f32::from(self.max_offset.y) - f32::from(other.max_offset.y)).abs() <= eps
            && (f32::from(self.viewport.width) - f32::from(other.viewport.width)).abs() <= eps
            && (f32::from(self.viewport.height) - f32::from(other.viewport.height)).abs() <= eps
    }
}

#[derive(Default)]
struct ScrollViewerState {
    handle: ScrollHandle,
    physics: PleasantScrollPhysics,
    last_metrics: Option<ScrollMetrics>,
}

#[derive(IntoElement)]
pub struct PleasantScrollViewer {
    id: ElementId,
    external_handle: Option<ScrollHandle>,
    vertical_visibility: ScrollBarVisibility,
    horizontal_visibility: ScrollBarVisibility,
    animated_scroll: bool,
    drag_scroll_enabled: bool,
    inertia_enabled: bool,
    scroll_step: f32,
    allow_auto_hide: bool,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

impl PleasantScrollViewer {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            external_handle: None,
            vertical_visibility: ScrollBarVisibility::Auto,
            horizontal_visibility: ScrollBarVisibility::Disabled,
            animated_scroll: true,
            drag_scroll_enabled: true,
            inertia_enabled: true,
            scroll_step: DEFAULT_SCROLL_STEP,
            allow_auto_hide: true,
            children: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    pub fn track_scroll(mut self, handle: ScrollHandle) -> Self {
        self.external_handle = Some(handle);
        self
    }

    pub fn vertical_scroll_bar(mut self, visibility: ScrollBarVisibility) -> Self {
        self.vertical_visibility = visibility;
        self
    }

    pub fn horizontal_scroll_bar(mut self, visibility: ScrollBarVisibility) -> Self {
        self.horizontal_visibility = visibility;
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

    pub fn scroll_step(mut self, step: f32) -> Self {
        self.scroll_step = step;
        self
    }

    pub fn allow_auto_hide(mut self, allow: bool) -> Self {
        self.allow_auto_hide = allow;
        self
    }
}

impl_parent_element!(PleasantScrollViewer);
impl_styled!(PleasantScrollViewer);

impl RenderOnce for PleasantScrollViewer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.with_suffix("sv-state"), cx, |_, _| {
            ScrollViewerState::default()
        });

        let handle = self
            .external_handle
            .unwrap_or_else(|| state.read(cx).handle.clone());

        let can_scroll_x = self.horizontal_visibility != ScrollBarVisibility::Disabled;
        let can_scroll_y = self.vertical_visibility != ScrollBarVisibility::Disabled;
        let physics_cfg = PleasantScrollPhysicsConfig {
            can_scroll_x,
            can_scroll_y,
            animated_scroll: self.animated_scroll,
            inertia_enabled: self.inertia_enabled,
            scroll_step: self.scroll_step as f64,
        };

        if state.read(cx).physics.needs_step(&handle, physics_cfg) {
            let needs_next = state.update(cx, |s, _| s.physics.step(&handle, physics_cfg));
            if needs_next {
                window.request_animation_frame();
            }
        }

        let wheel_state = state.clone();
        let wheel_handle = handle.clone();

        let scroll_surface = div()
            .when(!can_scroll_x, |this| this.w_full())
            .when(can_scroll_x, |this| this.min_w_full())
            .min_h_full()
            .on_scroll(move |event, window, cx| {
                let (changed, animating) = wheel_state.update(cx, |s, cx| {
                    let changed = s
                        .physics
                        .apply_scroll_delta(event.delta, &wheel_handle, physics_cfg);
                    if changed {
                        cx.notify();
                    }
                    let animating = s.physics.needs_step(&wheel_handle, physics_cfg);
                    (changed, animating)
                });

                if changed || animating {
                    cx.stop_propagation();
                }
            })
            .when(self.drag_scroll_enabled, |this| {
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
            .children(self.children);

        let content = div()
            .id(self.id.with_suffix("content"))
            .size_full()
            .track_scroll(&handle)
            .when(can_scroll_y && can_scroll_x, |this| this.overflow_scroll())
            .when(can_scroll_y && !can_scroll_x, |this| {
                this.overflow_y_scroll()
            })
            .when(!can_scroll_y && can_scroll_x, |this| {
                this.overflow_x_scroll()
            })
            .child(scroll_surface);

        let sync_state = state.clone();
        let sync_handle = handle.clone();
        let drag_state = state.clone();
        let drag_handle = handle.clone();
        let drag_enabled = self.drag_scroll_enabled;

        let post_layout_observer = canvas(
            |_, _, _| {},
            move |_bounds, _, window, cx| {
                let metrics = ScrollMetrics {
                    max_offset: sync_handle.max_offset(),
                    viewport: sync_handle.bounds().size,
                };
                let changed = sync_state
                    .read(cx)
                    .last_metrics
                    .map(|prev| !prev.approx_eq(&metrics, METRICS_EPSILON))
                    .unwrap_or(true);
                if changed {
                    sync_state.update(cx, |s, cx| {
                        s.last_metrics = Some(metrics);
                        cx.notify();
                    });
                }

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

        let max_offset = handle.max_offset();
        let has_vertical = can_scroll_y && f32::from(max_offset.y) > SCROLL_EPSILON;
        let has_horizontal = can_scroll_x && f32::from(max_offset.x) > SCROLL_EPSILON;

        let show_vertical =
            has_vertical || self.vertical_visibility == ScrollBarVisibility::Visible;
        let show_horizontal =
            has_horizontal || self.horizontal_visibility == ScrollBarVisibility::Visible;

        let mut root = div()
            .id(self.id.clone())
            .relative()
            .overflow_hidden()
            .child(content)
            .child(post_layout_observer)
            .when(show_vertical, |this| {
                this.child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .when(show_horizontal, |d| d.bottom(spx(12.0)))
                        .when(!show_horizontal, |d| d.bottom_0())
                        .child(
                            PleasantScrollBar::vertical(
                                self.id.with_suffix("v-bar"),
                                handle.clone(),
                            )
                                .allow_auto_hide(self.allow_auto_hide)
                                .line_step(px(self.scroll_step)),
                        ),
                )
            })
            .when(show_horizontal, |this| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .bottom_0()
                        .when(show_vertical, |d| d.right(spx(12.0)))
                        .when(!show_vertical, |d| d.right_0())
                        .child(
                            PleasantScrollBar::horizontal(
                                self.id.with_suffix("h-bar"),
                                handle.clone(),
                            )
                                .allow_auto_hide(self.allow_auto_hide)
                                .line_step(px(self.scroll_step)),
                        ),
                )
            });

        root.style().refine(&self.style);
        root
    }
}