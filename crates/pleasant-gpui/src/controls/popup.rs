//! Deferred positioned overlay popup primitive used by menus, pickers, combo boxes, and tooltips.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::popup::{PleasantPopup, PopupAlign, PopupPlacement};
//!
//! let popup = PleasantPopup::new("my-popup")
//!     .open(true)
//!     .placement(PopupPlacement::Bottom)
//!     .align(PopupAlign::Start)
//!     .child(div().p_2().child("Popup content"));
//! # let _ = popup;
//! ```

use std::collections::HashMap;
use std::time::Duration;

use gpui::*;
use gpui::prelude::FluentBuilder;
use crate::constants::CONTROL_CORNER_RADIUS;
use crate::effects::shadow::ShadowPreset;
use crate::{impl_corner_radius, impl_styled};
use crate::state_layer::ControlState;
use crate::theme::AppTheme;
use crate::utils::callbacks::ActionHandler;
use crate::utils::elements::ElementIdExt;
use crate::utils::interactive::InteractiveExt;
use crate::utils::rem_scale::{spx, window_rem_scale};
use crate::utils::transition::{use_bool_transition_from, TransitionSpec};

const DEFAULT_OPEN_DURATION: Duration = Duration::from_millis(150);
const DEFAULT_CLOSE_DURATION: Duration = Duration::from_millis(55);
const DEFAULT_SLIDE_DISTANCE: f32 = 15.0;
const POINTER_CURSOR_OFFSET: f32 = 16.0;

type PopupEntry = (usize, WeakEntity<Option<Bounds<Pixels>>>);

#[derive(Default)]
pub(crate) struct ActivePopupRegistry {
    popups: HashMap<WindowId, Vec<PopupEntry>>,
}

impl Global for ActivePopupRegistry {}

impl ActivePopupRegistry {
    pub(crate) fn contains_any(
        window_id: WindowId,
        pos: Point<Pixels>,
        cx: &App,
    ) -> bool {
        Self::contains_higher_priority(window_id, 0, pos, cx)
            || cx
                .try_global::<Self>()
                .and_then(|reg| reg.popups.get(&window_id))
                .is_some_and(|entries| {
                    entries.iter().any(|(_, weak)| {
                        weak.upgrade()
                            .and_then(|e| *e.read(cx))
                            .is_some_and(|b| b.contains(&pos))
                    })
                })
    }

    fn register(
        window_id: WindowId,
        priority: usize,
        bounds: &Entity<Option<Bounds<Pixels>>>,
        cx: &mut App,
    ) {
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        let target_id = bounds.entity_id();
        let weak = bounds.downgrade();
        cx.update_global::<Self, _>(|reg, _| {
            let entries = reg.popups.entry(window_id).or_default();
            entries.retain(|(_, w)| w.entity_id() != target_id && w.upgrade().is_some());
            entries.push((priority, weak));
        });
    }

    fn contains_higher_priority(
        window_id: WindowId,
        min_priority: usize,
        pos: Point<Pixels>,
        cx: &App,
    ) -> bool {
        let Some(reg) = cx.try_global::<Self>() else {
            return false;
        };
        let Some(entries) = reg.popups.get(&window_id) else {
            return false;
        };
        entries.iter().any(|(prio, weak)| {
            *prio > min_priority
                && weak
                    .upgrade()
                    .and_then(|e| *e.read(cx))
                    .is_some_and(|b| b.contains(&pos))
        })
    }
}

type PopupContent = Box<dyn FnOnce(Pixels, &mut Window, &mut App) -> AnyElement>;

/// Placement strategy for [`PleasantPopup`] relative to anchor bounds or pointer position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PopupPlacement {
    #[default]
    Auto,
    Bottom,
    Top,
    Left,
    Right,
    Pointer,
    PointerFixed,
    AtPoint,
}

/// Cross-axis alignment of [`PleasantPopup`] relative to its anchor edge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PopupAlign {
    #[default]
    Start,
    Center,
    End,
}

