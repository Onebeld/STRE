//! Deferred positioned overlay popup primitive, shared [`PopupState`], and automatic modal backdrop.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::controls::popup::{
//!     popup_state, PleasantPopup, PopupAnchorExt, PopupEntityExt, PopupPlacement,
//! };
//!
//! # fn example(cx: &mut App) {
//! let state = popup_state(cx);
//! let trigger = div().child("Open").popup_anchor(&state);
//! let popup = PleasantPopup::with_state("my-popup", &state)
//!     .placement(PopupPlacement::Bottom)
//!     .child(div().p_2().child("Popup content"));
//! # let _ = (trigger, popup);
//! # }
//! ```

use std::collections::HashMap;
use std::rc::Rc;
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

/// Shared reactive state backing a [`PleasantPopup`].
#[derive(Debug, Clone, Default)]
pub struct PopupState {
    open: bool,
    anchor_bounds: Option<Bounds<Pixels>>,
    pointer_position: Option<Point<Pixels>>,
    owner_views: Vec<EntityId>,
}

impl PopupState {
    /// Creates a closed [`PopupState`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a [`PopupState`] with explicit initial `open` status.
    pub fn with_open(open: bool) -> Self {
        Self {
            open,
            ..Self::default()
        }
    }

    /// Returns `true` when the popup is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Returns the last measured anchor bounds, if any.
    pub fn anchor_bounds(&self) -> Option<Bounds<Pixels>> {
        self.anchor_bounds
    }

    /// Returns the last pointer/screen position associated with this popup, if any.
    pub fn pointer_position(&self) -> Option<Point<Pixels>> {
        self.pointer_position
    }

    fn register_view(&mut self, view_id: EntityId) {
        if !self.owner_views.contains(&view_id) {
            self.owner_views.push(view_id);
        }
    }

    fn notify_owners(&self, cx: &mut Context<Self>) {
        cx.notify();
        for &view_id in &self.owner_views {
            (**cx).notify(view_id);
        }
    }

    /// Opens the popup.
    pub fn open(&mut self, cx: &mut Context<Self>) {
        if !self.open {
            self.open = true;
            self.notify_owners(cx);
        }
    }

    /// Opens the popup at a specific window/screen coordinate.
    pub fn open_at(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        if self.pointer_position != Some(pos) || !self.open {
            self.pointer_position = Some(pos);
            self.open = true;
            self.notify_owners(cx);
        }
    }

    /// Opens the popup anchored to explicit window-coordinate bounds.
    pub fn open_bounds(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.anchor_bounds != Some(bounds) || !self.open {
            self.anchor_bounds = Some(bounds);
            self.open = true;
            self.notify_owners(cx);
        }
    }

    /// Closes the popup if currently open.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            self.notify_owners(cx);
        }
    }

    /// Sets the open flag when it differs from the current state.
    pub fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.open != open {
            self.open = open;
            self.notify_owners(cx);
        }
    }

    /// Toggles the open flag and returns the resulting open state.
    pub fn toggle(&mut self, cx: &mut Context<Self>) -> bool {
        self.open = !self.open;
        self.notify_owners(cx);
        self.open
    }

    /// Updates the stored pointer position without altering the open flag.
    pub fn set_pointer_position(&mut self, pos: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        if self.pointer_position != pos {
            self.pointer_position = pos;
            if self.open {
                self.notify_owners(cx);
            }
        }
    }
}

/// Creates a new closed [`Entity<PopupState>`].
pub fn popup_state(cx: &mut App) -> Entity<PopupState> {
    cx.new(|_| PopupState::new())
}