/// Animated deferred overlay container with click-outside dismissal and elevation shadows.
#[derive(IntoElement)]
pub struct PleasantPopup {
    id: ElementId,
    open: bool,
    anchor_bounds: Option<Bounds<Pixels>>,
    pointer_position: Option<Point<Pixels>>,
    placement: PopupPlacement,
    align: PopupAlign,
    gap: AbsoluteLength,
    window_margin: AbsoluteLength,
    max_height: Option<AbsoluteLength>,
    preferred_height: Option<AbsoluteLength>,
    match_anchor_width: bool,
    corner_radius: AbsoluteLength,
    shadow: ShadowPreset,
    open_duration: Duration,
    close_duration: Duration,
    slide_distance: f32,
    interactive: bool,
    priority: usize,
    max_width: Option<AbsoluteLength>,
    on_dismiss: Option<ActionHandler>,
    content: Option<PopupContent>,
    style: StyleRefinement,
}

impl PleasantPopup {
    /// Creates a closed [`PleasantPopup`] with default open/close timings and elevation shadow.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            open: false,
            anchor_bounds: None,
            pointer_position: None,
            placement: PopupPlacement::Auto,
            align: PopupAlign::Start,
            gap: spx(4.0).into(),
            window_margin: spx(8.0).into(),
            max_height: None,
            preferred_height: None,
            match_anchor_width: true,
            corner_radius: CONTROL_CORNER_RADIUS.into(),
            shadow: ShadowPreset::MEDIUM,
            open_duration: DEFAULT_OPEN_DURATION,
            close_duration: DEFAULT_CLOSE_DURATION,
            slide_distance: DEFAULT_SLIDE_DISTANCE,
            interactive: true,
            priority: 1,
            max_width: None,
            on_dismiss: None,
            content: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    pub fn anchor_bounds(mut self, bounds: Option<Bounds<Pixels>>) -> Self {
        self.anchor_bounds = bounds;
        self
    }

    pub fn pointer_position(mut self, pos: Option<Point<Pixels>>) -> Self {
        self.pointer_position = pos;
        self
    }

    pub fn placement(mut self, placement: PopupPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn align(mut self, align: PopupAlign) -> Self {
        self.align = align;
        self
    }

    pub fn gap(mut self, gap: impl Into<AbsoluteLength>) -> Self {
        self.gap = gap.into();
        self
    }

    pub fn window_margin(mut self, margin: impl Into<AbsoluteLength>) -> Self {
        self.window_margin = margin.into();
        self
    }

    pub fn max_height(mut self, height: impl Into<AbsoluteLength>) -> Self {
        self.max_height = Some(height.into());
        self
    }

    pub fn preferred_height(mut self, height: impl Into<AbsoluteLength>) -> Self {
        self.preferred_height = Some(height.into());
        self
    }

    pub fn match_anchor_width(mut self, enabled: bool) -> Self {
        self.match_anchor_width = enabled;
        self
    }

    pub fn shadow(mut self, shadow: ShadowPreset) -> Self {
        self.shadow = shadow;
        self
    }

    pub fn open_duration(mut self, duration: Duration) -> Self {
        self.open_duration = duration;
        self
    }

    pub fn close_duration(mut self, duration: Duration) -> Self {
        self.close_duration = duration;
        self
    }

    pub fn animation_duration(self, duration: Duration) -> Self {
        self.open_duration(duration)
    }

    pub fn slide_distance(mut self, distance: f32) -> Self {
        self.slide_distance = distance;
        self
    }

    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    pub fn priority(mut self, priority: usize) -> Self {
        self.priority = priority;
        self
    }

    pub fn max_width(mut self, width: impl Into<AbsoluteLength>) -> Self {
        self.max_width = Some(width.into());
        self
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Box::new(handler));
        self
    }

    pub fn child(mut self, element: impl IntoElement + 'static) -> Self {
        self.content = Some(Box::new(move |_, _, _| element.into_any_element()));
        self
    }

    pub fn content_with_height<E: IntoElement>(
        mut self,
        render: impl FnOnce(Pixels, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.content = Some(Box::new(move |available_height, window, cx| {
            render(available_height, window, cx).into_any_element()
        }));
        self
    }

    fn align_axis(start: Pixels, anchor_span: Pixels, popup_span: Pixels, align: PopupAlign) -> Pixels {
        match align {
            PopupAlign::Start => start,
            PopupAlign::Center => start + (anchor_span - popup_span) * 0.5,
            PopupAlign::End => start + anchor_span - popup_span,
        }
    }
}

impl_styled!(PleasantPopup);
impl_corner_radius!(PleasantPopup);

impl RenderOnce for PleasantPopup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let progress = use_bool_transition_from(
            self.id.with_suffix("open"),
            false,
            self.open,
            TransitionSpec::new(self.open_duration).with_reverse(self.close_duration),
            window,
            cx,
        );

        let (bounds_state, bounds_tracker) =
            use_bounds_state(self.id.with_suffix("bounds"), true, window, cx);

        let Some(anchor) = self.anchor_bounds.or_else(|| {
            (self.placement == PopupPlacement::AtPoint)
                .then_some(self.pointer_position)
                .flatten()
                .map(|pos| Bounds::new(pos, Size::default()))
        }) else {
            return Empty.into_any_element();
        };

        if !self.open && progress <= 0.01 {
            if bounds_state.read(cx).is_some() {
                bounds_state.update(cx, |s, _| *s = None);
            }
            return Empty.into_any_element();
        }

        let window_id = window.window_handle().window_id();
        if self.open && self.interactive {
            ActivePopupRegistry::register(window_id, self.priority, &bounds_state, cx);
        }

        let measured = *bounds_state.read(cx);
        let theme = cx.global::<AppTheme>();
        let popup_bg: Hsla = theme.colors.background_color_1().into();
        let border_color: Hsla = theme
            .colors
            .apply_state(theme.colors.control_color(), ControlState::Hover)
            .into();

        let rem_size = window.rem_size();
        let scale = window_rem_scale(window);
        let gap = self.gap.to_pixels(rem_size);
        let window_margin = self.window_margin.to_pixels(rem_size);
        let max_height = self.max_height.map(|h| h.to_pixels(rem_size));
        let preferred_height = self.preferred_height.map(|h| h.to_pixels(rem_size));
        let max_width = self.max_width.map(|w| w.to_pixels(rem_size));
        let viewport = window.viewport_size();
        let border_chrome = px(2.0);
        let max_window_space = (viewport.height - window_margin * 2.0).max(px(32.0 * scale));

        let space_below =
            (viewport.height - anchor.bottom() - gap - window_margin).max(px(0.0));
        let space_above = (anchor.top() - gap - window_margin).max(px(0.0));

        let resolved_placement = match self.placement {
            PopupPlacement::Auto => {
                let needed = preferred_height
                    .or(max_height)
                    .unwrap_or(px(200.0 * scale))
                    .min(px(240.0 * scale));
                if space_below < needed + border_chrome && space_above > space_below {
                    PopupPlacement::Top
                } else {
                    PopupPlacement::Bottom
                }
            }
            other => other,
        };

        let usable_space = match resolved_placement {
            PopupPlacement::Top if space_above >= px(64.0 * scale) => space_above,
            PopupPlacement::Bottom if space_below >= px(64.0 * scale) => space_below,
            _ => max_window_space,
        };

        let mut available_height = (usable_space - border_chrome).max(px(32.0 * scale));
        if let Some(max_h) = max_height {
            available_height = available_height.min(max_h);
        }

        let max_window_width = (viewport.width - window_margin * 2.0).max(px(64.0 * scale));
        let effective_max_width = max_width
            .map(|w| w.min(max_window_width))
            .unwrap_or(max_window_width);

        let popup_width = measured.map(|b| b.size.width).unwrap_or(anchor.size.width);
        let popup_height = measured.map(|b| b.size.height).unwrap_or_else(|| {
            preferred_height
                .map(|h| h.min(available_height) + border_chrome)
                .unwrap_or(available_height + border_chrome)
        });

        let slide = self.slide_distance * scale * (1.0 - progress);