/// Returns a keyed [`Entity<PopupState>`] scoped to `id` in `window`.
pub fn use_popup_state(
    id: impl Into<ElementId>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<PopupState> {
    window.use_keyed_state(id.into(), cx, |_, _| PopupState::new())
}

/// Ergonomic helpers for reading and mutating `Entity<PopupState>`.
pub trait PopupEntityExt {
    fn is_open(&self, cx: &App) -> bool;
    fn anchor_bounds(&self, cx: &App) -> Option<Bounds<Pixels>>;
    fn pointer_position(&self, cx: &App) -> Option<Point<Pixels>>;
    fn open(&self, cx: &mut App);
    fn open_at(&self, pos: Point<Pixels>, cx: &mut App);
    fn open_bounds(&self, bounds: Bounds<Pixels>, cx: &mut App);
    fn close(&self, cx: &mut App);
    fn set_open(&self, open: bool, cx: &mut App);
    fn toggle(&self, cx: &mut App) -> bool;
    fn set_pointer_position(&self, pos: Option<Point<Pixels>>, cx: &mut App);
}

impl PopupEntityExt for Entity<PopupState> {
    fn is_open(&self, cx: &App) -> bool {
        self.read(cx).is_open()
    }

    fn anchor_bounds(&self, cx: &App) -> Option<Bounds<Pixels>> {
        self.read(cx).anchor_bounds()
    }

    fn pointer_position(&self, cx: &App) -> Option<Point<Pixels>> {
        self.read(cx).pointer_position()
    }

    fn open(&self, cx: &mut App) {
        self.update(cx, |s, cx| s.open(cx));
    }

    fn open_at(&self, pos: Point<Pixels>, cx: &mut App) {
        self.update(cx, |s, cx| s.open_at(pos, cx));
    }

    fn open_bounds(&self, bounds: Bounds<Pixels>, cx: &mut App) {
        self.update(cx, |s, cx| s.open_bounds(bounds, cx));
    }

    fn close(&self, cx: &mut App) {
        self.update(cx, |s, cx| s.close(cx));
    }

    fn set_open(&self, open: bool, cx: &mut App) {
        self.update(cx, |s, cx| s.set_open(open, cx));
    }

    fn toggle(&self, cx: &mut App) -> bool {
        self.update(cx, |s, cx| s.toggle(cx))
    }

    fn set_pointer_position(&self, pos: Option<Point<Pixels>>, cx: &mut App) {
        self.update(cx, |s, cx| s.set_pointer_position(pos, cx));
    }
}

/// Transparent layout wrapper that measures an anchor element's bounds into a [`PopupState`].
pub struct PopupAnchor {
    child: AnyElement,
    state: Entity<PopupState>,
}

impl PopupAnchor {
    pub fn new(child: impl IntoElement, state: Entity<PopupState>) -> Self {
        Self {
            child: child.into_any_element(),
            state,
        }
    }
}

impl Element for PopupAnchor {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.child.prepaint(window, cx);
        let view_id = window.current_view();
        self.state.update(cx, |s, cx| {
            s.register_view(view_id);
            if s.anchor_bounds != Some(bounds) {
                s.anchor_bounds = Some(bounds);
                if s.open {
                    s.notify_owners(cx);
                }
            }
        });
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// Extension trait for attaching [`PopupState`] anchor bounds measurement to any element.
pub trait PopupAnchorExt: IntoElement + Sized {
    /// Measures this element's bounds during prepaint and stores them in `state`.
    fn popup_anchor(self, state: &Entity<PopupState>) -> PopupAnchor {
        PopupAnchor::new(self, state.clone())
    }
}

impl<E: IntoElement> PopupAnchorExt for E {}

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
    state: Option<Entity<PopupState>>,
    open: Option<bool>,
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
    backdrop: bool,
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
            state: None,
            open: None,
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
            backdrop: true,
            priority: 1,
            max_width: None,
            on_dismiss: None,
            content: None,
            style: StyleRefinement::default(),
        }
    }

    /// Creates a [`PleasantPopup`] bound to an existing [`Entity<PopupState>`].
    pub fn with_state(id: impl Into<ElementId>, state: &Entity<PopupState>) -> Self {
        Self::new(id).state(state)
    }

    /// Binds this popup's open flag, anchor/pointer coordinates, and dismissal to `state`.
    pub fn state(mut self, state: &Entity<PopupState>) -> Self {
        self.state = Some(state.clone());
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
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

    /// Controls whether an open interactive popup renders a full-window hit-blocking backdrop.
    pub fn backdrop(mut self, enabled: bool) -> Self {
        self.backdrop = enabled;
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
        let parent_view_id = window.current_view();
        let (state_open, state_anchor, state_point) = if let Some(ref state) = self.state {
            if !state.read(cx).owner_views.contains(&parent_view_id) {
                state.update(cx, |s, _| s.register_view(parent_view_id));
            }
            let s = state.read(cx);
            (s.open, s.anchor_bounds, s.pointer_position)
        } else {
            (false, None, None)
        };

        let is_open = self.open.unwrap_or(state_open);
        let pointer_position = self.pointer_position.or(state_point);

        let progress = use_bool_transition_from(
            self.id.with_suffix("open"),
            false,
            is_open,
            TransitionSpec::new(self.open_duration).with_reverse(self.close_duration),
            window,
            cx,
        );

        let (bounds_state, bounds_tracker) =
            use_bounds_state(self.id.with_suffix("bounds"), true, window, cx);

        let Some(anchor) = self.anchor_bounds.or(state_anchor).or_else(|| {
            (self.placement == PopupPlacement::AtPoint)
                .then_some(pointer_position)
                .flatten()
                .map(|pos| Bounds::new(pos, Size::default()))
        }) else {
            return Empty.into_any_element();
        };

        if !is_open && progress <= 0.01 {
            if bounds_state.read(cx).is_some() {
                bounds_state.update(cx, |s, _| *s = None);
            }
            return Empty.into_any_element();
        }

        let window_id = window.window_handle().window_id();
        if is_open && self.interactive {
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
                let pos = pointer_position
                    .unwrap_or_else(|| point(anchor.center().x, anchor.bottom()));
                (
                    point(pos.x, pos.y + px(POINTER_CURSOR_OFFSET * scale) + gap),
                    px(0.0),
                    px(0.0),
                )
            }
            PopupPlacement::AtPoint => {
                let pos = pointer_position
                    .unwrap_or_else(|| point(anchor.left(), anchor.top()));
                (pos, px(0.0), px(-slide))
            }
        };

        let body = self
            .content
            .map(|render| render(available_height, window, cx));

        let dismiss_cb: Option<Rc<dyn Fn(&mut Window, &mut App)>> = self.on_dismiss.map(Rc::from);
        let dismiss_state = self.state.clone();
        let use_backdrop = self.interactive && self.backdrop && is_open;
        let popup_priority = self.priority;

        let trigger_dismiss = move |pos: Point<Pixels>, window: &mut Window, cx: &mut App| {
            let inside_child_popup = ActivePopupRegistry::contains_higher_priority(
                window_id,
                popup_priority,
                pos,
                cx,
            );
            if inside_child_popup {
                return false;
            }
            if let Some(ref state) = dismiss_state {
                state.close(cx);
            }
            if let Some(ref cb) = dismiss_cb {
                cb(window, cx);
            }
            true
        };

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
                let trigger_out = trigger_dismiss.clone();
                this.stop_click_propagation()
                    .occlude()
                    .when(is_open && !use_backdrop, |this| {
                        this.on_mouse_down_out(move |event, window, cx| {
                            let inside_anchor = anchor.contains(&event.position);
                            let inside_popup = bounds_state
                                .read(cx)
                                .is_some_and(|pb| pb.contains(&event.position));
                            if !inside_anchor && !inside_popup {
                                trigger_out(event.position, window, cx);
                            }
                        })
                    })
            })
            .max_w(effective_max_width)
            .children(body);

        surface.style().refine(&self.style);

        let popup_anchored = anchored()
            .position(anchor_pos)
            .snap_to_window_with_margin(window_margin)
            .child(surface);

        let deferred_child = if use_backdrop {
            let dismiss_left = trigger_dismiss.clone();
            let dismiss_right = trigger_dismiss;
            let backdrop = anchored()
                .position(point(px(0.0), px(0.0)))
                .child(
                    div()
                        .id(self.id.with_suffix("backdrop"))
                        .w(viewport.width)
                        .h(viewport.height)
                        .occlude()
                        .on_scroll(|_, _, cx| cx.stop_propagation())
                        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                            cx.stop_propagation();
                            dismiss_left(event.position, window, cx);
                        })
                        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                            cx.stop_propagation();
                            dismiss_right(event.position, window, cx);
                        }),
                );

            div()
                .absolute()
                .size_0()
                .child(backdrop)
                .child(popup_anchored)
                .into_any_element()
        } else {
            popup_anchored.into_any_element()
        };

        deferred(deferred_child)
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

#[cfg(test)]
mod tests {
    use super::PopupState;

    #[test]
    fn popup_state_defaults_and_initial_open() {
        let closed = PopupState::new();
        assert!(!closed.is_open());
        assert!(closed.anchor_bounds().is_none());
        assert!(closed.pointer_position().is_none());

        let opened = PopupState::with_open(true);
        assert!(opened.is_open());
    }
}