        let (anchor_pos, slide_x, slide_y) = match resolved_placement {
            PopupPlacement::Top => {
                let x = Self::align_axis(anchor.left(), anchor.size.width, popup_width, self.align);
                let y = (anchor.top() - gap - popup_height).max(window_margin);
                (point(x, y), px(0.0), px(slide))
            }
            PopupPlacement::Bottom | PopupPlacement::Auto => {
                let x = Self::align_axis(anchor.left(), anchor.size.width, popup_width, self.align);
                let y = anchor.bottom() + gap;
                (point(x, y), px(0.0), px(-slide))
            }
            PopupPlacement::Left => {
                let x = (anchor.left() - gap - popup_width).max(window_margin);
                let y =
                    Self::align_axis(anchor.top(), anchor.size.height, popup_height, self.align);
                (point(x, y), px(slide), px(0.0))
            }
            PopupPlacement::Right => {
                let x = anchor.right() + gap;
                let y =
                    Self::align_axis(anchor.top(), anchor.size.height, popup_height, self.align);
                (point(x, y), px(-slide), px(0.0))
            }
            PopupPlacement::Pointer | PopupPlacement::PointerFixed => {
                let pos = self
                    .pointer_position
                    .unwrap_or_else(|| point(anchor.center().x, anchor.bottom()));
                (
                    point(pos.x, pos.y + px(POINTER_CURSOR_OFFSET * scale) + gap),
                    px(0.0),
                    px(0.0),
                )
            }
            PopupPlacement::AtPoint => {
                let pos = self
                    .pointer_position
                    .unwrap_or_else(|| point(anchor.left(), anchor.top()));
                (pos, px(0.0), px(-slide))
            }
        };

        let body = self
            .content
            .map(|render| render(available_height, window, cx));

        let on_dismiss = self.on_dismiss;

        let mut surface = div()
            .id(self.id.with_suffix("surface"))
            .relative()
            .left(slide_x)
            .top(slide_y)
            .opacity(progress)
            .when(self.match_anchor_width, |this| {
                this.min_w(anchor.size.width)
            })
            .rounded(self.corner_radius)
            .bg(popup_bg)
            .border_1()
            .border_color(border_color)
            .shadow(self.shadow.into_box_shadows_scaled(progress, scale))
            .child(bounds_tracker)
            .when(self.interactive, |this| {
                let popup_priority = self.priority;
                this.stop_click_propagation().when(self.open, |this| {
                    this.occlude().on_mouse_down_out(move |event, window, cx| {
                        let inside_anchor = anchor.contains(&event.position);
                        let inside_popup = bounds_state
                            .read(cx)
                            .is_some_and(|pb| pb.contains(&event.position));
                        let inside_child_popup = ActivePopupRegistry::contains_higher_priority(
                            window_id,
                            popup_priority,
                            event.position,
                            cx,
                        );

                        if !inside_anchor
                            && !inside_popup
                            && !inside_child_popup
                            && let Some(ref cb) = on_dismiss
                        {
                            cb(window, cx);
                        }
                    })
                })
            })
            .max_w(effective_max_width)
            .children(body);

        surface.style().refine(&self.style);

        deferred(
            anchored()
                .position(anchor_pos)
                .snap_to_window_with_margin(window_margin)
                .child(surface),
        )
            .with_priority(self.priority)
            .into_any_element()
    }
}

pub fn track_bounds(
    on_bounds: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(on_bounds, |_, _, _, _| {})
        .absolute()
        .inset_0()
        .size_full()
}

pub fn use_bounds_state(
    id: impl Into<ElementId>,
    notify_on_resize: bool,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<Option<Bounds<Pixels>>>, AnyElement) {
    let state = window.use_keyed_state(id.into(), cx, |_, _| Option::<Bounds<Pixels>>::None);
    let track_state = state.clone();

    let tracker = track_bounds(move |bounds, _window, cx| {
        let prev = *track_state.read(cx);
        if prev != Some(bounds) {
            let size_changed = prev.map(|b| b.size) != Some(bounds.size);
            track_state.update(cx, |s, cx| {
                *s = Some(bounds);
                if notify_on_resize && size_changed {
                    cx.notify();
                }
            });
        }
    })
        .into_any_element();

    (state, tracker)
}

pub fn use_anchor_bounds(
    id: impl Into<ElementId>,
    window: &mut Window,
    cx: &mut App,
) -> (Option<Bounds<Pixels>>, AnyElement) {
    let (state, tracker) = use_bounds_state(id, false, window, cx);
    (*state.read(cx), tracker)
}